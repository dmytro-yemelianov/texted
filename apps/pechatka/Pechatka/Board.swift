import SwiftUI

/// The drawing, the print or the rubber. In the drawing parts are chosen and dragged.
struct Board: View {
    let model: Model
    @State private var zoom = 1.0
    @GestureState private var pinch = 1.0
    /// The part that is being dragged and how it lay before.
    @State private var held: (part: Part, number: Int)?
    @State private var pressed = false
    @State private var drags = 0

    var body: some View {
        GeometryReader { room in
            ScrollView([.vertical, .horizontal]) {
                if let shown = model.shown {
                    let fit = min((room.size.width - 64) / shown.size.width, (room.size.height - 64) / shown.size.height)
                    let scale = max(1, fit) * zoom * pinch
                    picture(shown, scale)
                        .padding(32)
                        .frame(minWidth: room.size.width, minHeight: room.size.height)
                }
            }
        }
        .background(Color(nsColor: .underPageBackgroundColor))
        .gesture(MagnifyGesture()
            .updating($pinch) { value, pinch, _ in pinch = value.magnification }
            .onEnded { zoom = min(max(zoom * $0.magnification, 0.5), 10) })
        .overlay(alignment: .bottomTrailing) {
            HStack(spacing: 2) {
                Button("Дрібніше", systemImage: "minus.magnifyingglass") { zoom = max(zoom / 1.5, 0.5) }
                Button("Уписати", systemImage: "arrow.up.left.and.down.right.magnifyingglass") { zoom = 1 }
                Button("Ближче", systemImage: "plus.magnifyingglass") { zoom = min(zoom * 1.5, 10) }
            }
            .labelStyle(.iconOnly).buttonStyle(.borderless).padding(8)
            .background(.regularMaterial, in: .rect(cornerRadius: 8)).padding(12)
        }
    }
    private func picture(_ shown: Shown, _ scale: Double) -> some View {
        Image(decorative: shown.image, scale: 1)
            .resizable().interpolation(.high)
            .frame(width: shown.size.width * scale, height: shown.size.height * scale)
            .overlay { if shown.side == .design { frames(scale) } }
            .contentShape(.rect)
            .gesture(drag(shown, scale), isEnabled: shown.side == .design)
            .shadow(color: .black.opacity(0.28), radius: 10, y: 5)
            .accessibilityElement()
            .accessibilityLabel(shown.side.title)
    }
    private func frames(_ scale: Double) -> some View {
        let (places, chosen) = (model.places, model.chosen)
        return Canvas { context, room in
            context.translateBy(x: room.width / 2, y: room.height / 2)
            for id in chosen {
                guard let r = places[id] else { continue }
                let rect = CGRect(x: r.minX * scale, y: r.minY * scale, width: r.width * scale, height: r.height * scale)
                context.stroke(Path(roundedRect: rect.insetBy(dx: -4, dy: -4), cornerRadius: 4), with: .color(.accentColor), lineWidth: 1.5)
            }
        }
        .allowsHitTesting(false)
    }
    private func drag(_ shown: Shown, _ scale: Double) -> some Gesture {
        let place = { (at: CGPoint) in
            CGPoint(x: at.x / scale - shown.size.width / 2, y: at.y / scale - shown.size.height / 2)
        }
        return DragGesture(minimumDistance: 0)
            .onChanged { value in
                let from = place(value.startLocation), to = place(value.location)
                if !pressed {
                    pressed = true
                    drags += 1
                    let hit = model.at(from)
                    if NSEvent.modifierFlags.contains(.command) {
                        if let hit { model.chosen.formSymmetricDifference([hit]) }
                        return
                    }
                    model.chosen = hit.map { [$0] } ?? []
                    held = model.part.map { ($0, drags) }
                }
                // A click alone moves nothing.
                guard let held, hypot(value.translation.width, value.translation.height) > 3 else { return }
                model.drag(held.part, from: from, to: to, number: held.number)
            }
            .onEnded { _ in (held, pressed) = (nil, false) }
    }
}
