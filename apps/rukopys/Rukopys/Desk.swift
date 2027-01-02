import AppKit

/// The desk in Rust. The window knows it only by its commands, as agents do.
final class Desk: @unchecked Sendable {
    struct Failure: LocalizedError {
        let errorDescription: String?
    }
    struct Answer {
        let value: Any
        let pictures: [Data]
        let revision: UInt64
    }

    static let folder: URL = {
        if let own = ProcessInfo.processInfo.environment["RUKOPYS_FOLDER"] {
            return URL(fileURLWithPath: own)
        }
        return URL.applicationSupportDirectory.appending(path: "Rukopys")
    }()
    private let host: OpaquePointer
    /// Called after each change, on any thread.
    private let changed: () -> Void

    init(changed: @escaping () -> Void) {
        // Hands are shared with Suviy.
        let hands = URL.applicationSupportDirectory.appending(path: "Texted/hands")
        guard let host = rukopys_new(hands.path) else { fatalError("the modules are at odds") }
        self.host = host
        self.changed = changed
        rukopys_watch(host, { with, _ in
            Unmanaged<Desk>.fromOpaque(with!).takeUnretainedValue().changed()
        }, Unmanaged.passUnretained(self).toOpaque())
    }

    @discardableResult
    func call(_ command: String, _ args: [String: Any] = [:], group: String? = nil, seen: UInt64? = nil) throws -> Answer {
        var call: [String: Any] = ["command": command, "args": args, "by": "person"]
        call["group"] = group
        call["if_revision"] = seen
        let json = String(decoding: try JSONSerialization.data(withJSONObject: call), as: UTF8.self)
        guard let text = rukopys_call(host, json) else { throw Failure(errorDescription: command) }
        defer { rukopys_drop(text) }
        let data = Data(bytesNoCopy: text, count: strlen(text), deallocator: .none)
        let answer = try JSONSerialization.jsonObject(with: data) as? [String: Any] ?? [:]
        if let error = answer["error"] as? String { throw Failure(errorDescription: error) }
        let pictures = (answer["pictures"] as? [[String: String]] ?? [])
            .compactMap { $0["data"].flatMap { Data(base64Encoded: $0) } }
        let revision = (answer["revision"] as? NSNumber)?.uint64Value ?? 0
        return Answer(value: answer["ok"] ?? NSNull(), pictures: pictures, revision: revision)
    }
    /// The same for slow work, off the main thread.
    func later(_ command: String, _ args: [String: Any] = [:]) async throws -> Answer {
        nonisolated(unsafe) let args = args
        return try await Task.detached(priority: .userInitiated) { try self.call(command, args) }.value
    }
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
    private func check(_ wrong: UnsafeMutablePointer<CChar>?) throws {
        guard let wrong else { return }
        defer { rukopys_drop(wrong) }
        throw Failure(errorDescription: String(cString: wrong))
    }
    private var draft: String { Self.folder.appending(path: "draft.json").path }
    /// Keeps the document for the next start, saved or not.
    func keep() throws {
        try FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true)
        try check(rukopys_keep(host, draft))
    }
    func recall() throws {
        guard FileManager.default.fileExists(atPath: draft) else { return }
        do {
            try check(rukopys_recall(host, draft))
        } catch {
            // The next draft must not take the place of one that could not be read.
            try? FileManager.default.moveItem(atPath: draft, toPath: draft + ".\(Int(Date.now.timeIntervalSince1970))")
            throw error
        }
    }
    /// Lets agents in.
    func serve() throws {
        try check(rukopys_serve(host, Self.folder.appending(path: "desk.sock").path))
    }
}
