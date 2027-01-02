import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// What of the stamp is looked at.
enum Side: String, CaseIterable {
    case design, print, rubber
    var title: String {
        switch self {
        case .design: "Макет"
        case .print: "Відбиток"
        case .rubber: "Гума"
        }
    }
    var icon: String {
        switch self {
        case .design: "pencil.and.ruler"
        case .print: "seal"
        case .rubber: "square.stack.3d.up"
        }
    }
}
struct Panels: Decodable {
    struct Kind: Decodable, Identifiable {
        let id, title, icon: String
    }
    struct Design: Decodable {
        let design, part: [Field]
        let kinds: [Kind]
        let templates: [Field.Choice]
    }
    struct Print: Decodable {
        let print: [Field]
        let presets: [Field.Choice]
        let inks: [String: [Double]]
    }
    let design: Design
    let print: Print
}
/// A part as the desk gives it.
struct Part: Identifiable {
    let all: [String: Any]
    var id: String { all["id"] as? String ?? "" }
    var kind: String { all["kind"] as? String ?? "" }
    /// The words of those that have any.
    var label: String {
        ["arc", "text", "number"].contains(kind) ? (all["label"] as? String ?? "").replacing("\n", with: " ") : ""
    }
    func number(_ key: String) -> Double { (all[key] as? NSNumber)?.doubleValue ?? 0 }
}
/// A picture, and its size in millimetres.
struct Shown {
    let side: Side
    let image: CGImage
    let size: CGSize
}

@MainActor @Observable
final class Model {
    private(set) var panels = Panels(
        design: .init(design: [], part: [], kinds: [], templates: []), print: .init(print: [], presets: [], inks: [:]))
    private(set) var design: [String: Any] = [:]
    private(set) var print: [String: Any] = [:]
    private(set) var parts: [Part] = []
    /// Where parts lie, in millimetres from the middle.
    private(set) var places: [String: CGRect] = [:]
    private(set) var shown: Shown?
    /// Pictures of what there is to choose from: by what it is, then by id.
    private(set) var tiles: [String: [String: CGImage]] = [:]
    /// The stamp from each of its sides, small.
    private(set) var sides: [Side: CGImage] = [:]
    /// The rubber in space, while it is looked at.
    private(set) var solid: Solid?
    /// Whether it is shown as the paper squeezes it.
    var pressed = false { didSet { if pressed != oldValue { look() } } }
    private(set) var file: URL?
    private(set) var saved = true
    private(set) var news: News?
    var chosen: Set<String> = []
    var side = Side.design { didSet { if side != oldValue { look() } } }

    @ObservationIgnored private var desk: Desk!
    @ObservationIgnored private var seen: UInt64 = 0
    @ObservationIgnored private var looking = false
    @ObservationIgnored private var stale = false
    @ObservationIgnored private var keeping: Task<Void, Never>?
    @ObservationIgnored private var hush: Task<Void, Never>?

