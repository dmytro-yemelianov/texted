import UIKit

/// How the text looks: the hand, what it holds, the size, the ink and the paper. Every choice
/// shows on the page at once.
final class Look: UIViewController {
    static let name = "Вигляд тексту"
    static var picture: UIImage? { UIImage(systemName: "textformat") }
    private var height: Double { flourishes.isHidden ? 438 : 478 }
    /// How many hands come with the app. The reader's own follows them.
    private static let builtIn = 3
    private static let low = UISheetPresentationController.Detent.Identifier("low")

    private weak var paper: Paper?
    /// The keyboard was there before and comes back.
    private let wrote: Bool
    private var hands: [UIButton] = []
    private var inks: [UIButton] = []
    private var tools: [UIButton] = []
    private var rulings: [UIButton] = []
    private var tints: [UIButton] = []
    private let flourishes = UISegmentedControl()
    private let size = UISlider()
    private var reader: OpaquePointer? { paper?.reader }

    init(paper: Paper, from button: UIBarButtonItem?) {
        self.paper = paper
        wrote = paper.isFirstResponder
        super.init(nibName: nil, bundle: nil)
        flourishes.isHidden = paper.reader.map { suviy_flourishes($0) < 0 } ?? true
        if let button, paper.traitCollection.userInterfaceIdiom != .phone {
            modalPresentationStyle = .popover
            preferredContentSize = CGSize(width: 380, height: height)
            popoverPresentationController?.sourceItem = button
            settle(popoverPresentationController?.adaptiveSheetPresentationController)
        } else {
            modalPresentationStyle = .pageSheet
            settle(sheetPresentationController)
        }
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    /// Low enough to leave the text in sight, and the text keeps its colours.
    private func settle(_ sheet: UISheetPresentationController?) {
        sheet?.detents = [.custom(identifier: Look.low) { [weak self] in min(self?.height ?? 0, $0.maximumDetentValue * 0.6) }]
        sheet?.largestUndimmedDetentIdentifier = Look.low
        sheet?.prefersGrabberVisible = true
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .secondarySystemBackground
        view.accessibilityIdentifier = "look"
        var rows: [UIView] = []
        while let name = paper?.message(suviy_hand_name(UInt(hands.count))) {
            let hand = hands.count
            let button = button(name) { [weak self] in self?.change { suviy_set_hand($0, UInt(hand)) } }
            button.contentHorizontalAlignment = .leading
            button.heightAnchor.constraint(equalToConstant: 46).isActive = true
            button.configurationUpdateHandler = { button in
                button.configuration?.background.backgroundColor = button.isSelected ? .tertiarySystemFill : .clear
            }
            let mark = UIImageView(image: UIImage(systemName: "checkmark"))
            mark.tintColor = .label
            mark.tag = 1
            mark.translatesAutoresizingMaskIntoConstraints = false
            button.addSubview(mark)
            NSLayoutConstraint.activate([
                mark.trailingAnchor.constraint(equalTo: button.trailingAnchor, constant: -14),
                mark.centerYAnchor.constraint(equalTo: button.centerYAnchor),
            ])
            button.configuration?.image = Look.sample(hand)
            hands.append(button)
            rows.append(hand < Look.builtIn ? button : beside(button))
        }
        if hands.count == Look.builtIn {
            let first = button("Написати літери своєю рукою") { [weak self] in self?.writeLetters() }
            first.configuration?.title = "Своя рука…"
            first.configuration?.image = UIImage(systemName: "pencil.and.scribble")
            first.configuration?.imagePadding = 10
            first.configuration?.baseForegroundColor = .label
            first.contentHorizontalAlignment = .leading
            first.heightAnchor.constraint(equalToConstant: 46).isActive = true
            rows.append(first)
        }
        rows.append(sweeps())
        while let name = paper?.message(suviy_tool_name(UInt(tools.count))) {
            let tool = tools.count
            let button = button(name) { [weak self] in self?.change { suviy_set_tool($0, UInt(tool)) } }
            button.configuration?.image = Look.stroke(tool)
            button.configuration?.contentInsets = .zero
            // The pencils differ by their hardness.
            let short = tool < 3 ? ["Перо", "Кулька", "Гель"][tool] : name.components(separatedBy: " ").last ?? name
            button.configuration?.attributedTitle = AttributedString(
                short, attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: 11, weight: .medium)]))
            button.configuration?.imagePlacement = .top
            button.configuration?.imagePadding = 1
            tools.append(plated(button, 52))
        }
        rows.append(line(tools))
        rows.append(sizes())
        while let name = paper?.message(suviy_ink_name(UInt(inks.count))) {
            let ink = inks.count
            let button = button(name) { [weak self] in self?.change { suviy_set_ink($0, UInt(ink)) } }
            button.heightAnchor.constraint(equalToConstant: 44).isActive = true
            // The system would lay a plate under the chosen one.
            button.configurationUpdateHandler = { $0.configuration?.background.backgroundColor = .clear }
            inks.append(button)
        }
        rows.append(line(inks))
        while let name = paper?.message(suviy_ruling_name(UInt(rulings.count))) {
            let ruling = rulings.count
            let button = button("Папір: \(name.lowercased())") { [weak self] in self?.change { suviy_set_ruling($0, UInt(ruling)) } }
            button.configuration?.image = Look.sheet(ruling)
            rulings.append(plated(button, 44))
        }
        for (warm, name) in [(false, "Білий папір"), (true, "Кремовий папір")] {
            let button = button(name) { [weak self] in self?.change { suviy_set_warm($0, warm) } }
            button.configurationUpdateHandler = { $0.configuration?.background.backgroundColor = .clear }
            button.heightAnchor.constraint(equalToConstant: 44).isActive = true
            tints.append(button)
        }
        rows.append(line(rulings + tints))
        let stack = UIStackView(arrangedSubviews: rows)
        stack.axis = .vertical
        stack.spacing = 4
        stack.setCustomSpacing(10, after: rows[Look.builtIn])
        // A phone on its side is lower than the sheet.
        let scroll = UIScrollView()
        scroll.alwaysBounceVertical = false
        for view in [scroll, stack] { view.translatesAutoresizingMaskIntoConstraints = false }
        view.addSubview(scroll)
        scroll.addSubview(stack)
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: safe.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            stack.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor, constant: 22),
            stack.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor, constant: -8),
            stack.leadingAnchor.constraint(equalTo: scroll.frameLayoutGuide.leadingAnchor, constant: 16),
            stack.trailingAnchor.constraint(equalTo: scroll.frameLayoutGuide.trailingAnchor, constant: -16),
        ])
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (look: Look, _) in
            // The paper takes its new colours first.
            DispatchQueue.main.async { look.follow() }
        }
        follow()
    }

    /// The reader's own hand, and the way back to its letters.
    private func beside(_ hand: UIButton) -> UIView {
        let more = button("Писати літери далі") { [weak self] in self?.writeLetters() }
        more.configuration?.image = UIImage(systemName: "pencil.and.scribble")
        more.configuration?.baseForegroundColor = .label
        more.widthAnchor.constraint(equalToConstant: 52).isActive = true
        let row = UIStackView(arrangedSubviews: [hand, more])
        row.spacing = 4
        return row
    }

    private func writeLetters() {
        guard let paper, let reader else { return }
        let had = suviy_hand_name(UInt(Look.builtIn))
        suviy_free(had)
        let page = OwnHand(settings: Paper.settings) { [weak paper] in
            // A new hand is there to be used.
            let name = suviy_hand_name(UInt(Look.builtIn))
            if had == nil, name != nil { suviy_set_hand(reader, UInt(Look.builtIn)) }
            if name == nil, suviy_hand(reader) < 0 { suviy_set_hand(reader, 0) }
            suviy_free(name)
            paper?.restyled()
        }
        let host = presentingViewController
        dismiss(animated: true) { host?.present(page, animated: true) }
    }

    private func line(_ buttons: [UIView]) -> UIView {
        let row = UIStackView(arrangedSubviews: buttons)
        row.distribution = .fillEqually
        return row
    }

    /// The chosen one lies on a plate.
    private func plated(_ button: UIButton, _ height: Double) -> UIButton {
        button.heightAnchor.constraint(equalToConstant: height).isActive = true
        button.configuration?.baseForegroundColor = .label
        button.configurationUpdateHandler = { button in
            button.configuration?.background.backgroundColor = button.isSelected ? .tertiarySystemFill : .clear
            button.configuration?.background.cornerRadius = 10
        }
        return button
    }

    /// Only some hands have capitals that sweep out.
    private func sweeps() -> UIView {
        while let name = paper?.message(suviy_flourishes_name(UInt(flourishes.numberOfSegments))) {
            flourishes.insertSegment(withTitle: name, at: flourishes.numberOfSegments, animated: false)
        }
        flourishes.accessibilityLabel = "Розчерки"
        flourishes.addAction(UIAction { [weak self] _ in
            guard let self else { return }
            change { suviy_set_flourishes($0, UInt(self.flourishes.selectedSegmentIndex)) }
        }, for: .valueChanged)
        flourishes.heightAnchor.constraint(equalToConstant: 36).isActive = true
        return flourishes
    }

    private func button(_ name: String, _ act: @escaping () -> Void) -> UIButton {
        let button = UIButton(configuration: .plain(), primaryAction: UIAction { _ in act() })
        button.accessibilityLabel = name
        button.showsLargeContentViewer = true
        button.largeContentTitle = name
        button.addInteraction(UILargeContentViewerInteraction())
        return button
    }

    private func sizes() -> UIView {
        func letter(_ size: Double) -> UIView {
            let label = UILabel()
            label.text = "А"
            label.font = .systemFont(ofSize: size)
            label.isAccessibilityElement = false
            label.setContentHuggingPriority(.required, for: .horizontal)
            return label
        }
        size.minimumValue = 50
        size.maximumValue = 250
        size.accessibilityLabel = "Розмір літер"
        size.addAction(UIAction { [weak self] _ in
            guard let self else { return }
            change { suviy_set_zoom($0, UInt16(self.size.value.rounded())) }
        }, for: .valueChanged)
        let row = UIStackView(arrangedSubviews: [letter(15), size, letter(26)])
        row.spacing = 12
        row.alignment = .center
        row.isLayoutMarginsRelativeArrangement = true
        row.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 0, leading: 12, bottom: 0, trailing: 12)
        row.heightAnchor.constraint(equalToConstant: 48).isActive = true
        return row
    }

    private func change(_ act: (OpaquePointer) -> Void) {
        guard let reader else { return }
        act(reader)
        paper?.restyled()
        follow()
    }

    private func follow() {
        guard let reader else { return }
        for (hand, button) in hands.enumerated() {
            button.isSelected = suviy_hand(reader) == hand
            button.viewWithTag(1)?.isHidden = !button.isSelected
            button.configuration?.baseForegroundColor = .label
        }
        for (tool, button) in tools.enumerated() { button.isSelected = suviy_tool(reader) == tool }
        for (ruling, button) in rulings.enumerated() { button.isSelected = suviy_ruling(reader) == ruling }
        let dark = traitCollection.userInterfaceStyle == .dark
        for (warm, button) in tints.enumerated() {
            button.isSelected = suviy_warm(reader) == warm
            let paper: UInt32 = warm == 0 ? (dark ? 0x1e1e1e : 0xffffff) : (dark ? 0x4a3f2c : 0xf3e4c0)
            button.configuration?.image = Look.drop(UIColor(rgb: paper), button.isSelected, rim: true)
        }
        let sweeps = Int(suviy_flourishes(reader))
        flourishes.selectedSegmentIndex = sweeps
        if flourishes.isHidden != (sweeps < 0) {
            flourishes.isHidden = sweeps < 0
            preferredContentSize.height = height
            let sheet = sheetPresentationController ?? popoverPresentationController?.adaptiveSheetPresentationController
            sheet?.animateChanges { sheet?.invalidateDetents() }
        }
        for (ink, button) in inks.enumerated() {
            button.isSelected = suviy_ink(reader) == ink
            button.configuration?.image = Look.drop(UIColor(rgb: suviy_ink_colour(reader, UInt(ink))), button.isSelected)
        }
        if !size.isTracking { size.value = Float(suviy_zoom(reader)) }
        size.accessibilityValue = "\(suviy_zoom(reader)) %"
    }

    /// The chosen ink has a ring around it, so it is told apart without colour too.
    private static func drop(_ colour: UIColor, _ chosen: Bool, rim: Bool = false) -> UIImage {
        UIGraphicsImageRenderer(size: CGSize(width: 36, height: 36)).image { _ in
            colour.set()
            let drop = UIBezierPath(ovalIn: CGRect(x: 6, y: 6, width: 24, height: 24))
            drop.fill()
            if rim {
                // Paper is too close to the sheet's own colour to stand out by itself.
                UIColor.gray.set()
                drop.stroke()
            }
            guard chosen else { return }
            let ring = UIBezierPath(ovalIn: CGRect(x: 1.5, y: 1.5, width: 33, height: 33))
            ring.lineWidth = 2
            ring.stroke()
        }.withRenderingMode(.alwaysOriginal)
    }

    /// A letter by the tool, with the grain of its ink.
    private static func stroke(_ tool: Int) -> UIImage? {
        final class Letter { var image: CGImage? }
        let letter = Letter()
        let scale = 3.0
        suviy_tool_sample(UInt(tool), Float(44 * scale), Unmanaged.passUnretained(letter).toOpaque()) { context, ink, width, height in
            guard let context, let ink else { return }
            let (width, height) = (Int(width), Int(height))
            var pixels = [UInt8](repeating: 0, count: width * height * 4)
            for i in 0..<width * height * 4 { pixels[i] = ink[i / 4] }
            let bitmap = CGContext(
                data: &pixels, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            Unmanaged<Letter>.fromOpaque(context).takeUnretainedValue().image = bitmap?.makeImage()
        }
        return letter.image.map { UIImage(cgImage: $0, scale: scale, orientation: .up).withRenderingMode(.alwaysTemplate) }
    }

    /// A small sheet of the paper: plain, with lines or with squares.
    private static func sheet(_ ruling: Int) -> UIImage {
        UIGraphicsImageRenderer(size: CGSize(width: 26, height: 30)).image { _ in
            let edge = UIBezierPath(roundedRect: CGRect(x: 1, y: 1, width: 24, height: 28), cornerRadius: 3)
            edge.lineWidth = 1.5
            edge.stroke()
            guard ruling > 0 else { return }
            let lines = UIBezierPath()
            for y in stride(from: 7.0, to: 28, by: ruling == 1 ? 7 : 5.5) {
                lines.move(to: CGPoint(x: 1, y: y))
                lines.addLine(to: CGPoint(x: 25, y: y))
            }
            if ruling == 2 {
                for x in stride(from: 7.0, to: 24, by: 6) {
                    lines.move(to: CGPoint(x: x, y: 1))
                    lines.addLine(to: CGPoint(x: x, y: 29))
                }
            }
            lines.lineWidth = 0.8
            lines.stroke()
        }.withRenderingMode(.alwaysTemplate)
    }

    /// The hand's name as it writes it.
    private static func sample(_ hand: Int) -> UIImage {
        let path = UIBezierPath()
        suviy_sample(UInt(hand), 34, Unmanaged.passUnretained(path).toOpaque(), addOutline)
        return drawing(path, CGSize(width: 250, height: 46))
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        // A popover stands over the text and moves nothing.
        let sheet = presentationController is UISheetPresentationController
        if !isBeingDismissed { paper?.shade(sheet ? view.bounds.height : 0) }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        paper?.shade(0)
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if wrote { _ = paper?.becomeFirstResponder() }
    }
}

extension UIColor {
    convenience init(rgb: UInt32) {
        let part = { (shift: UInt32) in CGFloat((rgb >> shift) & 255) / 255 }
        self.init(red: part(16), green: part(8), blue: part(0), alpha: 1)
    }
}
