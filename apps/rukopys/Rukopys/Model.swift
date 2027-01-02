import AppKit
import PDFKit
import SwiftUI
import UniformTypeIdentifiers

/// A setting as its module describes it. The window adds nothing of its own.
struct Field: Decodable, Identifiable {
    struct Choice: Decodable, Identifiable {
        let id, title: String
    }
    struct Only: Decodable {
        let field: String
        let values: [String]
        init(from decoder: Decoder) throws {
            var list = try decoder.unkeyedContainer()
            field = try list.decode(String.self)
            values = try list.decode([String].self)
        }
    }
    let id, icon, group, title, kind: String
    let choices: [Choice]?
    let min, max, step: Double?
    let unit: String?
    let only: Only?
    let real: Bool
}
struct Panels: Decodable {
    struct Look: Decodable {
        struct Group: Decodable {
            let title, icon: String
        }
        let groups: [Group]
        let fields: [Field]
        let presets: [Field.Choice]
    }
    struct Text: Decodable {
        struct Style: Decodable, Identifiable {
            let id, title, open, close: String
        }
        let styles: [Style]
    }
    let look: Look
    let text: Text
}
struct Pages: Decodable, Equatable {
    struct Page: Decodable, Equatable {
        let key: String
        let seconds: Double
    }
    let size: [Double]
    let ruling: [[Double]]
    let ink, paper: [Double]
    let cover: Double
    let missing: String
    let pages: [Page]
}
/// Something that happened, said at the foot of the window.
struct News: Equatable {
    let text: String
    var agent = false
    var wrong = false
}

@MainActor @Observable
final class Model {
    private(set) var panels: Panels
    private(set) var text = ""
    private(set) var look: [String: Any] = [:]
    private(set) var pages: Pages?
    private(set) var file: URL?
    private(set) var saved = true
    private(set) var news: News?
    /// The sheet being written before one's eyes, and since when.
    private(set) var playing: (page: Int, since: Date)?
    var selection: TextSelection?
    /// Ink and paper as they really are, or only the lines.
    var real = true
    var pace = 5.0

    @ObservationIgnored private(set) var desk: Desk!
    @ObservationIgnored private var seen: UInt64 = 0
    @ObservationIgnored private var stretch = 0
    @ObservationIgnored private var pause: Task<Void, Never>?
    @ObservationIgnored private var laying: Task<Void, Never>?
    @ObservationIgnored private var keeping: Task<Void, Never>?
    @ObservationIgnored private var hush: Task<Void, Never>?
    @ObservationIgnored private var player: Task<Void, Never>?

