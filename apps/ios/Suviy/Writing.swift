import UIKit

/// A place between letters, counted in UTF-16 units.
private final class Place: UITextPosition {
    let at: Int
    init(_ at: Int) { self.at = at }
}

private final class Span: UITextRange {
    let range: Range<Int>
    init(_ range: Range<Int>) { self.range = range }
    override var start: UITextPosition { Place(range.lowerBound) }
    override var end: UITextPosition { Place(range.upperBound) }
    override var isEmpty: Bool { range.isEmpty }
}

private final class Row: UITextSelectionRect {
    private let box: CGRect
    private let first: Bool
    private let last: Bool
    init(_ box: CGRect, first: Bool, last: Bool) {
        (self.box, self.first, self.last) = (box, first, last)
    }
    override var rect: CGRect { box }
    override var writingDirection: NSWritingDirection { .leftToRight }
    override var containsStart: Bool { first }
    override var containsEnd: Bool { last }
    override var isVertical: Bool { false }
}

/// A tap puts the caret at the nearest edge of a word. An end of a line is such an edge too;
/// without it a tap beside "Лист." would jump over the full stop to the next line.
final class Words: UITextInputStringTokenizer {
    private weak var paper: Paper?
    init(paper: Paper) {
        self.paper = paper
        super.init(textInput: paper)
    }
    override func isPosition(
        _ position: UITextPosition, atBoundary granularity: UITextGranularity, inDirection direction: UITextDirection
    ) -> Bool {
        if granularity == .word, let paper, let at = (position as? Place)?.at {
            let before = at == 0 ? "\n" : paper.text(in: Span(at - 1..<at))
            let after = paper.text(in: Span(at..<at + 1)) ?? ""
            if before == "\n" || after.isEmpty || after == "\n" { return true }
        }
        if granularity == .line, let paper, let at = (position as? Place)?.at {
            let row = paper.row(at)
            return at == (back(direction) ? row.lowerBound : row.upperBound)
        }
        return super.isPosition(position, atBoundary: granularity, inDirection: direction)
    }

    // Only the page knows where its rows end, for Command and an arrow.
    private func back(_ direction: UITextDirection) -> Bool {
        direction == .storage(.backward) || direction == .layout(.left) || direction == .layout(.up)
    }
    override func position(
        from position: UITextPosition, toBoundary granularity: UITextGranularity, inDirection direction: UITextDirection
    ) -> UITextPosition? {
        guard granularity == .line, let paper, let at = (position as? Place)?.at else {
            return super.position(from: position, toBoundary: granularity, inDirection: direction)
        }
        // From an edge the way goes on to the next one, and none is left at the end of the text:
        // the system walks until it gets nowhere, so the same place again would hold it forever.
        if back(direction) {
            let edge = paper.row(at).lowerBound
            if edge < at { return Place(edge) }
            return at > 0 ? Place(min(paper.row(at - 1).lowerBound, at - 1)) : nil
        }
        let edge = paper.row(at).upperBound
        if edge > at { return Place(edge) }
        return at < paper.length ? Place(max(paper.row(at + 1).upperBound, at + 1)) : nil
    }
    override func isPosition(
        _ position: UITextPosition, withinTextUnit granularity: UITextGranularity, inDirection direction: UITextDirection
    ) -> Bool {
        guard granularity == .line else {
            return super.isPosition(position, withinTextUnit: granularity, inDirection: direction)
        }
        return rangeEnclosingPosition(position, with: granularity, inDirection: direction) != nil
    }
    override func rangeEnclosingPosition(
        _ position: UITextPosition, with granularity: UITextGranularity, inDirection direction: UITextDirection
    ) -> UITextRange? {
        guard granularity == .line, let paper, let at = (position as? Place)?.at else {
            return super.rangeEnclosingPosition(position, with: granularity, inDirection: direction)
        }
        // At an edge the direction tells which row is meant. To underline a corrected word the
        // system goes on from the end of each row, and stops only when there is no other.
        let row = paper.row(at)
        if back(direction) {
            if row.lowerBound < at { return Span(row) }
            return at > 0 ? Span(min(paper.row(at - 1).lowerBound, at - 1)..<at) : nil
        }
        if row.upperBound > at { return Span(row) }
        return at < paper.length ? Span(at..<max(paper.row(at + 1).upperBound, at + 1)) : nil
    }
}

