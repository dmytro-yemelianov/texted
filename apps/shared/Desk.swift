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

    /// Where the app keeps its draft and lets agents in.
    private let folder: URL
    let host: OpaquePointer
    /// Called after each change, on any thread.
    private let changed: () -> Void

    /// `name` is that of the folder for the app, unless the variable `other` names another one.
    init(_ host: OpaquePointer?, name: String, other: String, changed: @escaping () -> Void) {
        guard let host else { fatalError("the modules are at odds") }
        folder = ProcessInfo.processInfo.environment[other].map { URL(fileURLWithPath: $0) }
            ?? URL.applicationSupportDirectory.appending(path: name)
        self.host = host
        self.changed = changed
        desk_watch(host, { with, _ in
            Unmanaged<Desk>.fromOpaque(with!).takeUnretainedValue().changed()
        }, Unmanaged.passUnretained(self).toOpaque())
    }

    @discardableResult
    func call(_ command: String, _ args: [String: Any] = [:], group: String? = nil, seen: UInt64? = nil) throws -> Answer {
        var call: [String: Any] = ["command": command, "args": args, "by": "person"]
        call["group"] = group
        call["if_revision"] = seen
        let json = String(decoding: try JSONSerialization.data(withJSONObject: call), as: UTF8.self)
        guard let text = desk_call(host, json) else { throw Failure(errorDescription: command) }
        defer { desk_drop(text) }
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
    private func check(_ wrong: UnsafeMutablePointer<CChar>?) throws {
        guard let wrong else { return }
        defer { desk_drop(wrong) }
        throw Failure(errorDescription: String(cString: wrong))
    }
    private var draft: String { folder.appending(path: "draft.json").path }
    /// Keeps the document for the next start, saved or not.
    func keep() throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try check(desk_keep(host, draft))
    }
    func recall() throws {
        guard FileManager.default.fileExists(atPath: draft) else { return }
        do {
            try check(desk_recall(host, draft))
        } catch {
            // The next draft must not take the place of one that could not be read.
            try? FileManager.default.moveItem(atPath: draft, toPath: draft + ".\(Int(Date.now.timeIntervalSince1970))")
            throw error
        }
    }
    /// Lets agents in.
    func serve() throws {
        try check(desk_serve(host, folder.appending(path: "desk.sock").path))
    }
}
