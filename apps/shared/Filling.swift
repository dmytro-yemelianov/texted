import SwiftUI
import UniformTypeIdentifiers

/// Fills in a PDF form by hand: its own zones are asked about one by one.
struct Filling: View {
    struct Zone: Decodable, Identifiable {
        struct Write: Decodable {
            let way, only: String
            let count: Int
        }
        let name, kind, label, hint: String
        let required: Bool
        let options: [String]?
        let write: Write?
        var id: String { name }
        /// The parts of a date share a label.
        var title: String {
            let part = name.hasSuffix(".day") ? "день" : name.hasSuffix(".month") ? "місяць" : name.hasSuffix(".year") ? "рік" : nil
            let label = label.isEmpty ? name : label
            return (part.map { "\(label), \($0)" } ?? label) + (required ? " *" : "")
        }
    }
    let desk: Desk
    let hands: [Field.Choice]
    @Environment(\.dismiss) private var dismiss
    @State private var form: URL?
    @State private var zones: [Zone] = []
    @State private var texts: [String: String] = [:]
    @State private var ticks: [String: Bool] = [:]
    @State private var hand = ""
    @State private var wrong: String?
    @State private var busy = false

    var body: some View {
        VStack(spacing: 0) {
            if form == nil {
                ContentUnavailableView {
                    Label("Бланк для заповнення", systemImage: "doc.text")
                } description: {
                    Text("PDF із полями: зроблений у «Бланку» або будь-де. Те, що в ньому вже набрано, теж буде написано від руки.")
                } actions: {
                    Button("Вибрати PDF…") { choose() }.buttonStyle(.borderedProminent)
                }
            } else {
                Form {
                    Section {
                        LabeledContent("Бланк") { Button(form?.lastPathComponent ?? "") { choose() } }
                        Picker("Почерк", selection: $hand) {
                            Text("Як каже бланк").tag("")
                            ForEach(hands) { Text($0.title).tag($0.id) }
                        }
                    }
                    Section("Що писати") {
                        ForEach(zones) { zone in control(zone) }
                    }
                }
                .formStyle(.grouped)
            }
            Divider()
            HStack {
                if let wrong {
                    Label(wrong, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange).lineLimit(4).textSelection(.enabled)
                } else if zones.contains(where: { $0.kind == "signature" }) {
                    Text("Підпис і печатка залишаться для людини.").foregroundStyle(.secondary)
                }
                Spacer()
                Button("Закрити", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Написати…") { write() }
                    .keyboardShortcut(.defaultAction)
                    .disabled(form == nil || busy)
            }
            .padding(16)
        }
        .frame(width: 540, height: 620)
    }
    @ViewBuilder
    private func control(_ zone: Zone) -> some View {
        switch zone.kind {
        case "text":
            let text = Binding(get: { texts[zone.name] ?? "" }, set: { texts[zone.name] = $0 })
            let many = zone.write?.way == "lines" && zone.write?.count ?? 1 > 1
            TextField(text: text, prompt: Text(zone.hint), axis: many ? .vertical : .horizontal) { Text(zone.title) }
                .lineLimit(many ? 2...6 : 1...1)
        case "tick":
            Toggle(zone.title, isOn: Binding(get: { ticks[zone.name] ?? false }, set: { ticks[zone.name] = $0 }))
        case "choice":
            Picker(zone.title, selection: Binding(get: { texts[zone.name] ?? "" }, set: { texts[zone.name] = $0 })) {
                Text("Не вибрано").tag("")
                ForEach(zone.options ?? [], id: \.self) { Text($0).tag($0) }
            }
        default: EmptyView()
        }
    }
    private func choose() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.pdf]
        if panel.runModal() == .OK, let url = panel.url { Task { await read(url) } }
    }
    private func read(_ url: URL) async {
        do {
            let value = try await desk.later("fill_read", ["path": url.path]).value as? [String: Any] ?? [:]
            let all = value["zones"] as? [[String: Any]] ?? []
            zones = try JSONDecoder().decode([Zone].self, from: JSONSerialization.data(withJSONObject: all))
            (texts, ticks) = ([:], [:])
            for zone in all {
                guard let name = zone["name"] as? String else { continue }
                if let text = zone["value"] as? String { texts[name] = text }
                if zone["kind"] as? String == "tick" { ticks[name] = zone["value"] as? Bool }
            }
            (form, wrong) = (url, nil)
        } catch { fail(error) }
    }
    private func write() {
        guard let form else { return }
        guard let to = ask(for: .pdf, name: form.deletingPathExtension().lastPathComponent + " заповнений") else { return }
        // An empty text clears what was typed into the PDF before.
        var values: [String: Any] = texts
        for (name, on) in ticks { values[name] = on }
        var args: [String: Any] = ["path": form.path, "to": to.path, "replace": true, "values": values]
        if !hand.isEmpty { args["hand"] = hand }
        (busy, wrong) = (true, nil)
        Task {
            defer { busy = false }
            do {
                let told = try await desk.later("fill_write", args).value as? [String: Any]
                NSWorkspace.shared.open(to)
                let left = (told?["required_left"] as? [String] ?? []).filter { name in zones.first { $0.name == name }?.kind != "signature" }
                if let missing = told?["missing_letters"] as? String, !missing.isEmpty {
                    wrong = "Готово, але цих знаків почерк не має: \(missing)"
                } else if !left.isEmpty {
                    let titles = zones.filter { left.contains($0.name) }.map(\.title)
                    wrong = "Готово, але порожні обов’язкові: \(titles.joined(separator: ", "))"
                } else { dismiss() }
            } catch { fail(error) }
        }
    }
    private func fail(_ error: Error) {
        var text = error.localizedDescription
        // Name zones as the form does.
        for zone in zones.sorted(by: { $0.name.count > $1.name.count }) {
            text = text.replacingOccurrences(of: "\(zone.name):", with: "«\(zone.title)»:")
                .replacingOccurrences(of: "\(zone.name) takes", with: "«\(zone.title)» takes")
        }
        for (said, here) in [
            ("nothing is written. ", ""), ("the text does not fit in its zone", "текст не вміщається"),
            ("takes digits only", "тільки цифри"), ("characters for", "знаків, а клітинок"), (" boxes", ""),
            ("characters, and", "знаків, а можна до"), (" are the most", ""),
        ] { text = text.replacingOccurrences(of: said, with: here) }
        struct Said: LocalizedError { let errorDescription: String? }
        wrong = explained(Said(errorDescription: text), [
            "has no fields": "У цьому PDF немає полів для заповнення",
            "is protected": "PDF захищений паролем: спершу збережи його без пароля",
            "XFA": "Це форма XFA: її заповнюють лише програми Adobe",
            "is signed": "PDF уже підписаний, і будь-яка зміна зіпсує підпис",
            "is turned": "Сторінка PDF повернута: спершу збережи її рівно",
            "cannot be read": "Цей PDF не читається",
        ]).replacingOccurrences(of: "Не вийшло: «", with: "«")
    }
}