/// The editor keeps its own history; the system's gestures and keys only ask for it.
final class History: UndoManager {
    private weak var paper: Paper?
    init(paper: Paper) {
        self.paper = paper
        super.init()
    }
    override var canUndo: Bool { paper?.reader.map { suviy_can_undo($0) } ?? false }
    override var canRedo: Bool { paper?.reader.map { suviy_can_redo($0) } ?? false }
    override func undo() { paper?.change { suviy_undo($0) } }
    override func redo() { paper?.change { suviy_redo($0) } }
}

/// The system's keyboard, autocorrection, caret and selection over the text the editor draws.
extension Paper: UITextInput {
    override var canBecomeFirstResponder: Bool { writes && reader != nil }
    override func becomeFirstResponder() -> Bool {
        let taken = super.becomeFirstResponder()
        if taken { edit(true) }
        return taken
    }
    override func resignFirstResponder() -> Bool {
        let left = super.resignFirstResponder()
        if left { edit(false) }
        return left
    }
    private func edit(_ now: Bool) {
        showCaret(now)
        writing(now)
        if let reader { suviy_set_editing(reader, now); start() }
        if now { if phone { bar.follow() } else { followShortcuts() } }
        followCaret()
    }
    private var marks: [UITextSelectionDisplayInteraction] {
        interactions.compactMap { $0 as? UITextSelectionDisplayInteraction }
    }
    /// A touch does this by itself, a keyboard that comes without one does not.
    private func showCaret(_ shown: Bool) { marks.forEach { $0.isActivated = shown } }
    override var undoManager: UndoManager? { writes ? history : super.undoManager }

