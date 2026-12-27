import UIKit

/// The reader writes the letters one by one, and they become a hand of the reader's own.
/// Every letter kept is on the disk at once.
final class OwnHand: UIViewController {
    static let name = "Своя рука"

    private let own: OpaquePointer?
    private let done: () -> Void
    private let letters: [Character]
    private var at = 0
    private let glass = Glass()
    private let heading = UILabel()
    private let count = UILabel()
    private let words = UIImageView()
    private var clear: UIButton!
    private var back: UIButton!
    private var again: UIButton!
    private var onward: UIButton!
    private lazy var strip = UICollectionView(frame: .zero, collectionViewLayout: OwnHand.layout())

    init(settings: URL, done: @escaping () -> Void) {
        own = suviy_own_open(settings.path)
        self.done = done
        let all = suviy_own_letters()
        letters = all.map { String(cString: $0) }.map { $0.filter { !$0.isNewline }.map { $0 } } ?? []
        suviy_free(all)
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .fullScreen
        // Goes on where the reader stopped.
        at = letters.firstIndex { takes($0) == 0 } ?? 0
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    deinit { suviy_own_close(own) }

    private func code(_ letter: Character) -> UInt32 { letter.unicodeScalars.first?.value ?? 0 }
    private func takes(_ letter: Character) -> Int { Int(suviy_own_takes(own, code(letter))) }
    private var letter: Character { letters[at] }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        view.accessibilityIdentifier = "own-hand"
        let close = button("Готово", .plain()) { [weak self] in self?.finish() }
        back = button("Забрати останню", .plain()) { [weak self] in self?.takeBack() }
        heading.font = .preferredFont(forTextStyle: .title1)
        heading.textAlignment = .center
        heading.accessibilityIdentifier = "letter"
        count.font = .preferredFont(forTextStyle: .footnote)
        count.textColor = .secondaryLabel
        count.textAlignment = .center
        count.numberOfLines = 0
        words.contentMode = .scaleAspectFit
        words.tintColor = .label
        words.isAccessibilityElement = true
        words.accessibilityIdentifier = "own-words"
        glass.changed = { [weak self] in self?.follow() }
        clear = button("Стерти", .gray()) { [weak self] in self?.glass.clear() }
        again = button("Ще варіант", .gray()) { [weak self] in _ = self?.keep() }
        onward = button("Далі", .filled()) { [weak self] in self?.goOn() }
        let top = UIStackView(arrangedSubviews: [close, UIView(), back])
        let tools = UIStackView(arrangedSubviews: [clear, again, onward])
        tools.distribution = .fillEqually
        tools.spacing = 10
        strip.dataSource = self
        strip.delegate = self
        strip.backgroundColor = .clear
        strip.showsHorizontalScrollIndicator = false
        strip.register(UICollectionViewCell.self, forCellWithReuseIdentifier: "letter")
        let column = UIStackView(arrangedSubviews: [top, heading, count, glass, tools, strip, words])
        column.axis = .vertical
        column.spacing = 10
        column.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(column)
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            column.topAnchor.constraint(equalTo: safe.topAnchor, constant: 4),
            column.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -8),
            column.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
            column.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            strip.heightAnchor.constraint(equalToConstant: 52),
            words.heightAnchor.constraint(equalToConstant: 56),
            tools.heightAnchor.constraint(equalToConstant: 48),
        ])
        glass.setContentHuggingPriority(.defaultLow, for: .vertical)
        show(at)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        strip.layoutIfNeeded()
        strip.selectItem(at: IndexPath(item: at, section: 0), animated: false, scrollPosition: .centeredHorizontally)
    }

    /// A phone on its side has no room for a letter.
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        traitCollection.userInterfaceIdiom == .phone ? .portrait : .all
    }

    private func button(_ name: String, _ look: UIButton.Configuration, _ act: @escaping () -> Void) -> UIButton {
        var look = look
        look.title = name
        look.contentInsets = NSDirectionalEdgeInsets(top: 8, leading: 6, bottom: 8, trailing: 6)
        look.titleLineBreakMode = .byTruncatingTail
        return UIButton(configuration: look, primaryAction: UIAction { _ in act() })
    }

    private func show(_ index: Int) {
        at = index
        glass.clear()
        glass.accessibilityLabel = "Поле для літери \(letter)"
        strip.reloadData()
        strip.selectItem(at: IndexPath(item: at, section: 0), animated: true, scrollPosition: .centeredHorizontally)
        follow()
    }

    private func follow() {
        let written = takes(letter)
        heading.text = "Напиши «\(letter)»"
        count.text = written == 0
            ? advice
            : "Написано: \(written). Кілька варіантів роблять почерк живим."
        clear.isEnabled = !glass.tracks.isEmpty
        again.isEnabled = !glass.tracks.isEmpty && written < 6
        back.isEnabled = written > 0
        let picture = OwnHand.picture(own, view.bounds.width)
        words.image = picture
        words.accessibilityLabel = picture == nil ? "Тут з'явиться твій почерк" : "Твій почерк"
    }

    private var advice: String {
        if letter.isLowercase { return "Мала літера сідає між синіми лініями. Хвостик праворуч з'єднає її з наступною." }
        if letter.isUppercase { return "Велика літера стоїть на нижній синій лінії й сягає сірої вгорі." }
        return "Нижня синя лінія — рядок, верхня — висота малих літер."
    }

    /// Keeps what is on the glass as one more writing of the letter.
    private func keep() -> Bool {
        let tracks = glass.tracks
        guard !tracks.isEmpty else { return true }
        let points = tracks.flatMap { $0 }
        let lengths = tracks.map { UInt($0.count) }
        let trouble = points.withUnsafeBufferPointer { points in
            points.withMemoryRebound(to: (Float, Float, Float).self) { points in
                suviy_own_add(own, code(letter), points.baseAddress, lengths, UInt(lengths.count))
            }
        }
        guard tell(trouble) else { return false }
        glass.clear()
        strip.reloadItems(at: [IndexPath(item: at, section: 0)])
        strip.selectItem(at: IndexPath(item: at, section: 0), animated: false, scrollPosition: [])
        follow()
        return true
    }

    private func goOn() {
        // A letter has room for six writings; one more changes nothing.
        guard takes(letter) >= 6 || keep() else { return }
        show((at + 1) % letters.count)
    }

    private func takeBack() {
        guard tell(suviy_own_take_back(own, code(letter))) else { return }
        show(at)
    }

    /// False, and the reason on the screen, if something went wrong.
    private func tell(_ trouble: UnsafeMutablePointer<CChar>?) -> Bool {
        guard let trouble else { return true }
        let alert = UIAlertController(title: String(cString: trouble), message: nil, preferredStyle: .alert)
        suviy_free(trouble)
        alert.addAction(UIAlertAction(title: "Гаразд", style: .default))
        present(alert, animated: true)
        return false
    }

    private func finish() {
        // What is written but not yet kept is a letter too.
        guard takes(letter) >= 6 || keep() else { return }
        dismiss(animated: true, completion: done)
    }

    private static func layout() -> UICollectionViewLayout {
        let layout = UICollectionViewFlowLayout()
        layout.scrollDirection = .horizontal
        layout.itemSize = CGSize(width: 44, height: 50)
        layout.minimumLineSpacing = 2
        return layout
    }

    private static func picture(_ own: OpaquePointer?, _ width: Double) -> UIImage? {
        let path = UIBezierPath()
        suviy_own_sample(own, 50, Unmanaged.passUnretained(path).toOpaque(), addOutline)
        return path.isEmpty ? nil : drawing(path, CGSize(width: max(width - 32, 100), height: 56))
    }
}

