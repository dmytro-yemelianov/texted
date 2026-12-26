import XCTest

/// Reads a text with real touches. The paper reports "place %, size %" as its value.
final class ReadingTests: XCTestCase {
    private var app: XCUIApplication!
    private var paper: XCUIElement { app.descendants(matching: .any)["paper"] }

    override func setUp() {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchEnvironment["SUVIY_TEXT"] = (1...120)
            .map { "Лист \($0). Поле, море, степ і дорога додому, де чекає мати." }
            .joined(separator: "\n")
        app.launch()
        XCTAssertTrue(paper.waitForExistence(timeout: 20))
        wait { self.numbers.count == 2 }
    }

    private var numbers: [Int] {
        (paper.value as? String ?? "").split(whereSeparator: { !$0.isNumber }).compactMap { Int($0) }
    }

    private func wait(_ met: @escaping () -> Bool) {
        let done = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in met() }, object: nil)
        XCTAssertEqual(XCTWaiter.wait(for: [done], timeout: 10), .completed, "\(numbers)")
    }

    private func keep(_ name: String) {
        let picture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        picture.name = name
        picture.lifetime = .keepAlways
        add(picture)
    }

    func testPagesFollowTheFinger() {
        XCTAssertEqual(numbers[0], 0)
        keep("start")
        paper.swipeUp()
        wait { self.numbers[0] > 0 }
        keep("scrolled")
        for _ in 0..<12 where numbers[0] > 0 { paper.swipeDown(velocity: .fast) }
        wait { self.numbers[0] == 0 }
    }

    func testPinchChangesTheLettersAndTurningKeepsThePlace() {
        let size = numbers[1]
        paper.swipeUp()
        paper.pinch(withScale: 1.6, velocity: 1)
        wait { self.numbers[1] > size }
        let place = numbers[0]
        XCUIDevice.shared.orientation = .landscapeLeft
        wait { self.paper.frame.width > self.paper.frame.height }
        XCTAssertEqual(numbers[0], place, accuracy: 1)
        keep("landscape")
        XCUIDevice.shared.orientation = .portrait
    }

    func testTheTextClosesBackToTheFiles() {
        app.buttons["Файли"].tap()
        wait { !self.paper.exists }
    }
}
