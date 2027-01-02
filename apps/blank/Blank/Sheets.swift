import SwiftUI

/// All sheets, one under another. A click on a block chooses it.
struct Sheets: View {
    let model: Model
    @State private var zoom = 1.0
    @GestureState private var pinch = 1.0

    var body: some View {
        GeometryReader { room in
            ScrollView([.vertical, .horizontal]) {
                if let pages = model.pages {
                    let scale = min((room.size.width - 64) / pages.size[0], 4.2) * zoom * pinch
                    LazyVStack(spacing: 28) {
                        ForEach(pages.pages.indices, id: \.self) { at in
                            Sheet(model: model, page: pages.pages[at], drawn: model.drawn?.page(at: at + 1), number: at + 1, size: pages.size, scale: scale)
                        }
                    }
                    .padding(32)
                    .frame(minWidth: room.size.width)
                }
            }
        }
        .background(Color(nsColor: .underPageBackgroundColor))
        .gesture(MagnifyGesture()
            .updating($pinch) { value, pinch, _ in pinch = value.magnification }
            .onEnded { zoom = min(max(zoom * $0.magnification, 0.4), 6) })
    }
}
private struct Sheet: View {
    let model: Model
    let page: Pages.Page
    let drawn: CGPDFPage?
    let number: Int
    let size: [Double]
    let scale: Double

    private func rect(_ r: [Double]) -> CGRect {
        CGRect(x: r[0] * scale, y: r[1] * scale, width: r[2] * scale, height: r[3] * scale)
    }
    var body: some View {
        let chosen = model.chosen, zones = model.zones
        Canvas { context, room in
            context.fill(Path(CGRect(origin: .zero, size: room)), with: .color(.white))
            if zones {
                for zone in page.zones {
                    let tint: Color = switch zone.way {
                    case "sign": .yellow
                    case "stamp": .gray
                    default: .blue
                    }
                    context.fill(Path(rect(zone.rect)), with: .color(tint.opacity(0.14)))
                }
            }
            if let drawn {
                context.withCGContext { cg in
                    let box = drawn.getBoxRect(.mediaBox)
                    cg.translateBy(x: 0, y: room.height)
                    cg.scaleBy(x: room.width / box.width, y: -room.height / box.height)
                    cg.drawPDFPage(drawn)
                }
            }
            for block in page.blocks where chosen.contains(block.id) {
                let frame = Path(roundedRect: rect(block.rect).insetBy(dx: -4, dy: -3), cornerRadius: 4)
                context.stroke(frame, with: .color(.accentColor), lineWidth: 1.5)
            }
        }
        .frame(width: size[0] * scale, height: size[1] * scale)
        .contentShape(.rect)
        .onTapGesture { at in
            let hit = page.blocks.first { rect($0.rect).insetBy(dx: -2, dy: -3).contains(at) }
            guard let id = hit?.id else {
                model.chosen = []
                return
            }
            if NSEvent.modifierFlags.contains(.command) {
                model.chosen.formSymmetricDifference([id])
            } else {
                model.chosen = [id]
            }
        }
        .shadow(color: .black.opacity(0.28), radius: 10, y: 5)
        .accessibilityElement()
        .accessibilityLabel("Аркуш \(number)")
    }
}
