import SwiftUI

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
    let real: Bool?
    /// The kinds of blocks it is for.
    let `for`: [String]?
    /// Left empty, it takes what the whole document says.
    let own: Bool?
}
/// Something to choose: its picture, and what it is called below.
struct Tile: View {
    let title: String
    let image: CGImage?
    /// Shown when there is no picture.
    var icon = "square.dashed"
    var chosen = false
    let choose: () -> Void

    var body: some View {
        Button(action: choose) {
            VStack(spacing: 3) {
                Group {
                    if let image {
                        Image(decorative: image, scale: 2).resizable().aspectRatio(contentMode: .fit)
                    } else {
                        Color(white: 0.97).aspectRatio(184 / 128, contentMode: .fit)
                            .overlay { Image(systemName: icon).font(.title2).foregroundStyle(Color(red: 0.17, green: 0.24, blue: 0.58)) }
                    }
                }
                .clipShape(.rect(cornerRadius: 6))
                .overlay { RoundedRectangle(cornerRadius: 6).strokeBorder(chosen ? Color.accentColor : .gray.opacity(0.35), lineWidth: chosen ? 2.5 : 1) }
                Text(title).font(.caption).multilineTextAlignment(.center).lineLimit(2)
                    .foregroundStyle(chosen ? .primary : .secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .help(title)
    }
}
/// Tiles in even columns.
struct Tiles<Content: View>: View {
    var least = 76.0
    @ViewBuilder let content: Content
    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: least), spacing: 8, alignment: .top)], spacing: 8) { content }
    }
}
/// One setting, with the control that suits it.
struct Setting: View {
    let field: Field
    let value: Any?
    /// The colour of the ink when none is chosen, from 0 to 255.
    var ink: [Double]?
    /// What the whole document says, for a setting that may be left empty.
    var whole: Double?
    /// What the choices look like, by their ids. With them they are tiles, not a menu.
    var pictures: [String: CGImage] = [:]
    /// Changes of one group are undone together.
    let set: (Any, String?) -> Void
    /// Counts the pulls of the slider: each is undone at once.
    @State private var pull = 0
    /// A list as it is being typed, when it may not be whole yet.
    @State private var draft: String?
    @FocusState private var typing: Bool