    init() {
        panels = Panels(look: .init(groups: [], fields: [], presets: []), text: .init(styles: []))
        desk = Desk { [weak self] in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.refresh() } }
        }
        do {
            let about = try desk.call("about").value as? [String: Any] ?? [:]
            let data = try JSONSerialization.data(withJSONObject: about["panels"] ?? [:])
            panels = try JSONDecoder().decode(Panels.self, from: data)
            if let fault = (about["faults"] as? [String])?.first { say(News(text: "Почерк не прочитано: \(fault)", wrong: true)) }
        } catch { fail(error) }
        do { try desk.recall() } catch { fail(error) }
        do { try desk.serve() } catch { fail(error) }
        refresh()
    }

    // MARK: What the desk says

    private func refresh() {
        do {
            let journal = try desk.call("desk_journal", ["since": seen]).value as? [String: Any]
            let new = (journal?["changes"] as? [[String: Any]] ?? []).filter { $0["by"] as? String == "agent" }
            let text = try desk.call("text_get")
            seen = text.revision
            if let now = (text.value as? [String: Any])?["text"] as? String, now != self.text {
                self.text = now
                selection = nil
            }
            look = try desk.call("look_get").value as? [String: Any] ?? [:]
            let file = try desk.call("file_info").value as? [String: Any]
            self.file = (file?["path"] as? String).map { URL(fileURLWithPath: $0) }
            saved = file?["saved"] as? Bool ?? true
            if let last = new.last?["command"] as? String { say(News(text: Self.done(last), agent: true)) }
        } catch { fail(error) }
        lay()
        keeping?.cancel()
        keeping = Task {
            try? await Task.sleep(for: .seconds(1))
            if !Task.isCancelled { keep() }
        }
    }
    private static func done(_ command: String) -> String {
        switch command {
        case "desk_undo", "desk_redo": "Агент повернув зміну"
        case "file_open", "file_new": "Агент відкрив інший документ"
        case "file_save": "Агент зберіг документ"
        case let c where c.hasPrefix("text_"): "Агент змінив текст"
        case let c where c.hasPrefix("look_"): "Агент змінив вигляд"
        default: "Агент змінив документ"
        }
    }
    private func lay() {
        laying?.cancel()
        laying = Task {
            do {
                let value = try await desk.later("pages_info").value
                let pages = try JSONDecoder().decode(Pages.self, from: JSONSerialization.data(withJSONObject: value))
                if Task.isCancelled { return }
                if let playing, playing.page > pages.pages.count { stop() }
                self.pages = pages
                if !pages.missing.isEmpty { say(News(text: "Цих знаків почерк не має: \(pages.missing)", wrong: true)) }
            } catch {
                if !Task.isCancelled { fail(error) }
            }
        }
    }
    func keep() {
        do { try desk.keep() } catch { fail(error) }
    }
    func say(_ news: News) {
        self.news = news
        hush?.cancel()
        hush = Task {
            try? await Task.sleep(for: .seconds(news.wrong ? 10 : 6))
            if !Task.isCancelled { self.news = nil }
        }
    }
    func fail(_ error: Error) { say(News(text: Self.explained(error.localizedDescription), wrong: true)) }
    /// The desk speaks to agents, in English; here is what a person is likely to meet.
    private static func explained(_ error: String) -> String {
        let known = [
            "too large for this sheet": "Літери завеликі для цього аркуша й полів",
            "does not fit on its sheets": "Текст не вміщається на аркуші",
            "is the most": "Текст задовгий: можна до 100 000 знаків",
            "is there already": "Файл із такою назвою вже є",
            "another Rukopys is open": "Інше вікно Рукопису вже відкрите. Агенти працюють із ним, а не з цим",
            "from a newer Rukopys": "Файл створено в новішій версії Рукопису",
            "not a sheet": "Це не файл Рукопису або він пошкоджений",
            "not a file of Rukopys": "Це не файл Рукопису",
            "No such file": "Файлу немає на місці",
            "Permission denied": "Немає дозволу на цю теку чи файл",
            "No space left": "На диску немає місця",
        ]
        return known.first { error.contains($0.key) }?.value ?? "Не вийшло: \(error)"
    }

    // MARK: What the person does

    @discardableResult
    private func make(_ command: String, _ args: [String: Any] = [:], group: String? = nil) -> Bool {
        do {
            try desk.call(command, args, group: group)
            return true
        } catch {
            fail(error)
            return false
        }
    }
    /// Takes the text from the editor. Typing without a pause is undone at once.
    func type(_ new: String) {
        guard new != text else { return }
        do {
            let answer = try desk.call("text_set", ["text": new], group: "typing-\(stretch)", seen: seen)
            text = new
            seen = answer.revision
        } catch {
            // An agent was faster: show its text instead of writing over it.
            refresh()
        }
        pause?.cancel()
        pause = Task {
            try? await Task.sleep(for: .seconds(1.2))
            if !Task.isCancelled { stretch += 1 }
        }
    }
    /// Puts signs around the chosen words, or takes them away.
    func mark(_ style: Panels.Text.Style) {
        guard case .selection(let range)? = selection?.indices, !range.isEmpty else {
            say(News(text: "Спершу виділи слова в тексті"))
            return
        }
        var words = range
        while words.lowerBound < words.upperBound, text[words.lowerBound].isWhitespace {
            words = text.index(after: words.lowerBound)..<words.upperBound
        }
        while words.lowerBound < words.upperBound, text[text.index(before: words.upperBound)].isWhitespace {
            words = words.lowerBound..<text.index(before: words.upperBound)
        }
        let chosen = text[words]
        if chosen.isEmpty { return }
        // Signs hold within a paragraph, so each gets its own.
        let marked = chosen.split(separator: "\n", omittingEmptySubsequences: false).map { part in
            part.allSatisfy(\.isWhitespace) ? String(part) : style.open + part + style.close
        }
        stretch += 1
        type(text.replacingCharacters(in: words, with: marked.joined(separator: "\n")))
        stretch += 1
    }
    func set(_ field: String, _ value: Any, group: String? = nil) { make("look_set", [field: value], group: group) }
    func preset(_ id: String) { make("look_preset", ["preset": id]) }
    func undo() { turn("desk_undo") }
    func redo() { turn("desk_redo") }
    /// It is always there in the menu: one that is dimmed late would swallow a quick key.
    private func turn(_ command: String) {
        stretch += 1
        if (try? desk.call(command)) == nil { NSSound.beep() }
    }

    // MARK: Writing before one's eyes

    func play() {
        guard let pages, !text.isEmpty else { return }
        player?.cancel()
        player = Task {
            for page in 1...pages.pages.count {
                playing = (page, .now)
                let seconds = self.pages?.pages[safe: page - 1]?.seconds ?? 0
                try? await Task.sleep(for: .seconds(seconds / pace + 0.3))
                if Task.isCancelled { return }
            }
            playing = nil
        }
    }
    func stop() {
        player?.cancel()
        playing = nil
    }

    // MARK: Files

    static let sheet = UTType("dev.texted.rukopys.sheet") ?? .json
    var name: String { file?.deletingPathExtension().lastPathComponent ?? "Без назви" }

    /// Asks where to, unless the document has a place. False if the person changed their mind.
    @discardableResult
    func save(elsewhere: Bool = false) -> Bool {
        if file != nil, !elsewhere { return make("file_save") }
        guard let url = ask(for: Self.sheet, name: name) else { return false }
        return make("file_save", ["path": url.path, "replace": true])
    }
    /// What is not saved comes back with Undo, but nobody has to know that.
    private func mayLeave() -> Bool {
        if saved || (file == nil && text.isEmpty) { return true }
        let alert = NSAlert()
        alert.messageText = "Зберегти зміни в «\(name)»?"
        alert.addButton(withTitle: "Зберегти")
        alert.addButton(withTitle: "Скасувати")
        alert.addButton(withTitle: "Не зберігати")
        switch alert.runModal() {
        case .alertFirstButtonReturn: return save()
        case .alertThirdButtonReturn: return true
        default: return false
        }
    }
    func begin() { if mayLeave() { make("file_new") } }
    func open() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [Self.sheet, .plainText]
        if panel.runModal() == .OK, let url = panel.url { open(url) }
    }
    func open(_ url: URL) {
        guard mayLeave() else { return }
        if url.pathExtension == "rukopys" {
            make("file_open", ["path": url.path])
            return
        }
        do {
            let text = try String(contentsOf: url, encoding: .utf8)
            if make("file_new") { make("text_set", ["text": text]) }
        } catch { fail(error) }
    }
    private func ask(for type: UTType, name: String) -> URL? {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [type]
        panel.nameFieldStringValue = name
        return panel.runModal() == .OK ? panel.url : nil
    }
    enum Export { case pdf, realPDF, svg, picture }
    func export(_ kind: Export) {
        let (command, type): (String, UTType) = switch kind {
        case .pdf, .realPDF: ("export_pdf", .pdf)
        case .svg: ("export_svg", .svg)
        case .picture: ("export_picture", .jpeg)
        }
        guard let url = ask(for: type, name: name) else { return }
        var args: [String: Any] = ["path": url.path, "replace": true]
        if kind == .realPDF { args["real"] = true }
        let count = pages?.pages.count ?? 1
        Task {
            do {
                // These hold one sheet each, so more sheets make more files.
                if count > 1, kind == .svg || kind == .picture {
                    let base = url.deletingPathExtension()
                    for page in 1...count {
                        let part = base.deletingLastPathComponent()
                            .appending(path: "\(base.lastPathComponent)-\(page).\(url.pathExtension)")
                        // The person agreed to replace only the name they saw.
                        _ = try await desk.later(command, ["path": part.path, "page": page])
                    }
                } else {
                    _ = try await desk.later(command, args)
                }
                say(News(text: "Готово: \(url.lastPathComponent)"))
            } catch { fail(error) }
        }
    }
    func print() {
        let url = FileManager.default.temporaryDirectory.appending(path: "rukopys-\(UUID().uuidString).pdf")
        Task {
            defer { try? FileManager.default.removeItem(at: url) }
            do {
                _ = try await desk.later("export_pdf", ["path": url.path])
                guard let data = try? Data(contentsOf: url), let pdf = PDFDocument(data: data) else { return }
                let info = NSPrintInfo()
                if let size = pages?.size, size[0] > size[1] { info.orientation = .landscape }
                pdf.printOperation(for: info, scalingMode: .pageScaleNone, autoRotate: true)?.run()
            } catch { fail(error) }
        }
    }
    /// What to give an agent so that it finds this window.
    func copyDoor() {
        let door = Bundle.main.bundleURL.appending(path: "Contents/MacOS/rukopys-mcp").path
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString("claude mcp add rukopys -- '\(door)'", forType: .string)
        say(News(text: "Команду скопійовано: встав її в термінал"))
    }
}
extension Array {
    subscript(safe at: Int) -> Element? { indices.contains(at) ? self[at] : nil }
}
