import SwiftUI

/// Settings of the chosen block, and of the whole blank, built from what the module says.
struct Panel: View {
    let model: Model

    private struct Group: Identifiable {
        let id: String
        var fields: [Field]
    }
    private func groups(_ fields: [Field]) -> [Group] {
        var all: [Group] = []
        for field in fields {
            if let at = all.firstIndex(where: { $0.id == field.group }) {
                all[at].fields.append(field)
            } else {
                all.append(Group(id: field.group, fields: [field]))
            }
        }
        return all
    }
    private static let icons = [
        "Напис": "textformat", "Місце": "rectangle.split.3x1", "Як заповнити": "pencil.and.list.clipboard",
        "Аркуш": "doc", "Друк": "printer", "Як писати": "pencil.line",
    ]
    var body: some View {
        Form {
            if let block = model.block {
                let fields = model.panels.block.filter { $0.for?.contains(block.kind) ?? true }
                Section {
                    Label(model.kind(block.kind)?.title ?? "", systemImage: model.kind(block.kind)?.icon ?? "square").font(.headline)
                    Ident(model: model, block: block)
                }
                ForEach(groups(fields)) { group in
                    section(group) { field in
                        Setting(field: field, value: block.all[field.id], whole: model.form[field.id] as? Double) {
                            model.change(block.id, field.id, $0, group: $1)
                        }
                    }
                }
                .id(block.id)
            } else {
                ForEach(groups(model.panels.form)) { group in
                    section(group) { field in
                        Setting(field: field, value: model.form[field.id], ink: [40, 58, 150]) {
                            model.set(field.id, $0, group: $1)
                        }
                    }
                }
            }
        }
        .formStyle(.grouped)
    }
    private func section(_ group: Group, @ViewBuilder _ row: @escaping (Field) -> some View) -> some View {
        Section {
            ForEach(group.fields) { row($0) }
        } header: {
            Label(group.id, systemImage: Self.icons[group.id] ?? "slider.horizontal.3").font(.headline)
        }
    }
}
/// The name of a block, which its field in the PDF has too. It is taken when it is whole.
private struct Ident: View {
    let model: Model
    let block: Block
    @State private var text = ""
    @FocusState private var typing: Bool

    var body: some View {
        TextField(text: $text) {
            Label { Text("Назва поля") } icon: { Image(systemName: "tag").foregroundStyle(.tint).frame(width: 20) }
        }
        .help("За нею поле знаходять агенти й програми: латинські літери, цифри, _ і -")
        .focused($typing)
        .onAppear { text = block.id }
        .onChange(of: block.id) { text = block.id }
        .onSubmit(rename)
        .onChange(of: typing) { if !typing { rename() } }
    }
    private func rename() {
        if text != block.id, !model.rename(block.id, text) { text = block.id }
    }
}
