import XCTest

/// Writes with the system's own Ukrainian keyboard. The paper reports its text as its value.
final class WritingTests: XCTestCase {
    private var app: XCUIApplication!
    private var paper: XCUIElement { app.descendants(matching: .any)["paper"] }
    private var text: String { paper.value as? String ?? "" }

    override func setUp() {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchEnvironment["SUVIY_WRITE"] = "1"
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
        wait { self.text == "Мамо, пишу тобі з моря" }
        keep("written")
    }

    /// What the text becomes when misspelt words are typed after "Так, ".
    private func correct(_ words: String, latin: Bool, system: Bool) -> String {
        app.launchEnvironment["SUVIY_WRITE"] = system ? "system" : "1"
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
        let ours = correct("teh freind ", latin: true, system: false)
        let theirs = correct("teh freind ", latin: true, system: true)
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
}
