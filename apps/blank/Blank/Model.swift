import AppKit
import PDFKit
import SwiftUI
import UniformTypeIdentifiers

struct Panels: Decodable {
    struct Kind: Decodable, Identifiable {
        let id, title, icon: String
    }
    let form, block: [Field]
    let kinds: [Kind]
    let templates: [Field.Choice]
}
/// Where everything is, in millimetres from the left top corner of a sheet.
struct Pages: Decodable {
    struct Block: Decodable {
        let id: String
        let rect: [Double]
    }
    struct Zone: Decodable {
        let block, way: String
        let rect: [Double]
    }
    struct Page: Decodable {
        let blocks: [Block]
        let zones: [Zone]
    }
    let size: [Double]
    let pages: [Page]
}
/// A block as the desk gives it.
struct Block: Identifiable {
    let all: [String: Any]
    var id: String { all["id"] as? String ?? "" }
    var kind: String { all["kind"] as? String ?? "" }
    var label: String { (all["label"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines) }
}

@MainActor @Observable
final class Model {
    private(set) var panels = Panels(form: [], block: [], kinds: [], templates: [])
    private(set) var form: [String: Any] = [:]
    private(set) var blocks: [Block] = []
    private(set) var pages: Pages?
    private(set) var drawn: CGPDFDocument?
    private(set) var file: URL?
    private(set) var saved = true
    private(set) var news: News?
    var chosen: Set<String> = []
    /// Whether zones are tinted on the screen.
    var zones = true
    /// Whether a PDF form is being filled in.
    var filling = false

    @ObservationIgnored private(set) var desk: Desk!
    @ObservationIgnored private var seen: UInt64 = 0
    @ObservationIgnored private var laying: Task<Void, Never>?
    @ObservationIgnored private var keeping: Task<Void, Never>?
    @ObservationIgnored private var hush: Task<Void, Never>?

