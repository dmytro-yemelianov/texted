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
                        Setting(field: field, value: model.look[field.id], ink: model.pages?.ink) {
                            model.set(field.id, $0, group: $1)
                        }
                            .disabled(field.real == true && !model.real)
                            .help(field.real == true && !model.real ? "Видно лише на справжньому папері" : "")
                    }
                } header: {
                    Label(group.title, systemImage: group.icon).font(.headline)
                }
            }
        }
        .formStyle(.grouped)
    }
}
