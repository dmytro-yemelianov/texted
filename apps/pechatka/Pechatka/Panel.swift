import SwiftUI

/// Beside the drawing, settings of the chosen part or of the stamp; beside the print and the
/// rubber, those of rubber, ink, hand and paper. All are built from what the modules say.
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
        "Форма": "square.on.circle", "Напис": "textformat", "Знак": "star", "Лінія": "lineweight",
        "Місце": "move.3d", "Дата": "calendar", "Номер": "number", "Набір": "square.grid.3x1.below.line.grid.1x2", "Гума": "square.stack.3d.up", "Чорнило": "drop", "Рука": "hand.raised", "Папір": "doc",
    ]
    var body: some View {
        Form {
            if model.side != .design {
                Section {
                    Tiles {
                        ForEach(model.panels.print.presets) { preset in
                            Tile(title: preset.title, image: model.tiles["preset"]?[preset.id]) { model.preset(preset.id) }
                        }
                    }
                } header: { Label("Готові відбитки", systemImage: "wand.and.stars").font(.headline) }
                ForEach(groups(model.panels.print.print)) { group in
                    section(group) { field in
                        Setting(field: field, value: model.print[field.id], ink: model.ink, pictures: model.tiles[field.id] ?? [:]) {
                            model.set("print_set", field.id, $0, group: $1)
                        }
                    }
                }
            } else if let part = model.part {
                let kind = model.kind(part.kind)
                let fields = model.panels.design.part.filter { $0.for?.contains(part.kind) ?? true }
                Section { Label(kind?.title ?? "", systemImage: kind?.icon ?? "square").font(.headline) }
                ForEach(groups(fields)) { group in
                    section(group) { field in
                        Setting(field: field, value: part.all[field.id], pictures: model.tiles[field.id] ?? [:]) {
                            model.change(part.id, [field.id: $0], group: $1)
                        }
                    }
                }
                .id(part.id)
            } else {
                ForEach(groups(model.panels.design.design)) { group in
                    section(group) { field in
                        Setting(field: field, value: model.design[field.id], pictures: model.tiles[field.id] ?? [:]) {
                            model.set("design_set", field.id, $0, group: $1)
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
