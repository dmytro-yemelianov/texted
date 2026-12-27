import XCTest

/// Writes with the system's own Ukrainian keyboard. The paper reports its text as its value.
final class WritingTests: XCTestCase {
    private var app: XCUIApplication!
    private var paper: XCUIElement { app.descendants(matching: .any)["paper"] }
    private var text: String { paper.value as? String ?? "" }

    override func setUp() {
        continueAfterFailure = false
        app = XCUIApplication()
    }

    override func tearDown() {
        if (testRun?.failureCount ?? 0) > 0 { keep("failed"); print(app.debugDescription) }
    }

    private func open(_ text: String) {
        app.launchEnvironment["SUVIY_TEXT"] = text
        app.launch()
        XCTAssertTrue(paper.waitForExistence(timeout: 20))
        wait { self.text == text }
    }

    private func wait(_ met: @escaping () -> Bool) {
        let done = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in met() }, object: nil)
        XCTAssertEqual(XCTWaiter.wait(for: [done], timeout: 15), .completed, text)
    }

    private func keep(_ name: String) {
        let picture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        picture.name = name
        picture.lifetime = .keepAlways
        add(picture)
    }

    /// Presses the keys of the keyboard on the screen, one by one.
    private func press(_ letters: String, latin: Bool = false) {
        // This keyboard also has a Latin side and may open on it.
        let keys = app.keyboards.keys
        XCTAssertTrue(keys.matching(NSPredicate(format: "label IN {'q', 'Q', 'й', 'Й'}")).firstMatch.waitForExistence(timeout: 5))
        if keys.matching(NSPredicate(format: "label ==[c] 'q'")).firstMatch.exists != latin {
            keys.matching(NSPredicate(format: "label CONTAINS 'латиниц'")).firstMatch.tap()
        }
        for letter in letters {
            let name = letter == " " ? "пробіл" : String(letter)
            let key = app.keyboards.keys.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch
            XCTAssertTrue(key.waitForExistence(timeout: 5), "\(letter): \(app.keyboards.debugDescription)")
            key.tap()
        }
    }

    private func touch(_ x: Double, _ y: Double) {
        paper.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y)).tap()
    }

    func testAFingerPutsTheCaretAndTheKeyboardWrites() {
        open("Мамо, пишу тобі")
        touch(Double(paper.frame.width) - 60, 20)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        press(" з моря")
        keep("pen")
        wait { self.text == "Мамо, пишу тобі з моря" }
        keep("written")
    }

    /// What the text becomes when misspelt words are typed after "Так, ".
    private func correct(_ words: String, latin: Bool, system: Bool) -> String {
        app.launchEnvironment["SUVIY_WRITE"] = system ? "system" : nil
        app.launchEnvironment["SUVIY_TEXT"] = "Так, "
        app.launch()
        let field = system ? app.textViews["system"] : paper
        XCTAssertTrue(field.waitForExistence(timeout: 20))
        field.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: Double(field.frame.width) - 60, dy: 20)).tap()
        press(words, latin: latin)
        Thread.sleep(forTimeInterval: 1)
        keep(system ? "system" : "suviy")
        return field.value as? String ?? ""
    }

    /// Corrections are the system's: the page must get the same ones as the system's own text view.
    func testUkrainianIsCorrectedAsInOtherApps() {
        let ours = correct("превіт дкую ", latin: false, system: false)
        let theirs = correct("превіт дкую ", latin: false, system: true)
        print("CORRECTED ours: \(ours)| system: \(theirs)|")
        XCTAssertEqual(ours, theirs)
    }

    func testEnglishIsCorrectedAsInOtherApps() {
        // Words with one way to be right: the system makes now "the", now "ten" of "teh".
        let ours = correct("freind becuase ", latin: true, system: false)
        let theirs = correct("freind becuase ", latin: true, system: true)
        print("CORRECTED ours: \(ours)| system: \(theirs)|")
        XCTAssertEqual(ours, theirs)
    }

    func testTheCaretStaysAboveTheKeyboard() {
        open((1...60).map { "Лист \($0)." }.joined(separator: "\n"))
        touch(200, Double(paper.frame.height) - 60)
        let keyboard = app.keyboards.firstMatch
        XCTAssertTrue(keyboard.waitForExistence(timeout: 10))
        press("ще")
        wait { self.text.lowercased().contains(".ще\n") }
        keep("above-keyboard")
    }

    func testAWordIsSelectedAndReplaced() {
        open("Синє море")
        paper.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 60, dy: 20)).doubleTap()
        keep("selected")
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        press("т")
        wait { !self.text.contains("Синє") || !self.text.contains("море") }
        keep("replaced")
    }

    /// The system may close the app at any moment after it left the screen.
    func testTheTextIsSavedAndComesBack() {
        open("Мамо")
        touch(Double(paper.frame.width) - 60, 20)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        press(" пишу")
        wait { self.text == "Мамо пишу" }
        XCUIDevice.shared.press(.home)
        XCTAssertTrue(app.wait(for: .runningBackground, timeout: 10))
        app.terminate()
        app.launchEnvironment["SUVIY_TEXT"] = nil
        app.launch()
        XCTAssertTrue(paper.waitForExistence(timeout: 20))
        wait { self.text == "Мамо пишу" }
        paper.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0)).withOffset(CGVector(dx: 0, dy: 20)).tap()
        press(" ще")
        app.buttons["Готово"].tap()
        wait { !self.app.keyboards.firstMatch.exists }
        app.buttons["Файли"].tap()
        wait { !self.paper.exists }
    }

    func testAChangeByAnotherProgramAppears() {
        app.launchEnvironment["SUVIY_OTHER"] = "Мамо, я вдома"
        open("Мамо, пишу")
        app.buttons["Інша програма"].tap()
        wait { self.text == "Мамо, я вдома" }
        keep("other-program")
    }

    /// Runs last: after a hardware key the keyboard on the screen has no Latin side any more.
    func testTheRowAboveTheKeyboardOfAPhone() throws {
        try XCTSkipIf(UIDevice.current.userInterfaceIdiom != .phone, "iPad has a row of its own")
        open((1...60).map { "Лист \($0)." }.joined(separator: "\n"))
        touch(40, Double(paper.frame.height) - 60)
        let strike = app.buttons["Закреслити"], undo = app.buttons["Скасувати"]
        XCTAssertTrue(strike.waitForExistence(timeout: 10))
        XCTAssertFalse(undo.isEnabled)
        strike.tap()
        wait { self.text.contains("~~Лист~~") }
        Thread.sleep(forTimeInterval: 2)
        keep("row")
        undo.tap()
        wait { !self.text.contains("~~") }
        app.buttons["Повторити"].tap()
        wait { self.text.contains("~~Лист~~") }
        // The last styles are further along the row.
        app.buttons["Закреслити"].swipeLeft()
        app.buttons["Написати з натиском"].tap()
        wait { self.text.contains("**~~Лист~~**") }
        // The keys of what the word has are on, and one key takes it all away.
        let press = app.buttons["Написати з натиском"], clear = app.buttons["Очистити форматування"]
        XCTAssertTrue(press.isSelected && app.buttons["Закреслити"].isSelected)
        XCTAssertFalse(app.buttons["Обвести"].isSelected)
        keep("row-end")
        clear.tap()
        wait { !self.text.contains("~~") && !self.text.contains("**") }
        XCTAssertFalse(press.isSelected || clear.isEnabled)
        // Words above the line, typed where the key puts the caret.
        let above = app.buttons["Вписати над рядком"]
        above.tap()
        wait { self.text.contains("Лист {{}} ") || self.text.contains("{{}} Лист") }
        app.keyboards.keys.matching(NSPredicate(format: "label ==[c] 'q' OR label ==[c] 'й'")).firstMatch.tap()
        wait { self.text.contains("{{q}}") || self.text.contains("{{й}}") || self.text.contains("{{Q}}") || self.text.contains("{{Й}}") }
        XCTAssertTrue(above.isSelected)
        touch(Double(paper.frame.width) - 60, 30)
        Thread.sleep(forTimeInterval: 1)
        keep("above")
        // A rubber leaves a trace of the word at the caret.
        touch(40, 30)
        let erase = app.buttons["Стерти"]
        erase.tap()
        wait { self.text.contains("||Лист||") }
        XCTAssertTrue(erase.isSelected)
        touch(Double(paper.frame.width) - 60, 120)
        Thread.sleep(forTimeInterval: 2)
        XCTAssertFalse(erase.isSelected)
        keep("erased")
        // The look is chosen with the text in sight, and the keyboard comes back afterwards.
        // The row stands at its end, and the key is the first in it.
        let origin = app.coordinate(withNormalizedOffset: .zero), y = undo.frame.midY
        for _ in 0..<4 where !app.buttons["Вигляд тексту"].firstMatch.isHittable {
            origin.withOffset(CGVector(dx: 50, dy: y))
                .press(forDuration: 0.05, thenDragTo: origin.withOffset(CGVector(dx: 220, dy: y)))
        }
        chooseLook()
        paper.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 40, dy: 40)).tap()
        wait { !self.app.buttons["Бастарда"].exists }
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
    }

    private func chooseLook() {
        app.buttons["Вигляд тексту"].firstMatch.tap()
        let hand = app.buttons["Бастарда"], ink = app.buttons["Синє"], size = app.sliders["Розмір літер"]
        XCTAssertTrue(hand.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.buttons["Почерк"].isSelected)
        hand.tap()
        ink.tap()
        size.adjust(toNormalizedSliderPosition: 0.6)
        wait { hand.isSelected && ink.isSelected && !self.paper.label.hasSuffix(", 100 %") }
        Thread.sleep(forTimeInterval: 1)
        keep("look")
        let pencil = app.buttons["Олівець 2B"], lines = app.buttons["Папір: у лінійку"], warm = app.buttons["Кремовий папір"]
        pencil.tap()
        lines.tap()
        warm.tap()
        wait { pencil.isSelected && lines.isSelected && warm.isSelected }
        XCTAssertFalse(app.segmentedControls.buttons["Пишні"].exists)
        app.buttons["Канцелярський"].tap()
        let rich = app.segmentedControls.buttons["Пишні"]
        XCTAssertTrue(rich.waitForExistence(timeout: 5))
        rich.tap()
        wait { rich.isSelected }
        Thread.sleep(forTimeInterval: 1)
        keep("look-paper")
        app.segmentedControls.buttons["Скромні"].tap()
        app.buttons["Перо"].tap()
        app.buttons["Папір: чистий"].tap()
        app.buttons["Білий папір"].tap()
        app.buttons["Почерк"].tap()
        app.buttons["Звичайне"].tap()
        wait { !hand.isSelected && !ink.isSelected && !pencil.isSelected && !lines.isSelected && !warm.isSelected }
    }

    func testTheLookIsChosenOnThePage() throws {
        try XCTSkipIf(UIDevice.current.userInterfaceIdiom == .phone, "the phone's row has its own")
        open("Мамо, пишу тобі")
        chooseLook()
    }

    /// A finger writes two letters, and they are a hand the text can be set in.
    func testLettersWrittenOnTheScreenBecomeAHand() {
        app.launchEnvironment["SUVIY_WRITE"] = "own"
        app.launchEnvironment["SUVIY_TEXT"] = "баба"
        app.launch()
        let part = { (name: String) in self.app.descendants(matching: .any)[name].firstMatch }
        let glass = part("glass"), letter = app.staticTexts["letter"]
        XCTAssertTrue(glass.waitForExistence(timeout: 10), app.debugDescription)
        // Tests before this one may have left letters.
        part("а, ще немає").tap()
        for name in ["а", "б"] {
            wait { letter.label == "Напиши «\(name)»" }
            let at = { (x: Double, y: Double) in glass.coordinate(withNormalizedOffset: CGVector(dx: x, dy: y)) }
            at(0.35, 0.45).press(forDuration: 0.05, thenDragTo: at(0.6, 0.65))
            wait { self.app.buttons["Стерти"].isEnabled }
            app.buttons["Далі"].tap()
        }
        wait { letter.label == "Напиши «в»" }
        XCTAssertTrue(part("б, написано 1").exists)
        XCTAssertEqual(part("own-words").label, "Твій почерк")
        keep("own-hand")
        // They are taken back, for the tests that follow.
        for name in ["а", "б"] {
            part("\(name), написано 1").tap()
            wait { letter.label == "Напиши «\(name)»" }
            app.buttons["Забрати останню"].tap()
            wait { part("\(name), ще немає").exists }
        }
        app.buttons["Готово"].tap()
        wait { !glass.exists }
    }

    /// Touches only: after a hardware key the simulator hides the keyboard on the screen from
    /// the tests that follow.
    func testLinesAreDrawnByHand() {
        open("Синє море")
        paper.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 60, dy: 20)).doubleTap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        let styles = app.navigationBars.buttons["Від руки"]
        func choose(_ name: String) {
            styles.tap()
            // The row above the keyboard has buttons with the same names.
            let item = app.collectionViews.buttons[name].firstMatch
            XCTAssertTrue(item.waitForExistence(timeout: 5), app.debugDescription)
            keep("styles")
            item.tap()
        }
        choose("Закреслити")
        wait { self.text == "~~Синє~~ море" }
        XCTAssertTrue(app.keyboards.firstMatch.exists)
        Thread.sleep(forTimeInterval: 2)
        keep("struck")
        // The word is still selected, so the same style goes away again.
        choose("Закреслити")
        wait { self.text == "Синє море" }
        choose("Обвести")
        wait { self.text == "((Синє)) море" }
        app.buttons["Обвести"].firstMatch.tap()
        wait { self.text == "Синє море" }
        app.buttons["Вичоркати"].firstMatch.tap()
        wait { self.text == "##Синє## море" }
        keep("shortcuts")
    }

    func testWithAHardwareKeyboard() {
        open("Мамо, пишу тобі")
        touch(Double(paper.frame.width) - 60, 20)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        let left = XCUIKeyboardKey.leftArrow.rawValue, right = XCUIKeyboardKey.rightArrow.rawValue
        paper.typeKey(left, modifierFlags: .option)
        paper.typeText("ще ")
        wait { self.text == "Мамо, пишу ще тобі" }
        paper.typeKey("a", modifierFlags: .command)
        paper.typeKey("c", modifierFlags: .command)
        paper.typeKey(right, modifierFlags: [])
        paper.typeKey("v", modifierFlags: .command)
        wait { self.text == "Мамо, пишу ще тобіМамо, пишу ще тобі" }
        paper.typeKey("z", modifierFlags: .command)
        wait { self.text == "Мамо, пишу ще тобі" }
        paper.typeKey(left, modifierFlags: [.option, .shift])
        paper.typeText("вам")
        wait { self.text == "Мамо, пишу ще вам" }
        paper.typeKey(left, modifierFlags: .command)
        // Already at the edge, it stays there.
        paper.typeKey(left, modifierFlags: .command)
        paper.typeText("О, ")
        wait { self.text == "О, Мамо, пишу ще вам" }
        paper.typeText("\n")
        wait { self.text == "О, \nМамо, пишу ще вам" }
        paper.typeKey(XCUIKeyboardKey.upArrow.rawValue, modifierFlags: [])
        paper.typeText("!")
        wait { self.text == "!О, \nМамо, пишу ще вам" }
        paper.typeKey(right, modifierFlags: .command)
        paper.typeText("так")
        wait { self.text == "!О, так\nМамо, пишу ще вам" }
        paper.typeKey("u", modifierFlags: .command)
        wait { self.text == "!О, __так__\nМамо, пишу ще вам" }
        paper.typeKey("z", modifierFlags: .command)
        wait { self.text == "!О, так\nМамо, пишу ще вам" }
        paper.typeKey(right, modifierFlags: .command)
        paper.typeKey("x", modifierFlags: [.command, .shift])
        wait { self.text == "!О, ~~так~~\nМамо, пишу ще вам" }
        keep("hardware-keyboard")
    }

    /// Return on a hardware keyboard does here what it does in the system's own text view.
    func testWithTheReturnOfAHardwareKeyboard() {
        let results = [false, true].map { system -> String in
            app.launchEnvironment["SUVIY_WRITE"] = system ? "system" : nil
            app.launchEnvironment["SUVIY_TEXT"] = "Так"
            app.launch()
            let field = system ? app.textViews["system"] : paper
            XCTAssertTrue(field.waitForExistence(timeout: 20))
            field.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: Double(field.frame.width) - 60, dy: 20)).tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10))
            field.typeKey(XCUIKeyboardKey.return.rawValue, modifierFlags: [])
            field.typeText("і")
            Thread.sleep(forTimeInterval: 1)
            return field.value as? String ?? ""
        }
        print("CORRECTED return ours: \(results[0].debugDescription) | system: \(results[1].debugDescription)")
        XCTAssertEqual(results[0], results[1])
    }
}
