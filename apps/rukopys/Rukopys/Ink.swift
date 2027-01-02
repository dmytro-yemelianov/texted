import CoreGraphics

extension Desk {
    /// The ink of a sheet in millimetres, as far as the pen comes in `seconds`.
    func ink(page: Int, seconds: Double = .infinity, trace: Bool = false) -> CGPath {
        let path = CGMutablePath()
        var length = 0
        guard let ink = rukopys_ink(host, page, seconds, trace, &length) else { return path }
        defer { rukopys_drop_ink(ink, length) }
        var at = 0
        while at < length {
            let count = Int(ink[at])
            let x = CGFloat(ink[at + 1]), y = CGFloat(ink[at + 2])
            if count == 1 {
                let r = CGFloat(ink[at + 3])
                // The same way round as the ribbons, or they would cut holes in each other.
                path.move(to: CGPoint(x: x + r, y: y))
                path.addArc(center: CGPoint(x: x, y: y), radius: r, startAngle: 0, endAngle: -2 * .pi, clockwise: true)
                path.closeSubpath()
                at += 4
                continue
            }
            path.move(to: CGPoint(x: x, y: y))
            for i in 1..<max(count, 1) {
                path.addLine(to: CGPoint(x: CGFloat(ink[at + 1 + 2 * i]), y: CGFloat(ink[at + 2 + 2 * i])))
            }
            path.closeSubpath()
            at += 1 + 2 * count
        }
        return path
    }
}