    func beginWriting() {
        let hands = UITextInteraction(for: .editable)
        hands.textInput = self
        addInteraction(hands)
        NotificationCenter.default.addObserver(
            self, selector: #selector(keyboardMoved), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        accessibilityTraits = []
        if !phone { fillShortcuts() }
        #if DEBUG
        if ProcessInfo.processInfo.environment["SUVIY_WRITE"] == "look" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.asksForLook() }
        }
        if ProcessInfo.processInfo.environment["SUVIY_WRITE"] == "own" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                var top = self.window?.rootViewController
                while let next = top?.presentedViewController { top = next }
                top?.present(OwnHand(settings: Paper.settings) {}, animated: false)
            }
        }
        if ProcessInfo.processInfo.environment["SUVIY_WRITE"] == "now" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                self.change { suviy_select($0, suviy_length($0), suviy_length($0)) }
                _ = self.becomeFirstResponder()
            }
        }
        #endif
    }

    @objc private func keyboardMoved(_ note: Notification) {
        guard let window,
              let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let inside = convert(window.convert(frame, from: nil), from: window)
        keyboard = max(bounds.maxY - inside.minY, 0)
        if isFirstResponder { edited() }
    }

    /// The system draws the caret again where the page has moved it.
    func followCaret() {
        marks.forEach { $0.setNeedsSelectionUpdate() }
    }

    private func edited() {
        guard let reader else { return }
        _ = suviy_reveal(reader)
        if suviy_unsaved(reader) { changed() }
        if phone { bar.follow() } else { followShortcuts() }
        start()
    }

    /// A change the keyboard did not ask for, so it has to be told.
    func change(_ act: (OpaquePointer) -> Bool) {
        guard let reader else { return }
        marked = nil
        inputDelegate?.textWillChange(self)
        inputDelegate?.selectionWillChange(self)
        _ = act(reader)
        inputDelegate?.selectionDidChange(self)
        inputDelegate?.textDidChange(self)
        edited()
    }

    var length: Int { reader.map { Int(suviy_length($0)) } ?? 0 }
    private var selected: Range<Int> {
        guard let reader else { return 0..<0 }
        let range = suviy_selected(reader)
        return Int(range.start)..<Int(range.end)
    }
    private func points(_ box: SuviyBox) -> CGRect {
        let scale = contentScaleFactor
        return CGRect(x: CGFloat(box.x) / scale, y: CGFloat(box.y) / scale,
                      width: CGFloat(box.width) / scale, height: CGFloat(box.height) / scale)
    }

    // MARK: The file

    var caret: Int { selected.upperBound }

    /// The file's bytes, and whether its old encoding had to become UTF-8; nil while it is read.
    func contents() -> (Data, Bool)? {
        guard let reader else { return nil }
        var data = Data()
        var done = false
        let changed = withUnsafeMutablePointer(to: &data) { data in
            suviy_contents(reader, data, { data, bytes, length in
                guard let bytes, length > 0 else { return }
                data?.assumingMemoryBound(to: Data.self).pointee.append(bytes, count: Int(length))
            }, &done)
        }
        return done ? (data, changed) : nil
    }

    func written(_ url: URL) { if let reader { suviy_written(reader, url.path) } }

    func reread(_ url: URL) {
        guard let reader else { return }
        marked = nil
        inputDelegate?.textWillChange(self)
        suviy_reread(reader, url.path)
        inputDelegate?.textDidChange(self)
        start()
    }

    // MARK: Text

    var hasText: Bool { length > 0 }

    func insertText(_ text: String) {
        guard let reader else { return }
        if let old = marked {
            marked = nil
            _ = suviy_replace(reader, UInt(old.lowerBound), UInt(old.upperBound), text)
        } else {
            _ = suviy_write(reader, text)
        }
        edited()
    }

    func deleteBackward() {
        guard let reader else { return }
        marked = nil
        _ = suviy_erase(reader)
        edited()
    }

    func text(in range: UITextRange) -> String? {
        guard let reader, let range = (range as? Span)?.range else { return nil }
        return message(suviy_text(reader, UInt(range.lowerBound), UInt(range.upperBound)))
    }

    func replace(_ range: UITextRange, withText text: String) {
        guard let reader, let range = (range as? Span)?.range else { return }
        marked = nil
        _ = suviy_replace(reader, UInt(range.lowerBound), UInt(range.upperBound), text)
        edited()
    }

    var selectedTextRange: UITextRange? {
        get { reader == nil ? nil : Span(selected) }
        set {
            guard let reader, let range = (newValue as? Span)?.range, range != selected else { return }
            // Capitals and suggestions depend on where the caret is.
            inputDelegate?.selectionWillChange(self)
            _ = suviy_select(reader, UInt(range.lowerBound), UInt(range.upperBound))
            inputDelegate?.selectionDidChange(self)
            edited()
        }
    }

    var markedTextRange: UITextRange? { marked.map(Span.init) }

    func setMarkedText(_ text: String?, selectedRange: NSRange) {
        guard let reader else { return }
        let old = marked ?? selected
        let text = text ?? ""
        _ = suviy_replace(reader, UInt(old.lowerBound), UInt(old.upperBound), text)
        let start = old.lowerBound
        marked = text.isEmpty ? nil : start..<start + text.utf16.count
        let from = start + min(selectedRange.location, text.utf16.count)
        _ = suviy_select(reader, UInt(from), UInt(min(from + selectedRange.length, start + text.utf16.count)))
        edited()
    }

    func unmarkText() { marked = nil }

    // MARK: Places

    var beginningOfDocument: UITextPosition { Place(0) }
    var endOfDocument: UITextPosition { Place(length) }

    func textRange(from: UITextPosition, to: UITextPosition) -> UITextRange? {
        guard let a = (from as? Place)?.at, let b = (to as? Place)?.at else { return nil }
        return Span(min(a, b)..<max(a, b))
    }

    func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
        guard let at = (position as? Place)?.at, (0...length).contains(at + offset) else { return nil }
        return Place(at + offset)
    }

    func position(from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int) -> UITextPosition? {
        guard let reader, let at = (position as? Place)?.at else { return nil }
        switch direction {
        case .left: return step(at, -offset)
        case .right: return step(at, offset)
        case .up, .down:
            let caret = suviy_caret(reader, UInt(at))
            let rows = Float(direction == .up ? -offset : offset)
            return Place(Int(suviy_nearest(reader, caret.x, caret.y + (rows + 0.5) * caret.height)))
        @unknown default: return nil
        }
    }

    /// The row of the page a caret stands on.
    func row(_ at: Int) -> Range<Int> {
        guard let reader else { return at..<at }
        let caret = suviy_caret(reader, UInt(at))
        let middle = caret.y + caret.height / 2
        let start = Int(suviy_nearest(reader, 0, middle))
        return start..<max(start, Int(suviy_nearest(reader, Float(bounds.width * contentScaleFactor), middle)))
    }

    /// Moves by whole letters, so a caret never stands inside an emoji.
    private func step(_ at: Int, _ count: Int) -> UITextPosition? {
        guard let reader else { return nil }
        let reach = 64 * max(abs(count), 1)
        let from = count < 0 ? max(at - reach, 0) : at
        let to = count < 0 ? at : min(at + reach, length)
        guard let near = message(suviy_text(reader, UInt(from), UInt(to))) else { return nil }
        let letters = count < 0 ? near.suffix(-count) : near.prefix(count)
        return Place(at + (count < 0 ? -letters.utf16.count : letters.utf16.count))
    }

    func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
        let (a, b) = ((position as? Place)?.at ?? 0, (other as? Place)?.at ?? 0)
        return a < b ? .orderedAscending : a > b ? .orderedDescending : .orderedSame
    }

    func offset(from: UITextPosition, to: UITextPosition) -> Int {
        ((to as? Place)?.at ?? 0) - ((from as? Place)?.at ?? 0)
    }

    func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
        direction == .left || direction == .up ? range.start : range.end
    }

    func characterRange(byExtending position: UITextPosition, in direction: UITextLayoutDirection) -> UITextRange? {
        guard let other = self.position(from: position, in: direction, offset: 1) else { return nil }
        return textRange(from: position, to: other)
    }

    func baseWritingDirection(for position: UITextPosition, in direction: UITextStorageDirection) -> NSWritingDirection {
        .leftToRight
    }

    func setBaseWritingDirection(_ writingDirection: NSWritingDirection, for range: UITextRange) {}

    // MARK: Geometry

    func caretRect(for position: UITextPosition) -> CGRect {
        guard let reader, let at = (position as? Place)?.at else { return .zero }
        var box = points(suviy_caret(reader, UInt(at)))
        box.origin.x -= 1
        box.size.width = 2
        return box
    }

    private func rows(_ range: Range<Int>) -> [CGRect] {
        guard let reader, !range.isEmpty else { return [] }
        return [SuviyBox](unsafeUninitializedCapacity: 256) { boxes, count in
            count = Int(suviy_boxes(reader, UInt(range.lowerBound), UInt(range.upperBound), boxes.baseAddress, 256))
        }.map(points)
    }

    func firstRect(for range: UITextRange) -> CGRect {
        guard let range = range as? Span else { return .zero }
        return rows(range.range).first ?? caretRect(for: range.start)
    }

    func selectionRects(for range: UITextRange) -> [UITextSelectionRect] {
        guard let range = (range as? Span)?.range else { return [] }
        let rows = rows(range)
        return rows.enumerated().map { Row($1, first: $0 == 0, last: $0 == rows.count - 1) }
    }

    func closestPosition(to point: CGPoint) -> UITextPosition? {
        guard let reader else { return nil }
        let scale = contentScaleFactor
        return Place(Int(suviy_nearest(reader, Float(point.x * scale), Float(point.y * scale))))
    }

    func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? {
        guard let near = closestPosition(to: point) as? Place, let range = (range as? Span)?.range else { return nil }
        return Place(min(max(near.at, range.lowerBound), range.upperBound))
    }

    func characterRange(at point: CGPoint) -> UITextRange? {
        guard let near = closestPosition(to: point) else { return nil }
        return characterRange(byExtending: near, in: .right)
    }

    // MARK: Menu and hardware keys

    /// Lines drawn by hand, in the order the editor keeps them.
    func styleNames() -> [String] {
        var names: [String] = []
        while let reader, let name = message(suviy_style_name(reader, UInt(names.count))) { names.append(name) }
        return names
    }

    func styles() -> UIMenu {
        // Asked each time it opens, since the caret has moved.
        let items = UIDeferredMenuElement.uncached { [weak self] show in show(self?.styleItems() ?? []) }
        return UIMenu(title: "Від руки", image: UIImage(systemName: "pencil.and.outline"), children: [items])
    }
    private func styleItems() -> [UIMenuElement] {
        let styles = styleNames().enumerated().map { style, name in
            UIAction(title: name, image: Bar.picture(style), state: has(style) ? .on : .off) { [weak self] _ in self?.style(style) }
        }
        let clear = UIAction(title: Bar.clearName, image: Bar.clearPicture, attributes: styled ? [] : .disabled) { [weak self] _ in
            self?.clearStyles()
        }
        return styles + [UIMenu(options: .displayInline, children: [clear])]
    }
    /// The selection or the place of the caret has this style.
    func has(_ style: Int) -> Bool { reader.map { suviy_styles_here($0) & (1 << UInt32(style)) != 0 } ?? false }
    /// There is a style to clear.
    var styled: Bool { reader.map { suviy_styled($0) } ?? false }

    private var phone: Bool { traitCollection.userInterfaceIdiom == .phone }
    override var inputAccessoryView: UIView? { writes && reader != nil && phone ? bar : nil }

    /// The usual styles in the row iPad has above its keyboard; the button above the page has all.
    private func fillShortcuts() {
        let names = styleNames()
        let shortcuts = [0, 3, 4, 6].filter { $0 < names.count }.map { style in
            let act = UIAction(image: Bar.picture(style)) { [weak self] _ in self?.style(style) }
            let item = UIBarButtonItem(primaryAction: act)
            item.accessibilityLabel = names[style]
            item.tag = style
            return item
        }
        let clear = UIBarButtonItem(primaryAction: UIAction(image: Bar.clearPicture) { [weak self] _ in self?.clearStyles() })
        clear.accessibilityLabel = Bar.clearName
        clear.tag = -1
        inputAssistantItem.trailingBarButtonGroups = [
            UIBarButtonItemGroup(barButtonItems: shortcuts + [clear], representativeItem: nil),
        ]
    }
    private func followShortcuts() {
        for item in inputAssistantItem.trailingBarButtonGroups.flatMap(\.barButtonItems) {
            if item.tag < 0 { item.isEnabled = styled } else { item.isSelected = has(item.tag) }
        }
    }

    @objc func clearStyles() {
        guard writes else { return }
        unmarkText()
        change { suviy_clear_styles($0) }
    }

    func style(_ style: Int) {
        guard writes else { return }
        unmarkText()
        change { suviy_style($0, UInt(style)) }
    }

    func editMenu(for textRange: UITextRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
        guard writes, !textRange.isEmpty else { return UIMenu(children: suggestedActions) }
        return UIMenu(children: suggestedActions + [styles()])
    }

    override var keyCommands: [UIKeyCommand]? {
        guard writes else { return nil }
        return [
            UIKeyCommand(title: "Підкреслити", action: #selector(underline), input: "u", modifierFlags: .command),
            UIKeyCommand(title: "Закреслити", action: #selector(strike), input: "x", modifierFlags: [.command, .shift]),
            UIKeyCommand(title: Bar.clearName, action: #selector(clearStyles), input: "\\", modifierFlags: .command),
        ]
    }

    @objc private func underline() { style(0) }
    @objc private func strike() { style(3) }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        switch action {
        case #selector(copy(_:)), #selector(cut(_:)): return writes && !selected.isEmpty
        case #selector(paste(_:)): return writes && UIPasteboard.general.hasStrings
        case #selector(selectAll(_:)): return writes && hasText && selected.count < length
        case #selector(select(_:)): return writes && hasText && selected.isEmpty
        default: return super.canPerformAction(action, withSender: sender)
        }
    }

    override func copy(_ sender: Any?) {
        UIPasteboard.general.string = text(in: Span(selected))
    }

    override func cut(_ sender: Any?) {
        copy(sender)
        change { suviy_erase($0) }
    }

    override func paste(_ sender: Any?) {
        guard let text = UIPasteboard.general.string else { return }
        change { suviy_write($0, text) }
    }

    override func selectAll(_ sender: Any?) {
        change { suviy_select($0, 0, suviy_length($0)) }
    }

    override func select(_ sender: Any?) {
        let caret = Place(selected.lowerBound)
        let word = tokenizer.rangeEnclosingPosition(caret, with: .word, inDirection: .storage(.backward))
            ?? tokenizer.rangeEnclosingPosition(caret, with: .word, inDirection: .storage(.forward))
        if let word = (word as? Span)?.range {
            change { suviy_select($0, UInt(word.lowerBound), UInt(word.upperBound)) }
        }
    }
}