    init() {
        desk = Desk(pechatka_new(), name: "Pechatka", other: "PECHATKA_FOLDER") { [weak self] in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.refresh() } }
        }
        do {
            let about = try desk.call("about").value as? [String: Any] ?? [:]
            panels = try JSONDecoder().decode(Panels.self, from: JSONSerialization.data(withJSONObject: about["panels"] ?? [:]))
        } catch { fail(error) }
        do { try desk.recall() } catch { fail(error) }
        do { try desk.serve() } catch { fail(error) }
        refresh()
        Task {
            for of in ["template", "kind", "shape", "font", "format", "align", "sign", "style", "preset", "rubber", "ink", "stock", "under"] {
                await draw(of)
            }
        }
    }

    // MARK: What the desk says

    private func refresh() {
        do {
            let journal = try desk.call("desk_journal", ["since": seen]).value as? [String: Any]
            let new = (journal?["changes"] as? [[String: Any]] ?? []).filter { $0["by"] as? String == "agent" }
            let answer = try desk.call("design_get")
            seen = answer.revision
            design = answer.value as? [String: Any] ?? [:]
            parts = (design["parts"] as? [[String: Any]] ?? []).map(Part.init)
            print = try desk.call("print_get").value as? [String: Any] ?? [:]
            let info = try desk.call("design_info").value as? [String: Any]
            places = [:]
            for part in info?["parts"] as? [[String: Any]] ?? [] {
                guard let id = part["id"] as? String, let r = part["rect"] as? [Double], r.count == 4 else { continue }
                places[id] = CGRect(x: r[0], y: r[1], width: r[2], height: r[3])
            }
            let left = chosen.intersection(parts.map(\.id))
            if left != chosen { chosen = left }
            let file = try desk.call("file_info").value as? [String: Any]
            self.file = (file?["path"] as? String).map { URL(fileURLWithPath: $0) }
            saved = file?["saved"] as? Bool ?? true
            if let last = new.last?["command"] as? String { say(News(text: Self.done(last), agent: true)) }
        } catch { fail(error) }
        look()
        keeping?.cancel()
        keeping = Task {
            try? await Task.sleep(for: .seconds(1))
            if !Task.isCancelled { keep() }
        }
    }
    private static func done(_ command: String) -> String {
        switch command {
        case "desk_undo", "desk_redo": "Агент повернув зміну"
        case "file_open", "file_new", "design_template": "Агент відкрив іншу печатку"
        case "file_save": "Агент зберіг печатку"
        case "design_add", "design_picture": "Агент додав частини"
        case "design_remove": "Агент прибрав частини"
        case "print_set", "print_preset": "Агент змінив відбиток"
        default: "Агент змінив макет"
        }
    }
    private static func image(_ data: Data?) -> CGImage? {
        guard let data, let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }
    /// Without a picture a choice still has its name, so nothing is said of a failure.
    private func draw(_ of: String) async {
        guard let answer = try? await desk.later("look_choices", ["of": of]),
              let ids = (answer.value as? [String: Any])?["ids"] as? [String] else { return }
        tiles[of] = Dictionary(zip(ids, answer.pictures).compactMap { id, data in Self.image(data).map { (id, $0) } }) { $1 }
    }
    /// The small pictures of this stamp, when the large one is done.
    private func drawSmall() async {
        await draw("part")
        for side in Side.allCases {
            // A newer change goes first.
            if stale { return }
            let args: [String: Any] = side == .print ? ["dpi": 200] : ["side": 320]
            if let answer = try? await desk.later("look_\(side.rawValue)", args) { sides[side] = Self.image(answer.pictures.first) }
        }
    }
    /// Draws what is looked at. While one picture is made, changes wait and are drawn at once.
    private func look() {
        stale = true
        if looking { return }
        looking = true
        Task {
            while stale {
                stale = false
                let side = side
                do {
                    if side == .rubber {
                        let answer = try await desk.later("look_relief", ["pressed": pressed])
                        if let value = answer.value as? [String: Any], answer.pictures.count == 2,
                           let heights = Self.image(answer.pictures[0]), let colours = Self.image(answer.pictures[1]) {
                            nonisolated(unsafe) let value = value
                            let built = await Task.detached(priority: .userInitiated) { Solid(value: value, heights: heights, colours: colours) }.value
                            if let built { solid = built }
                        }
                        if !stale { await drawSmall() }
                        continue
                    }
                    let args: [String: Any] = side == .print ? ["dpi": 700] : ["side": 2000]
                    let answer = try await desk.later("look_\(side.rawValue)", args)
                    guard let size = (answer.value as? [String: Any])?["size"] as? [Double], size.count == 2,
                          let image = Self.image(answer.pictures.first) else { continue }
                    if side == self.side { shown = Shown(side: side, image: image, size: CGSize(width: size[0], height: size[1])) }
                } catch { fail(error) }
                if !stale { await drawSmall() }
            }
            looking = false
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
            "must fit in them": "Номер має вміщатися у вибрану кількість цифр",
            "typeface has no": "У цьому шрифті немає такого знака",
            "nothing on the stamp": "На печатці ще нічого немає",
            "nothing to print in the picture": "На малюнку немає нічого темного",
            "too many small parts": "Малюнок задрібний для печатки: візьми простіший",
            "characters are the most": "Напис задовгий",
            "parts are the most": "Забагато частин",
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
    func kind(_ id: String) -> Panels.Kind? { panels.design.kinds.first { $0.id == id } }
    /// The part whose settings are shown.
    var part: Part? { chosen.count == 1 ? parts.first { $0.id == chosen.first } : nil }
    /// The colour of the ink as it comes.
    var ink: [Double]? { (print["ink"] as? String).flatMap { panels.print.inks[$0] } }

    func add(_ kind: Panels.Kind) {
        var new: [String: Any] = ["kind": kind.id]
        switch kind.id {
        case "picture": return addPicture()
        case "arc": (new["label"], new["inset"]) = ("НАПИС ПО КОЛУ", 2.5)
        case "text": new["label"] = "НАПИС"
        case "date": (new["font"], new["size"]) = ("mono", 3.5)
        case "number": (new["label"], new["font"], new["size"]) = ("№ ", "mono", 3.5)
        case "sign": new["size"] = 4
        default: break
        }
        // A plate covers what is under it.
        put([new], over: kind.id == "plate" ? "" : nil)
    }
    private func addPicture() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.message = "Вибери малюнок або логотип: темне стане відбитком"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let png = FileManager.default.temporaryDirectory.appending(path: "stamp-\(UUID().uuidString).png")
        defer { try? FileManager.default.removeItem(at: png) }
        // Whatever the picture is, the desk takes PNG.
        let options = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 1600,
        ] as CFDictionary
        let image = CGImageSourceCreateWithURL(url as CFURL, nil).flatMap { CGImageSourceCreateThumbnailAtIndex($0, 0, options) }
            ?? NSImage(contentsOf: url)?.cgImage(forProposedRect: nil, context: nil, hints: nil)
        guard let image, let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]),
              (try? data.write(to: png)) != nil else {
            return say(News(text: "Малюнок не прочитано", wrong: true))
        }
        choose(make("design_picture", ["path": png.path]))
    }
    func double() {
        put(parts.filter { chosen.contains($0.id) }.map { part in part.all.filter { $0.key != "id" } })
    }
    private func put(_ new: [[String: Any]], over: String? = nil) {
        if new.isEmpty { return NSSound.beep() }
        // What is read of a picture is only the number of its points.
        if new.contains(where: { $0["kind"] as? String == "picture" }) {
            return say(News(text: "Малюнок не дублюється: додай його ще раз із файлу", wrong: true))
        }
        var args: [String: Any] = ["parts": new.map { $0.filter { $0.key != "outline" } }]
        if let over = over ?? parts.last(where: { chosen.contains($0.id) })?.id { args["over"] = over }
        choose(make("design_add", args))
    }
    private func choose(_ told: Any?) {
        guard let ids = (told as? [String: Any])?["ids"] as? [String] else { return }
        refresh()
        chosen = Set(ids)
    }
    func remove() {
        if chosen.isEmpty { return NSSound.beep() }
        make("design_remove", ["ids": parts.map(\.id).filter(chosen.contains)])
    }
    func move(_ from: IndexSet, _ to: Int) {
        let ids = from.map { parts[$0].id }
        let under = parts[..<to].last { !ids.contains($0.id) }
        make("design_move", ["ids": ids, "over": under?.id ?? ""])
    }
    /// Which part is there.
    func at(_ place: CGPoint) -> String? {
        ((try? desk.call("design_at", ["x": place.x, "y": place.y]))?.value as? [String: Any])?["id"] as? String
    }
    /// Words along the edge go around it, other parts go anywhere, and the edge stays.
    func drag(_ part: Part, from: CGPoint, to: CGPoint, number: Int) {
        let group = "drag-\(number)"
        switch part.kind {
        case "ring", "plate": return
        case "arc":
            let turn = (atan2(to.x, -to.y) - atan2(from.x, -from.y)) * 180 / .pi
            let at = (part.number("at") + turn).rounded()
            change(part.id, ["at": at - 360 * (at / 360).rounded()], group: group)
        default:
            let along = { (key: String, by: Double) in min(max(((part.number(key) + by) * 10).rounded() / 10, -70), 70) }
            change(part.id, ["x": along("x", to.x - from.x), "y": along("y", to.y - from.y)], group: group)
        }
    }
    func set(_ command: String, _ field: String, _ value: Any, group: String?) { make(command, [field: value], group: group) }
    func change(_ id: String, _ fields: [String: Any], group: String?) {
        make("design_change", fields.merging(["id": id]) { $1 }, group: group.map { "\(id)-\($0)" })
    }
    func template(_ id: String) { make("design_template", ["template": id]) }
    func preset(_ id: String) { make("print_preset", ["preset": id]) }
    /// Whether a number on the stamp goes on with each print.
    private var counts: Bool { parts.contains { $0.kind == "number" } }
    /// Presses the stamp once more: its wheels turn, as they would.
    func again() {
        let seed = (print["seed"] as? NSNumber)?.intValue ?? 1
        if counts { make("design_advance", group: "again-\(seed)") }
        make("print_set", ["seed": seed % 9999 + 1], group: "again-\(seed)")
        if side == .design { side = .print }
    }
    func undo() { turn("desk_undo") }
    func redo() { turn("desk_redo") }
    private func turn(_ command: String) {
        if (try? desk.call(command)) == nil { NSSound.beep() }
    }

    // MARK: Files

    static let document = UTType("dev.texted.pechatka.stamp") ?? .json
    var name: String {
        if let file { return file.deletingPathExtension().lastPathComponent }
        let title = design["title"] as? String ?? ""
        return title.isEmpty ? "Без назви" : title
    }
    /// Asks where to, unless the stamp has a place. False if the person changed their mind.
    @discardableResult
    func save(elsewhere: Bool = false) -> Bool {
        if file != nil, !elsewhere { return make("file_save") != nil }
        guard let url = ask(for: Self.document, name: name) else { return false }
        return make("file_save", ["path": url.path, "replace": true]) != nil
    }
    private func mayLeave() -> Bool {
        if saved || (file == nil && parts.isEmpty) { return true }
        return askToLeave(name) { save() }
    }
    func begin() { if mayLeave() { make("file_new") } }
    func open() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [Self.document]
        if panel.runModal() == .OK, let url = panel.url { open(url) }
    }
    func open(_ url: URL) { if mayLeave() { make("file_open", ["path": url.path]) } }

    private func export(_ command: String, _ args: [String: Any], to url: URL, said: String? = nil, prints: Int = 0) {
        Task {
            do {
                _ = try await desk.later(command, args.merging(["path": url.path]) { $1 })
                var said = said ?? "Готово: \(url.lastPathComponent)"
                // These numbers are used now.
                if prints > 0, counts, let told = make("design_advance", ["prints": prints]) as? [String: Any],
                   let next = (told["next"] as? [String])?.first { said += ". Далі буде \(next)" }
                say(News(text: said))
            } catch { fail(error) }
        }
    }
    func exportPrint(clear: Bool) {
        guard let url = ask(for: clear ? .png : .jpeg, name: name + (clear ? " чорнило" : " відбиток")) else { return }
        export("export_picture", ["clear": clear, "replace": true], to: url, prints: 1)
    }
    /// Files of their own for each print, none of them over another.
    func exportMany() {
        let alert = NSAlert()
        alert.messageText = "Скільки відбитків?"
        alert.informativeText = "Кожен буде трохи інший, як від руки: PNG без паперу, 600 точок на дюйм."
        let count = NSTextField(string: "10")
        count.frame = NSRect(x: 0, y: 0, width: 80, height: 24)
        alert.accessoryView = count
        alert.addButton(withTitle: "Далі")
        alert.addButton(withTitle: "Скасувати")
        alert.window.initialFirstResponder = count
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        let many = min(max(count.integerValue, 1), 50)
        guard let url = ask(for: .png, name: name) else { return }
        say(News(text: "Притискаю \(many)…"))
        export("export_picture", ["clear": true, "count": many], to: url, said: "Готово, відбитків: \(many)", prints: many)
    }
    func exportDrawing(mirror: Bool) {
        guard let url = ask(for: .svg, name: name + (mirror ? " дзеркально" : " макет")) else { return }
        export("export_svg", ["mirror": mirror, "replace": true], to: url)
    }
    /// The ink alone, to be put into another program.
    func copyPrint() {
        let url = FileManager.default.temporaryDirectory.appending(path: "print-\(UUID().uuidString).png")
        Task {
            defer { try? FileManager.default.removeItem(at: url) }
            do {
                _ = try await desk.later("export_picture", ["path": url.path, "clear": true])
                let data = try Data(contentsOf: url)
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setData(data, forType: .png)
                say(News(text: "Відбиток скопійовано"))
            } catch { fail(error) }
        }
    }
    /// What to give an agent so that it finds this window.
    func copyDoor() {
        copyCommand(door: "pechatka-mcp", name: "pechatka")
        say(News(text: "Команду скопійовано: встав її в термінал"))
    }
}