    init() {
        // Hands are shared with Suviy.
        let hands = URL.applicationSupportDirectory.appending(path: "Texted/hands")
        desk = Desk(blank_new(hands.path), name: "Blank", other: "BLANK_FOLDER") { [weak self] in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.refresh() } }
        }
        do {
            let about = try desk.call("about").value as? [String: Any] ?? [:]
            let form = (about["panels"] as? [String: Any])?["form"] ?? [:]
            panels = try JSONDecoder().decode(Panels.self, from: JSONSerialization.data(withJSONObject: form))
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
            let answer = try desk.call("form_get")
            seen = answer.revision
            form = answer.value as? [String: Any] ?? [:]
            blocks = (form["blocks"] as? [[String: Any]] ?? []).map(Block.init)
            let left = chosen.intersection(blocks.map(\.id))
            if left != chosen { chosen = left }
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
        case "file_open", "file_new", "form_template": "Агент відкрив інший бланк"
        case "file_save": "Агент зберіг бланк"
        case "form_add": "Агент додав блоки"
        case "form_remove": "Агент прибрав блоки"
        case "form_set": "Агент змінив налаштування бланка"
        default: "Агент змінив бланк"
        }
    }
    private func lay() {
        laying?.cancel()
        laying = Task {
            do {
                let value = try await desk.later("pages_info").value
                let pages = try JSONDecoder().decode(Pages.self, from: JSONSerialization.data(withJSONObject: value))
                let desk = desk!
                let data = await Task.detached { desk.sheets() }.value
                if Task.isCancelled { return }
                self.pages = pages
                drawn = data.flatMap { CGDataProvider(data: $0 as CFData) }.flatMap { CGPDFDocument($0) }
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
    func fail(_ error: Error) {
        say(News(text: explained(error, [
            "is higher than a sheet": "Блок вищий за аркуш",
            "leave no room": "Поля не лишають місця на аркуші",
            "sheets are the most": "Забагато аркушів",
            "sheets go from": "Аркушів може бути від 1 до 500",
            "number ends in": "Номер має закінчуватися цифрами, наприклад 000001",
            "does not fit in its zone": "Номер не вміщається у своє місце",
            "options to underline": "Варіанти для підкреслення мають бути словами напису, у тому самому порядку",
            "is named as an id": "Назва: латинські літери, цифри, _ і -",
            "are of one kind": "Спільне поле можуть мати лише однакові блоки",
            "is the id of another": "Так уже називається інший блок",
        ]), wrong: true))
    }

    // MARK: What the person does

    @discardableResult
    private func make(_ command: String, _ args: [String: Any] = [:], group: String? = nil) -> Any? {
        do { return try desk.call(command, args, group: group).value } catch {
            fail(error)
            return nil
        }
    }
    func kind(_ id: String) -> Panels.Kind? { panels.kinds.first { $0.id == id } }
    /// The block whose settings are shown.
    var block: Block? { chosen.count == 1 ? blocks.first { $0.id == chosen.first } : nil }

    /// Puts a new block after the chosen one, or at the end.
    func add(_ kind: Panels.Kind) {
        var new: [String: Any] = ["kind": kind.id]
        switch kind.id {
        case "rule", "space", "page": new["height"] = 8
        case "stamp": new["label"] = "М.П."
        case "sign": (new["label"], new["place"]) = ("підпис", "below")
        case "choice": (new["label"], new["options"]) = ("Вибір", ["так", "ні"])
        default: new["label"] = kind.title
        }
        put([new])
    }
    func double() {
        put(blocks.filter { chosen.contains($0.id) }.map { block in block.all.filter { $0.key != "id" } })
    }
    private func put(_ new: [[String: Any]]) {
        if new.isEmpty { return NSSound.beep() }
        var args: [String: Any] = ["blocks": new]
        if let last = blocks.last(where: { chosen.contains($0.id) }) { args["after"] = last.id }
        guard let ids = (make("form_add", args) as? [String: Any])?["ids"] as? [String] else { return }
        refresh()
        chosen = Set(ids)
    }
    func remove() {
        if chosen.isEmpty { return NSSound.beep() }
        make("form_remove", ["ids": blocks.map(\.id).filter(chosen.contains)])
    }
    func move(_ from: IndexSet, _ to: Int) {
        let ids = from.map { blocks[$0].id }
        let before = blocks[..<to].last { !ids.contains($0.id) }
        make("form_move", ["ids": ids, "after": before?.id ?? ""])
    }
    func set(_ field: String, _ value: Any, group: String?) { make("form_set", [field: value], group: group) }
    func change(_ id: String, _ field: String, _ value: Any, group: String?) {
        make("form_change", ["id": id, field: value], group: group.map { "\(id)-\($0)" })
    }
    func rename(_ id: String, _ new: String) -> Bool {
        guard make("form_change", ["id": id, "new_id": new]) != nil else { return false }
        refresh()
        chosen = [new]
        return true
    }
    func template(_ id: String) { make("form_template", ["template": id]) }
    func undo() { turn("desk_undo") }
    func redo() { turn("desk_redo") }
    private func turn(_ command: String) {
        if (try? desk.call(command)) == nil { NSSound.beep() }
    }

    // MARK: Files

    static let document = UTType("dev.texted.blank.form") ?? .json
    var name: String {
        if let file { return file.deletingPathExtension().lastPathComponent }
        let title = form["title"] as? String ?? ""
        return title.isEmpty ? "Без назви" : title
    }
    /// Asks where to, unless the blank has a place. False if the person changed their mind.
    @discardableResult
    func save(elsewhere: Bool = false) -> Bool {
        if file != nil, !elsewhere { return make("file_save") != nil }
        guard let url = ask(for: Self.document, name: name) else { return false }
        return make("file_save", ["path": url.path, "replace": true]) != nil
    }
    private func mayLeave() -> Bool {
        if saved || (file == nil && blocks.isEmpty) { return true }
        return askToLeave(name) { save() }
    }
    func begin() { if mayLeave() { make("file_new") } }
    func open() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [Self.document]
        if panel.runModal() == .OK, let url = panel.url { open(url) }
    }
    func open(_ url: URL) { if mayLeave() { make("file_open", ["path": url.path]) } }
    /// How many sheets to print, and from which number; nil if the person changed their mind.
    private func askRun() -> [String: Any]? {
        guard blocks.contains(where: { $0.all["printed"] as? Bool == true }) else { return ["print": true] }
        let alert = NSAlert()
        alert.messageText = "Пронумерувати бланки?"
        alert.informativeText = "Номер стане друкарським способом, у кожного бланка свій. Порожній номер лишить місце для нього вільним."
        let number = NSTextField(string: ""), sheets = NSTextField(string: "1")
        number.placeholderString = "000001"
        let grid = NSGridView(views: [
            [NSTextField(labelWithString: "Перший номер:"), number],
            [NSTextField(labelWithString: "Аркушів:"), sheets],
        ])
        grid.column(at: 0).xPlacement = .trailing
        for field in [number, sheets] { field.widthAnchor.constraint(equalToConstant: 130).isActive = true }
        grid.frame.size = grid.fittingSize
        alert.accessoryView = grid
        alert.addButton(withTitle: "Далі")
        alert.addButton(withTitle: "Скасувати")
        alert.window.initialFirstResponder = number
        guard alert.runModal() == .alertFirstButtonReturn else { return nil }
        var run: [String: Any] = ["print": true, "sheets": sheets.integerValue]
        let first = number.stringValue.trimmingCharacters(in: .whitespaces)
        if !first.isEmpty { run["number"] = first }
        return run
    }
    func export(print: Bool) {
        guard let run = print ? askRun() : [:] else { return }
        guard let url = ask(for: .pdf, name: print ? name + " для друку" : name) else { return }
        Task {
            do {
                let args = run.merging(["path": url.path, "replace": true]) { $1 }
                let told = try await desk.later("export_pdf", args).value as? [String: Any]
                let copies = told?["copies"] as? Int ?? 1
                let last = (told?["last_number"] as? String).map { ", останній номер: \($0)" } ?? ""
                say(News(text: "Готово: \(url.lastPathComponent)" + (copies > 1 ? ", бланків на аркуші A4: \(copies)" : "") + last))
            } catch { fail(error) }
        }
    }
    func print() {
        guard let run = askRun() else { return }
        let url = FileManager.default.temporaryDirectory.appending(path: "blank-\(UUID().uuidString).pdf")
        Task {
            defer { try? FileManager.default.removeItem(at: url) }
            do {
                _ = try await desk.later("export_pdf", run.merging(["path": url.path]) { $1 })
                guard let data = try? Data(contentsOf: url), let pdf = PDFDocument(data: data) else { return }
                let info = NSPrintInfo()
                if let size = pdf.page(at: 0)?.bounds(for: .mediaBox), size.width > size.height { info.orientation = .landscape }
                pdf.printOperation(for: info, scalingMode: .pageScaleNone, autoRotate: true)?.run()
            } catch { fail(error) }
        }
    }
    /// What to give an agent so that it finds this window.
    func copyDoor() {
        copyCommand(door: "blank-mcp", name: "blank")
        say(News(text: "Команду скопійовано: встав її в термінал"))
    }
    /// The hands there are, for filling in blanks.
    var hands: [Field.Choice] { panels.form.first { $0.id == "hand" }?.choices ?? [] }
}
extension Desk {
    /// The sheets as a PDF without fields, for the screen.
    func sheets() -> Data? {
        var length = 0
        guard let bytes = blank_sheets(host, &length) else { return nil }
        defer { blank_drop_sheets(bytes, length) }
        return Data(bytes: bytes, count: length)
    }
}