    private var name: some View {
        Label {
            Text(field.title)
        } icon: {
            Image(systemName: field.icon).foregroundStyle(.tint).frame(width: 20)
        }
    }
    var body: some View {
        switch field.kind {
        case "choice" where !pictures.isEmpty:
            VStack(alignment: .leading, spacing: 7) {
                name
                Tiles {
                    ForEach(field.choices ?? []) { choice in
                        Tile(title: choice.title, image: pictures[choice.id], chosen: value as? String == choice.id) { set(choice.id, nil) }
                    }
                }
            }
        case "choice":
            Picker(selection: Binding(
                get: { value as? String ?? "" },
                set: { set($0, nil) }
            )) {
                if value as? String == nil { Text("Звичайне").tag("") }
                ForEach(field.choices ?? []) { Text($0.title).tag($0.id) }
            } label: { name }
        case "number" where field.own == true && !(value is NSNumber):
            LabeledContent {
                Button("Як у всьому бланку") { set(whole ?? field.min ?? 1, nil) }.help("Задати своє значення")
            } label: { name }
        case "number":
            let value = (value as? NSNumber)?.doubleValue ?? 0
            let (low, high, step) = (field.min ?? 0, field.max ?? 1, field.step ?? 0.1)
            VStack(alignment: .leading, spacing: 2) {
                LabeledContent {
                    HStack {
                        if field.own == true {
                            Button("Скинути", systemImage: "arrow.uturn.backward") { set(NSNull(), nil) }
                                .labelStyle(.iconOnly).buttonStyle(.borderless).help("Як у всьому бланку")
                        }
                        Text(said(value)).monospacedDigit()
                    }
                } label: { name }
                Slider(value: Binding(get: { value }, set: { new in
                    // Steps are kept here: marks for each would crowd the slider.
                    let new = min(max((new / step).rounded() * step, low), high)
                    if abs(new - value) > step / 2 { set(new, "\(field.id)-\(pull)") }
                }), in: low...high) { Text(field.title) } onEditingChanged: { _ in pull += 1 }
                    .labelsHidden()
            }
        case "whole":
            let value = (value as? NSNumber)?.intValue ?? 1
            LabeledContent {
                HStack {
                    Text("\(value)").monospacedDigit()
                    Button("Інший") {
                        set(value >= Int(field.max ?? 9999) ? Int(field.min ?? 1) : value + 1, nil)
                    }
                }
            } label: { name }
        case "count":
            let value = (value as? NSNumber)?.intValue ?? 1
            Stepper(value: Binding(get: { value }, set: { set($0, field.id) }), in: Int(field.min ?? 1)...Int(field.max ?? 99)) {
                LabeledContent { Text("\(value)").monospacedDigit() } label: { name }
            }
        case "digits":
            // It is taken when it is whole, as a name is.
            LabeledContent {
                TextField(field.title, text: Binding(
                    get: { draft ?? "\((value as? NSNumber)?.intValue ?? 0)" },
                    set: { draft = $0.filter(\.isNumber) }
                ))
                .labelsHidden().multilineTextAlignment(.trailing).monospacedDigit().focused($typing)
                .onSubmit(takeDigits)
            } label: { name }
            .onChange(of: typing) { if !typing { takeDigits() } }
        case "date":
            let own = value as? String ?? ""
            VStack(alignment: .leading, spacing: 6) {
                Toggle(isOn: Binding(get: { own.isEmpty }, set: { set($0 ? "" : Self.days.string(from: .now), nil) })) {
                    Label { Text("Завжди сьогоднішня") } icon: { Image(systemName: field.icon).foregroundStyle(.tint).frame(width: 20) }
                }
                if !own.isEmpty {
                    DatePicker(field.title, selection: Binding(
                        get: { Self.days.date(from: own) ?? .now },
                        set: { set(Self.days.string(from: $0), field.id) }
                    ), displayedComponents: .date)
                }
            }
        case "long":
            VStack(alignment: .leading, spacing: 5) {
                name
                TextField(field.title, text: Binding(
                    get: { value as? String ?? "" },
                    set: { if $0 != value as? String ?? "" { set($0, "\(field.id)-\(pull)") } }
                ), axis: .vertical)
                .labelsHidden().textFieldStyle(.roundedBorder).lineLimit(1...8)
                .focused($typing)
            }
            .onChange(of: typing) { pull += 1 }
        case "name":
            // It is taken when it is whole: half a name would be another one.
            LabeledContent {
                TextField(field.title, text: Binding(get: { draft ?? value as? String ?? "" }, set: { draft = $0 }), prompt: Text("немає"))
                    .labelsHidden().multilineTextAlignment(.trailing).focused($typing)
                    .onSubmit(take)
            } label: { name }
            .onChange(of: typing) { if !typing { take() } }
        case "list":
            VStack(alignment: .leading, spacing: 5) {
                name
                TextField(field.title, text: Binding(
                    get: { draft ?? (value as? [String] ?? []).joined(separator: "\n") },
                    set: { new in
                        draft = new
                        let all = new.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
                        if all.count > 1, all != value as? [String] ?? [] { set(all, "\(field.id)-\(pull)") }
                    }
                ), axis: .vertical)
                .labelsHidden().textFieldStyle(.roundedBorder).lineLimit(2...12)
                .focused($typing)
                Text("По одному в рядку, новий рядок: ⌥↩").font(.caption).foregroundStyle(.secondary)
            }
            .onChange(of: typing) { (pull, draft) = (pull + 1, nil) }
        case "switch":
            Toggle(isOn: Binding(
                get: { value as? Bool ?? false },
                set: { set($0, nil) }
            )) { name }
        case "color":
            let own = value as? String ?? ""
            LabeledContent {
                HStack {
                    if !own.isEmpty { Button("Звичайний") { set("", nil) } }
                    ColorPicker(field.title, selection: Binding(
                        get: { color },
                        set: { if let hex = hex($0), hex != own { set(hex, field.id) } }
                    ), supportsOpacity: false).labelsHidden()
                }
            } label: { name }
        default: EmptyView()
        }
    }
    private static let days: DateFormatter = {
        let days = DateFormatter()
        days.locale = Locale(identifier: "en_US_POSIX")
        days.calendar = Calendar(identifier: .gregorian)
        days.dateFormat = "yyyy-MM-dd"
        return days
    }()
    private func takeDigits() {
        if let draft, let new = Int(draft), new != (value as? NSNumber)?.intValue { set(min(new, Int(field.max ?? 999_999_999)), nil) }
        draft = nil
    }
    private func take() {
        if let draft, draft != value as? String ?? "" { set(draft, nil) }
        draft = nil
    }
    private func said(_ value: Double) -> String {
        if field.unit == "" && field.max ?? 1 <= 1 { return value.formatted(.percent.precision(.fractionLength(0))) }
        return value.formatted(.number.precision(.fractionLength(0...2))) + (field.unit.map { $0.isEmpty ? "" : " " + $0 } ?? "")
    }
    /// The chosen colour.
    private var own: [Double]? {
        guard let text = value as? String, text.count == 7, let all = Int(text.dropFirst(), radix: 16) else { return nil }
        return [all >> 16, all >> 8 & 255, all & 255].map(Double.init)
    }
    private var color: Color {
        let c = own ?? ink ?? [0, 0, 0]
        return Color(.sRGB, red: c[0] / 255, green: c[1] / 255, blue: c[2] / 255)
    }
    private func hex(_ color: Color) -> String? {
        guard let c = NSColor(color).usingColorSpace(.sRGB) else { return nil }
        let part = { (v: CGFloat) in Int((min(max(v, 0), 1) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", part(c.redComponent), part(c.greenComponent), part(c.blueComponent))
    }
}
