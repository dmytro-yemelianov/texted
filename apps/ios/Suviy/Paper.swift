import UIKit

/// Papers by number, so a late wake from another thread finds nothing instead of a dead view.
private var papers: [UInt64: Weak] = [:]
private var lastPaper: UInt64 = 0
private struct Weak { weak var paper: Paper? }

private func wake(_ id: UInt64) {
    DispatchQueue.main.async { papers[id]?.paper?.start() }
}

/// The text the editor draws, moved and sized by fingers.
final class Paper: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    static let settings = URL.applicationSupportDirectory.appendingPathComponent("Texted/appearance.json")

    var failed: (String) -> Void = { _ in }
    var coloured: (UIColor) -> Void = { _ in }
    /// The text has something its file does not.
    var changed: () -> Void = {}
    /// The keyboard came or went.
    var writing: (Bool) -> Void = { _ in }
    /// The reader wants to choose the hand, the size or the ink.
    var asksForLook: () -> Void = {}
    /// How much of the page a sheet and the keyboard cover, in points.
    private var sheet = 0.0
    var keyboard = 0.0 { didSet { cover() } }
    private var showsCaret = false
    private var wanted: Int?
    private(set) var reader: OpaquePointer?
    private var file: URL?
    private var id: UInt64 = 0
    private var link: CADisplayLink?
    private var alarm: Timer?
    private var active = true
    /// The page's own speed after a flick, in points a second.
    private var speed = 0.0
    private var lastFrame = 0.0
    private var pinchStart: UInt16 = 100
    /// Whether the text can be changed. Set before the text opens.
    var writes = false
    weak var inputDelegate: UITextInputDelegate?
    var marked: Range<Int>?
    lazy var tokenizer: UITextInputTokenizer = Words(paper: self)
    lazy var history = History(paper: self)
    private(set) lazy var bar = Bar(paper: self)
    var markedTextStyle: [NSAttributedString.Key: Any]?
    var autocapitalizationType: UITextAutocapitalizationType = .sentences
    var autocorrectionType: UITextAutocorrectionType = .default
    var spellCheckingType: UITextSpellCheckingType = .default

    override init(frame: CGRect) {
        super.init(frame: frame)
        isAccessibilityElement = true
        accessibilityIdentifier = "paper"
        accessibilityLabel = "Текст"
        accessibilityTraits = .allowsDirectInteraction
        let pan = UIPanGestureRecognizer(target: self, action: #selector(pan))
        pan.allowedScrollTypesMask = .all
        addGestureRecognizer(pan)
        addGestureRecognizer(UIPinchGestureRecognizer(target: self, action: #selector(pinch)))
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(rest), name: UIScene.willDeactivateNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIScene.didActivateNotification, object: nil)
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (paper: Paper, _) in paper.follow() }
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    deinit { close() }

    func open(_ url: URL, caret: Int = 0) {
        file = url
        wanted = caret > 0 ? caret : nil
        setNeedsLayout()
    }

    func close() {
        link?.invalidate()
        link = nil
        alarm?.invalidate()
        papers[id] = nil
        file = nil
        if let reader { suviy_close(reader) }
        reader = nil
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = window?.screen.nativeScale ?? traitCollection.displayScale
        contentScaleFactor = scale
        let width = UInt32((bounds.width * scale).rounded())
        let height = UInt32((bounds.height * scale).rounded())
        guard width > 0, height > 0, window != nil else { return }
        if let reader {
            suviy_resize(reader, width, height)
        } else if let file {
            begin(file, width, height, scale)
        }
        start()
    }

    private func begin(_ file: URL, _ width: UInt32, _ height: UInt32, _ scale: Double) {
        try? FileManager.default.createDirectory(at: Paper.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        lastPaper += 1
        id = lastPaper
        papers[id] = Weak(paper: self)
        var error: UnsafeMutablePointer<CChar>?
        reader = suviy_open(
            Unmanaged.passUnretained(layer).toOpaque(), width, height, scale,
            Paper.settings.path, file.path, wake, id, &error)
        self.file = nil
        if reader == nil { failed(message(error) ?? "") }
        follow()
        if reader != nil, writes { beginWriting() }
        NotificationCenter.default.addObserver(
            self, selector: #selector(follow), name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
    }

    func message(_ text: UnsafeMutablePointer<CChar>?) -> String? {
        guard let text else { return nil }
        defer { suviy_free(text) }
        return String(cString: text)
    }

    @objc private func follow() {
        guard let reader else { return }
        suviy_set_pen(reader, writes && !UIAccessibility.isReduceMotionEnabled)
        suviy_set_dark(reader, traitCollection.userInterfaceStyle == .dark)
        recoloured()
        start()
    }

    /// The view around the page has the colour of its paper.
    private func recoloured() {
        if let reader { coloured(UIColor(rgb: suviy_paper(reader))) }
    }

    // MARK: Frames. The screen's clock runs only while something changes.

    func start() {
        guard reader != nil, active, link == nil else { return }
        alarm?.invalidate()
        lastFrame = 0
        link = CADisplayLink(target: self, selector: #selector(tick))
        link?.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 120, preferred: 120)
        link?.add(to: .main, forMode: .common)
    }

    @objc private func tick(_ link: CADisplayLink) {
        guard let reader else { return }
        glide(link.targetTimestamp)
        let next = suviy_frame(reader)
        if let error = message(suviy_take_error(reader)) { failed(error) }
        if let caret = wanted, !next.again {
            // Back to the place where the text was left.
            wanted = nil
            if caret <= suviy_length(reader) { change { suviy_select($0, UInt(caret), UInt(caret)) } }
        }
        if showsCaret, !next.again {
            showsCaret = false
            _ = suviy_reveal(reader)
        }
        #if DEBUG
        // Tests read the place and the size of letters here.
        accessibilityLabel = "\(Int((suviy_progress(reader) * 100).rounded())) %, \(suviy_zoom(reader)) %"
        #endif
        if writes {
            followCaret()
            // Long texts would make every frame slow; assistive tools read them through the text input.
            accessibilityValue = suviy_length(reader) < 5000 ? message(suviy_text(reader, 0, suviy_length(reader))) : nil
        }
        if next.again || speed != 0 || next.after < 0.05 { return }
        link.invalidate()
        self.link = nil
        alarm = Timer.scheduledTimer(withTimeInterval: next.after, repeats: false) { [weak self] _ in self?.start() }
    }

    /// Letters have another form or size, so the caret may have left the page.
    func restyled() {
        showsCaret = writes
        recoloured()
        start()
    }

    func shade(_ height: Double) {
        guard sheet != height else { return }
        sheet = height
        cover()
        if height > 0 { restyled() }
    }

    private func cover() {
        if let reader { suviy_cover(reader, Float(max(sheet, keyboard) * contentScaleFactor)) }
    }

    @objc private func rest() {
        active = false
        speed = 0
        link?.invalidate()
        link = nil
        alarm?.invalidate()
        if let reader { suviy_set_active(reader, false) }
    }

    @objc private func resume() {
        active = true
        if let reader { suviy_set_active(reader, true) }
        start()
    }

    // MARK: Fingers

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        speed = 0
        super.touchesBegan(touches, with: event)
    }

    @objc private func pan(_ pan: UIPanGestureRecognizer) {
        guard let reader else { return }
        switch pan.state {
        case .began, .changed:
            speed = 0
            _ = suviy_scroll(reader, -pan.translation(in: self).y * contentScaleFactor)
            pan.setTranslation(.zero, in: self)
        case .ended:
            let flick = -pan.velocity(in: self).y
            speed = abs(flick) > 50 ? flick : 0
        default: break
        }
        start()
    }

    /// Slows a flicked page the way the system's own lists slow down.
    private func glide(_ now: Double) {
        defer { lastFrame = now }
        guard speed != 0, lastFrame > 0, let reader else { return }
        let passed = min(now - lastFrame, 0.1)
        let rate = 1000 * log(UIScrollView.DecelerationRate.normal.rawValue)
        let slower = speed * exp(rate * passed)
        let way = (slower - speed) / rate
        speed = abs(slower) < 10 ? 0 : slower
        if !suviy_scroll(reader, way * contentScaleFactor), abs(way) * contentScaleFactor >= 1 { speed = 0 }
    }

    @objc private func pinch(_ pinch: UIPinchGestureRecognizer) {
        guard let reader else { return }
        speed = 0
        if pinch.state == .began { pinchStart = suviy_zoom(reader) }
        let percent = (Double(pinchStart) * pinch.scale).rounded()
        suviy_set_zoom(reader, UInt16(min(max(percent, 40), 400)))
        start()
    }
}
