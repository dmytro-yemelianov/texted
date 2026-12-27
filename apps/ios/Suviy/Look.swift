import UIKit

/// How the text looks: the hand that writes it, its size and its ink. Every choice shows on the
/// page at once.
final class Look: UIViewController {
    static let name = "Вигляд тексту"
    static var picture: UIImage? { UIImage(systemName: "textformat") }
    private static let height = 304.0

    private weak var paper: Paper?
    /// The keyboard was there before and comes back.
    private let wrote: Bool
    private var hands: [UIButton] = []
    private var inks: [UIButton] = []
    private let size = UISlider()
    private var reader: OpaquePointer? { paper?.reader }

    init(paper: Paper, from button: UIBarButtonItem?) {
        self.paper = paper
        wrote = paper.isFirstResponder
        super.init(nibName: nil, bundle: nil)
        if let button, paper.traitCollection.userInterfaceIdiom != .phone {
            modalPresentationStyle = .popover
            preferredContentSize = CGSize(width: 360, height: Look.height)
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
        let low = UISheetPresentationController.Detent.Identifier("low")
        sheet?.detents = [.custom(identifier: low) { min(Look.height, $0.maximumDetentValue * 0.7) }]
        sheet?.largestUndimmedDetentIdentifier = low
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
            button.heightAnchor.constraint(equalToConstant: 54).isActive = true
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
            rows.append(button)
        }
        rows.append(sizes())
        while let name = paper?.message(suviy_ink_name(UInt(inks.count))) {
            let ink = inks.count
            let button = button(name) { [weak self] in self?.change { suviy_set_ink($0, UInt(ink)) } }
            button.heightAnchor.constraint(equalToConstant: 44).isActive = true
            // The system would lay a plate under the chosen one.
            button.configurationUpdateHandler = { $0.configuration?.background.backgroundColor = .clear }
            inks.append(button)
        }
        let row = UIStackView(arrangedSubviews: inks)
        row.distribution = .fillEqually
        rows.append(row)
        let stack = UIStackView(arrangedSubviews: rows)
        stack.axis = .vertical
        stack.spacing = 4
        stack.setCustomSpacing(12, after: rows[rows.count - 3])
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
        for (ink, button) in inks.enumerated() {
            button.isSelected = suviy_ink(reader) == ink
            button.configuration?.image = Look.drop(UIColor(rgb: suviy_ink_colour(reader, UInt(ink))), button.isSelected)
        }
        if !size.isTracking { size.value = Float(suviy_zoom(reader)) }
        size.accessibilityValue = "\(suviy_zoom(reader)) %"
    }

    /// The chosen ink has a ring around it, so it is told apart without colour too.
    private static func drop(_ colour: UIColor, _ chosen: Bool) -> UIImage {
        UIGraphicsImageRenderer(size: CGSize(width: 36, height: 36)).image { _ in
            colour.set()
            UIBezierPath(ovalIn: CGRect(x: 6, y: 6, width: 24, height: 24)).fill()
            guard chosen else { return }
            let ring = UIBezierPath(ovalIn: CGRect(x: 1.5, y: 1.5, width: 33, height: 33))
            ring.lineWidth = 2
            ring.stroke()
        }.withRenderingMode(.alwaysOriginal)
    }

    /// The hand's name as it writes it.
    private static func sample(_ hand: Int) -> UIImage {
        let path = UIBezierPath()
        path.usesEvenOddFillRule = false
        suviy_sample(UInt(hand), 34, Unmanaged.passUnretained(path).toOpaque()) { context, points, count in
            guard let context, let points, count > 0 else { return }
            let path = Unmanaged<UIBezierPath>.fromOpaque(context).takeUnretainedValue()
            for i in 0..<Int(count) {
                let point = CGPoint(x: Double(points[2 * i]), y: Double(points[2 * i + 1]))
                if i == 0 { path.move(to: point) } else { path.addLine(to: point) }
            }
            path.close()
        }
        // Tails may leave the line.
        let box = path.isEmpty ? CGRect(x: 0, y: 0, width: 1, height: 1) : path.bounds.insetBy(dx: -1, dy: -1)
        let small = min(1, 46 / box.height, 270 / box.width)
        let size = CGSize(width: box.width * small, height: box.height * small)
        return UIGraphicsImageRenderer(size: size).image { context in
            context.cgContext.scaleBy(x: small, y: small)
            context.cgContext.translateBy(x: -box.minX, y: -box.minY)
            path.fill()
        }.withRenderingMode(.alwaysTemplate)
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