extension OwnHand: UICollectionViewDataSource, UICollectionViewDelegate {
    func collectionView(_: UICollectionView, numberOfItemsInSection _: Int) -> Int { letters.count }

    func collectionView(_ list: UICollectionView, cellForItemAt index: IndexPath) -> UICollectionViewCell {
        let cell = list.dequeueReusableCell(withReuseIdentifier: "letter", for: index)
        let letter = letters[index.item], written = takes(letter)
        var text = UIListContentConfiguration.cell()
        text.text = String(letter)
        text.textProperties.alignment = .center
        text.textProperties.color = written > 0 ? .label : .tertiaryLabel
        text.secondaryText = written > 0 ? String(repeating: "•", count: written) : " "
        text.secondaryTextProperties.alignment = .center
        text.secondaryTextProperties.font = .systemFont(ofSize: 9)
        text.directionalLayoutMargins = .zero
        cell.contentConfiguration = text
        cell.isAccessibilityElement = true
        cell.accessibilityTraits = .button
        cell.accessibilityLabel = "\(letter), " + (written > 0 ? "написано \(written)" : "ще немає")
        cell.configurationUpdateHandler = { cell, state in
            var plate = UIBackgroundConfiguration.clear()
            plate.cornerRadius = 10
            plate.backgroundColor = state.isSelected ? .tertiarySystemFill : .clear
            cell.backgroundConfiguration = plate
        }
        return cell
    }

    func collectionView(_: UICollectionView, didSelectItemAt index: IndexPath) {
        guard takes(letter) >= 6 || keep() else { return }
        show(index.item)
    }
}

