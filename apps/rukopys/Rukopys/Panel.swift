import SwiftUI

/// Settings of the look, built from what the module says of them.
struct Panel: View {
    let model: Model
    /// The groups that are folded, kept between runs.
    @AppStorage("folded") private var folded = "Помилки"

    private func open(_ group: String) -> Binding<Bool> {
        let all = folded.split(separator: "|").map(String.init)
        return Binding(get: { !all.contains(group) }, set: { open in
            folded = (all.filter { $0 != group } + (open ? [] : [group])).joined(separator: "|")
        })
    }
    private func shown(_ field: Field) -> Bool {
        guard let only = field.only else { return true }
        return only.values.contains(model.look[only.field] as? String ?? "")
    }
    var body: some View {
        Form {
            Section {
                Menu("Почати з готового") {
                    ForEach(model.panels.look.presets) { preset in
                        Button(preset.title) { model.preset(preset.id) }
                    }
                }
            }
            ForEach(model.panels.look.groups, id: \.title) { group in
                Section(isExpanded: open(group.title)) {
                    ForEach(model.panels.look.fields.filter { $0.group == group.title && shown($0) }) { field in
                        Setting(model: model, field: field)
                            .disabled(field.real && !model.real)
                            .help(field.real && !model.real ? "Видно лише на справжньому папері" : "")
                    }
                } header: {
                    Label(group.title, systemImage: group.icon).font(.headline)
                }
            }
        }
        .formStyle(.grouped)
    }
}
private struct Setting: View {
    let model: Model
    let field: Field
    /// Counts the pulls of the slider: each is undone at once.
    @State private var pull = 0

    private var name: some View {
        Label {
            Text(field.title)
        } icon: {
            Image(systemName: field.icon).foregroundStyle(.tint).frame(width: 20)
        }
    }
    var body: some View {
        switch field.kind {
        case "choice":
            Picker(selection: Binding(
                get: { model.look[field.id] as? String ?? "" },
                set: { model.set(field.id, $0) }
            )) {
                ForEach(field.choices ?? []) { Text($0.title).tag($0.id) }
            } label: { name }
        case "number":
            let value = (model.look[field.id] as? NSNumber)?.doubleValue ?? 0
            let (low, high, step) = (field.min ?? 0, field.max ?? 1, field.step ?? 0.1)
            VStack(alignment: .leading, spacing: 2) {
                LabeledContent { Text(said(value)).monospacedDigit() } label: { name }
                Slider(value: Binding(get: { value }, set: { new in
                    // Steps are kept here: marks for each would crowd the slider.
                    let new = min(max((new / step).rounded() * step, low), high)
                    if abs(new - value) > step / 2 { model.set(field.id, new, group: "\(field.id)-\(pull)") }
                }), in: low...high) { Text(field.title) } onEditingChanged: { _ in pull += 1 }
                    .labelsHidden()
            }
        case "whole":
            let value = (model.look[field.id] as? NSNumber)?.intValue ?? 1
            LabeledContent {
                HStack {
                    Text("\(value)").monospacedDigit()
                    Button("Інший") {
                        model.set(field.id, value >= Int(field.max ?? 9999) ? Int(field.min ?? 1) : value + 1)
                    }
                }
            } label: { name }
        case "switch":
            Toggle(isOn: Binding(
                get: { model.look[field.id] as? Bool ?? false },
                set: { model.set(field.id, $0) }
            )) { name }
        case "color":
            let own = model.look[field.id] as? String ?? ""
            LabeledContent {
                HStack {
                    if !own.isEmpty { Button("Звичайний") { model.set(field.id, "") } }
                    ColorPicker(field.title, selection: Binding(
                        get: { color },
                        set: { if let hex = hex($0), hex != own { model.set(field.id, hex, group: field.id) } }
                    ), supportsOpacity: false).labelsHidden()
                }
            } label: { name }
        default: EmptyView()
        }
    }
    private func said(_ value: Double) -> String {
        if field.unit == "" && field.max ?? 1 <= 1 { return value.formatted(.percent.precision(.fractionLength(0))) }
        return value.formatted(.number.precision(.fractionLength(0...2))) + (field.unit.map { $0.isEmpty ? "" : " " + $0 } ?? "")
    }
    private var color: Color {
        let c = model.pages?.ink ?? [0, 0, 0]
        return Color(.sRGB, red: c[0] / 255, green: c[1] / 255, blue: c[2] / 255)
    }
    private func hex(_ color: Color) -> String? {
        guard let c = NSColor(color).usingColorSpace(.sRGB) else { return nil }
        let part = { (v: CGFloat) in Int((min(max(v, 0), 1) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", part(c.redComponent), part(c.greenComponent), part(c.blueComponent))
    }
}
