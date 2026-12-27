import UIKit

/// A row of keys above the system's keyboard on iPhone: the look, the lines drawn by hand, undo and redo.
/// iPad has such a row of its own, so there the keys go into it.
final class Bar: UIInputView {
    private weak var paper: Paper?
    private let undo = UIButton(type: .system)
    private let redo = UIButton(type: .system)
    private let clear = UIButton(type: .system)
    private var styles: [UIButton] = []
    private let row = UIScrollView()
    static let clearName = "Очистити форматування"
    static var clearPicture: UIImage? { UIImage(systemName: "clear") }

    init(paper: Paper) {
        self.paper = paper
        super.init(frame: CGRect(x: 0, y: 0, width: 320, height: 56), inputViewStyle: .default)
        backgroundColor = .clear
        autoresizingMask = .flexibleWidth
        let keys = UIStackView(arrangedSubviews: paper.styleNames().enumerated().map { style, name -> UIView in
            let button = UIButton(type: .custom)
            styles.append(button)
            return key(button, Bar.picture(style), name) { [weak paper] in paper?.style(style) }
        })
        for button in styles {
            // On: a dark plate with a light picture, so it is told apart without colour too.
            button.configurationUpdateHandler = { button in
                var look = UIButton.Configuration.plain()
                look.image = button.configuration?.image
                look.contentInsets = .zero
                look.baseForegroundColor = button.isSelected ? .systemBackground : .label
                look.background.backgroundColor = button.isSelected ? .label : .clear
                look.background.cornerRadius = 10
                look.background.backgroundInsets = NSDirectionalEdgeInsets(top: 5, leading: 3, bottom: 5, trailing: 3)
                button.configuration = look
            }
        }
        let look = UIButton(type: .system)
        keys.insertArrangedSubview(key(look, Look.picture, Look.name) { [weak paper] in paper?.asksForLook() }, at: 0)
        row.showsHorizontalScrollIndicator = false
        row.addSubview(keys)
        let history = UIStackView(arrangedSubviews: [
            key(clear, Bar.clearPicture, Bar.clearName) { [weak paper] in paper?.clearStyles() },
            key(undo, UIImage(systemName: "arrow.uturn.backward"), "Скасувати") { [weak paper] in paper?.history.undo() },
            key(redo, UIImage(systemName: "arrow.uturn.forward"), "Повторити") { [weak paper] in paper?.history.redo() },
        ])
        // The text goes on behind the row.
        let ground = UIVisualEffectView(effect: UIBlurEffect(style: .systemThickMaterial))
        ground.layer.cornerRadius = 24
        ground.clipsToBounds = true
        for view in [ground, row, keys, history] { view.translatesAutoresizingMaskIntoConstraints = false }
        addSubview(ground)
        ground.contentView.addSubview(row)
        ground.contentView.addSubview(history)
        let safe = safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            ground.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 8),
            ground.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -8),
            ground.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            ground.heightAnchor.constraint(equalToConstant: 48),
            row.leadingAnchor.constraint(equalTo: ground.leadingAnchor, constant: 4),
            row.trailingAnchor.constraint(equalTo: history.leadingAnchor),
            row.topAnchor.constraint(equalTo: ground.topAnchor),
            row.heightAnchor.constraint(equalToConstant: 48),
            history.trailingAnchor.constraint(equalTo: ground.trailingAnchor, constant: -4),
            history.centerYAnchor.constraint(equalTo: row.centerYAnchor),
            keys.leadingAnchor.constraint(equalTo: row.contentLayoutGuide.leadingAnchor),
            keys.trailingAnchor.constraint(equalTo: row.contentLayoutGuide.trailingAnchor),
            keys.topAnchor.constraint(equalTo: row.contentLayoutGuide.topAnchor),
            keys.bottomAnchor.constraint(equalTo: row.contentLayoutGuide.bottomAnchor),
            keys.centerYAnchor.constraint(equalTo: row.frameLayoutGuide.centerYAnchor),
        ])
        follow()
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    private func key(_ button: UIButton, _ image: UIImage?, _ name: String, _ act: @escaping () -> Void) -> UIView {
        if button.buttonType == .custom {
            var look = UIButton.Configuration.plain()
            look.image = image
            button.configuration = look
        } else {
            button.setImage(image, for: .normal)
            button.tintColor = .label
        }
        button.accessibilityLabel = name
        button.showsLargeContentViewer = true
        button.largeContentTitle = name
        button.addInteraction(UILargeContentViewerInteraction())
        button.addAction(UIAction { _ in act() }, for: .primaryActionTriggered)
        button.widthAnchor.constraint(equalToConstant: 44).isActive = true
        button.heightAnchor.constraint(equalToConstant: 48).isActive = true
        return button
    }

    /// The text changed or the caret moved.
    func follow() {
        undo.isEnabled = paper?.history.canUndo ?? false
        redo.isEnabled = paper?.history.canRedo ?? false
        clear.isEnabled = paper?.styled ?? false
        let before = styles.filter(\.isSelected)
        for (style, button) in styles.enumerated() { button.isSelected = paper?.has(style) ?? false }
        let on = styles.filter(\.isSelected)
        if on != before { showWhatIsOn() }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        showWhatIsOn()
    }

    /// A key that is on past the edge of the row would tell nothing, so the row goes to it, once
    /// it is on the screen and has its width.
    private func showWhatIsOn() {
        DispatchQueue.main.async { [weak self] in
            guard let self, window != nil else { return }
            layoutIfNeeded()
            let places = styles.filter(\.isSelected).map { $0.convert($0.bounds, to: self.row) }
            guard let first = places.first, row.bounds.width > 0, !places.contains(where: row.bounds.contains) else { return }
            row.scrollRectToVisible(first, animated: true)
        }
    }

    /// A letter with the line of a style, in the order the editor keeps them.
    static func picture(_ style: Int) -> UIImage {
        let size = CGSize(width: 30, height: 30)
        let picture = UIGraphicsImageRenderer(size: size).image { _ in
            let heavy = style == 8
            let letter = NSAttributedString(string: "а", attributes: [
                .font: UIFont.systemFont(ofSize: 21, weight: heavy ? .heavy : .regular),
                .foregroundColor: UIColor.black.withAlphaComponent(style == 10 ? 0.35 : 1),
            ])
            let box = letter.size()
            letter.draw(at: CGPoint(x: (size.width - box.width) / 2, y: style == 9 ? -5 : 1))
            let line = UIBezierPath()
            func stroke(_ points: [(Double, Double)]) {
                line.move(to: CGPoint(x: points[0].0, y: points[0].1))
                for p in points.dropFirst() { line.addLine(to: CGPoint(x: p.0, y: p.1)) }
            }
            switch style {
            case 0: stroke([(6, 25), (24, 24.5)])
            case 1:
                stroke([(6, 24), (24, 23.5)])
                stroke([(7, 27.5), (24, 27)])
            case 2:
                stroke((0...36).map { step -> (Double, Double) in
                    let x = Double(step) / 2
                    return (6 + x, 25.5 + 1.6 * sin(x * .pi / 3))
                })
            case 3: stroke([(5, 16.5), (25, 15.5)])
            case 4:
                stroke((0...10).map { step -> (Double, Double) in (6 + Double(step) * 1.8, step % 2 == 0 ? 22 : 9) })
            case 5:
                for x in [6.0, 15] {
                    stroke([(x, 10), (x + 9, 22)])
                    stroke([(x + 9, 10), (x, 22)])
                }
            case 6: line.append(UIBezierPath(ovalIn: CGRect(x: 4, y: 5, width: 22, height: 21)))
            case 7: stroke([(5, 6), (25, 5.5), (25, 25), (5.5, 25.5), (5, 6)])
            case 9: stroke([(9.5, 29), (15, 21), (20.5, 29)])
            case 10:
                // A rubber on its way over the letter.
                stroke([(13, 21), (21, 8), (28.5, 12.5), (20.5, 25.5), (13, 21)])
                stroke([(16, 16), (23.5, 20.5)])
            default: break
            }
            // The letter may have left its own pale colour.
            UIColor.black.setStroke()
            line.lineWidth = 1.6
            line.lineCapStyle = .round
            line.lineJoinStyle = .round
            line.stroke()
        }
        return picture.withRenderingMode(.alwaysTemplate)
    }
}