/// Where a letter is written: the line, the height of small letters, and the pen's tracks.
final class Glass: UIView {
    var changed: () -> Void = {}
    /// In heights of a small letter from the line, up.
    private(set) var tracks: [[(Float, Float, Float)]] = []
    private var last = CGPoint.zero
    private var pen: UITouch?
    /// Once a Pencil wrote here, fingers and the palm only rest.
    private var pencil = false

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .secondarySystemBackground
        layer.cornerRadius = 16
        clipsToBounds = true
        contentMode = .redraw
        isAccessibilityElement = true
        accessibilityTraits = .allowsDirectInteraction
        accessibilityIdentifier = "glass"
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    /// The height of a small letter. Tall ones take two, and tails one.
    private var unit: Double { min(bounds.height / 4, bounds.width / 3.2) }
    private var foot: Double { bounds.midY + 0.7 * unit }

    func clear() {
        tracks = []
        pen = nil
        setNeedsDisplay()
        changed()
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        let stylus = touches.first { $0.type == .pencil }
        if stylus != nil, let finger = pen, finger.type != .pencil {
            // The palm came down before the Pencil.
            tracks.removeLast()
            pen = nil
        }
        if stylus != nil { pencil = true }
        guard pen == nil, let touch = stylus ?? (pencil ? nil : touches.first) else { return }
        pen = touch
        tracks.append([])
        add(touch, event)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let pen, touches.contains(pen) { add(pen, event) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        add(pen, event)
        self.pen = nil
        changed()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with _: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        tracks.removeLast()
        self.pen = nil
        setNeedsDisplay()
        changed()
    }

    private func add(_ touch: UITouch, _ event: UIEvent?) {
        // A Pencil reports more often than the screen is drawn.
        for part in event?.coalescedTouches(for: touch) ?? [touch] {
            let point = part.preciseLocation(in: self)
            let force = part.type == .pencil && part.maximumPossibleForce > 0 ? part.force : 1
            if !tracks[tracks.count - 1].isEmpty, hypot(last.x - point.x, last.y - point.y) < 0.4 { continue }
            last = point
            tracks[tracks.count - 1].append(
                (Float(point.x / unit), Float((foot - point.y) / unit), Float(force)))
        }
        setNeedsDisplay()
    }

    override func draw(_: CGRect) {
        let line = { (y: Double, color: UIColor) in
            let path = UIBezierPath()
            path.move(to: CGPoint(x: 0, y: y))
            path.addLine(to: CGPoint(x: self.bounds.width, y: y))
            color.set()
            path.stroke()
        }
        line(foot, .systemBlue)
        line(foot - unit, .systemBlue.withAlphaComponent(0.55))
        for y in [foot - 2 * unit, foot + unit] { line(y, .separator) }
        UIColor.label.set()
        // The glass may have turned since.
        let place = { (p: (Float, Float, Float)) in (CGPoint(x: Double(p.0) * self.unit, y: self.foot - Double(p.1) * self.unit), Double(p.2)) }
        for track in tracks.map({ $0.map(place) }) {
            // As thick as the hand will write it.
            let width = { (force: Double) in 2 * 0.08 * self.unit * (0.45 + 0.55 * min(max(force, 0.2), 2.5)) }
            if track.count == 1, let (at, force) = track.first {
                let r = width(force) / 2
                UIBezierPath(ovalIn: CGRect(x: at.x - r, y: at.y - r, width: 2 * r, height: 2 * r)).fill()
            }
            for (a, b) in zip(track, track.dropFirst()) {
                let part = UIBezierPath()
                part.move(to: a.0)
                part.addLine(to: b.0)
                part.lineCapStyle = .round
                part.lineWidth = width((a.1 + b.1) / 2)
                part.stroke()
            }
        }
    }
}

/// Adds a closed outline to the `UIBezierPath` behind `context`.
func addOutline(_ context: UnsafeMutableRawPointer?, _ points: UnsafePointer<Float>?, _ count: UInt) {
    guard let context, let points, count > 0 else { return }
    let path = Unmanaged<UIBezierPath>.fromOpaque(context).takeUnretainedValue()
    for i in 0..<Int(count) {
        let point = CGPoint(x: Double(points[2 * i]), y: Double(points[2 * i + 1]))
        if i == 0 { path.move(to: point) } else { path.addLine(to: point) }
    }
    path.close()
}

/// The outlines as a picture no larger than `most`, in the colour of its view.
func drawing(_ path: UIBezierPath, _ most: CGSize) -> UIImage {
    // Tails may leave the line.
    let box = path.isEmpty ? CGRect(x: 0, y: 0, width: 1, height: 1) : path.bounds.insetBy(dx: -1, dy: -1)
    let small = min(1, most.height / box.height, most.width / box.width)
    let size = CGSize(width: box.width * small, height: box.height * small)
    return UIGraphicsImageRenderer(size: size).image { context in
        context.cgContext.scaleBy(x: small, y: small)
        context.cgContext.translateBy(x: -box.minX, y: -box.minY)
        path.fill()
    }.withRenderingMode(.alwaysTemplate)
}
