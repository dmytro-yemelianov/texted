import SwiftUI

/// All sheets, one under another.
struct Sheets: View {
    let model: Model
    @State private var zoom = 1.0
    @GestureState private var pinch = 1.0

    var body: some View {
        GeometryReader { room in
            ScrollViewReader { scroll in
                ScrollView([.vertical, .horizontal]) {
                    if let pages = model.pages {
                        let fit = (room.size.width - 64) / pages.size[0]
                        // Not so large that one line fills a wide window.
                        let scale = min(fit, 4.2) * zoom * pinch
                        LazyVStack(spacing: 28) {
                            ForEach(Array(pages.pages.enumerated()), id: \.offset) { at, page in
                                Sheet(model: model, pages: pages, number: at + 1, page: page, scale: scale)
                                    .id(at + 1)
                            }
                        }
                        .padding(32)
                        .frame(minWidth: room.size.width)
                    }
                }
                .onChange(of: model.playing?.page) { _, page in
                    if let page { withAnimation { scroll.scrollTo(page, anchor: .top) } }
                }
            }
        }
        .background(Color(nsColor: .underPageBackgroundColor))
        .gesture(MagnifyGesture()
            .updating($pinch) { value, pinch, _ in pinch = value.magnification }
            .onEnded { zoom = min(max(zoom * $0.magnification, 0.4), 6) })
    }
}

struct Sheet: View {
    let model: Model
    let pages: Pages
    let number: Int
    let page: Pages.Page
    let scale: Double
    @State private var ink = CGPath(rect: .zero, transform: nil)
    @State private var trace = CGPath(rect: .zero, transform: nil)
    @State private var picture: NSImage?

    private struct Drawn: Equatable {
        let key: String
        let real: Bool
    }
    private static func color(_ c: [Double]) -> Color { Color(red: c[0] / 255, green: c[1] / 255, blue: c[2] / 255) }

    var body: some View {
        let width = pages.size[0] * scale, height = pages.size[1] * scale
        Group {
            if let playing = model.playing {
                if playing.page == number {
                    TimelineView(.animation) { time in
                        let seconds = time.date.timeIntervalSince(playing.since) * model.pace
                        drawing(model.desk.ink(page: number, seconds: seconds), trace: nil)
                    }
                } else {
                    drawing(playing.page > number ? ink : nil, trace: nil)
                }
            } else if model.real, let picture {
                Image(nsImage: picture).resizable().interpolation(.high)
            } else {
                drawing(ink, trace: trace)
            }
        }
        .frame(width: width, height: height)
        .shadow(color: .black.opacity(0.28), radius: 10, y: 5)
        .accessibilityElement()
        .accessibilityLabel("Аркуш \(number)")
        .task(id: Drawn(key: page.key, real: model.real)) { await draw() }
    }
    private func drawing(_ ink: CGPath?, trace: CGPath?) -> some View {
        Canvas { context, size in
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(Self.color(pages.paper)))
            context.scaleBy(x: scale, y: scale)
            var lines = Path()
            for l in pages.ruling {
                lines.move(to: CGPoint(x: l[0], y: l[1]))
                lines.addLine(to: CGPoint(x: l[2], y: l[3]))
            }
            context.stroke(lines, with: .color(Self.color([169, 189, 221])), lineWidth: 0.15)
            let color = Self.color(pages.ink)
            if let trace { context.fill(Path(trace), with: .color(color.opacity(0.13))) }
            if let ink { context.fill(Path(ink), with: .color(color.opacity(pages.cover))) }
        }
    }
    private func draw() async {
        let (desk, number) = (model.desk!, number)
        // What is on the screen stays until the new one is done, so typing does not flicker.
        let lines = Task.detached { (desk.ink(page: number), desk.ink(page: number, trace: true)) }
        (ink, trace) = await lines.value
        guard model.real else {
            picture = nil
            return
        }
        try? await Task.sleep(for: .milliseconds(80))
        if Task.isCancelled { return }
        let answer = try? await desk.later("pages_look", ["page": number, "real": true, "dpi": 220])
        if let data = answer?.pictures.first, !Task.isCancelled { picture = NSImage(data: data) }
    }
}
