import SwiftUI

final class Delegate: NSObject, NSApplicationDelegate {
    static weak var model: Model?
    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }
    /// Nothing is asked: the blank comes back at the next start as it is.
    func applicationWillTerminate(_: Notification) { MainActor.assumeIsolated { Self.model?.keep() } }
}

@main
struct BlankApp: App {
    @NSApplicationDelegateAdaptor(Delegate.self) private var delegate
    @State private var model = Model()

    var body: some Scene {
        Window("Бланк", id: "main") {
            Main(model: model)
                .frame(minWidth: 900, minHeight: 540)
                .onAppear { Delegate.model = model }
                .onOpenURL { model.open($0) }
        }
        .defaultSize(width: 1280, height: 880)
        .defaultLaunchBehavior(.presented)
        .restorationBehavior(.disabled)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Новий") { model.begin() }.keyboardShortcut("n")
                Menu("Новий із зразка") { Templates(model: model) }
                Button("Відкрити…") { model.open() }.keyboardShortcut("o")
                Divider()
                Button("Заповнити бланк…") { model.filling = true }.keyboardShortcut("b", modifiers: [.command, .shift])
            }
            CommandGroup(replacing: .saveItem) {
                Button("Зберегти") { model.save() }.keyboardShortcut("s")
                Button("Зберегти як…") { model.save(elsewhere: true) }.keyboardShortcut("s", modifiers: [.command, .shift])
                Divider()
                Menu("Експортувати") { Exports(model: model) }
            }
            CommandGroup(replacing: .printItem) {
                Button("Друкувати…") { model.print() }.keyboardShortcut("p")
            }
            CommandGroup(replacing: .undoRedo) {
                Button("Скасувати") { model.undo() }.keyboardShortcut("z")
                Button("Повторити") { model.redo() }.keyboardShortcut("z", modifiers: [.command, .shift])
            }
            // These are never dimmed: that comes late, and swallows a quick key.
            CommandMenu("Блок") {
                Menu("Додати") { Kinds(model: model) }
                Button("Дублювати") { model.double() }.keyboardShortcut("d")
                Button("Прибрати") { model.remove() }.keyboardShortcut(.delete)
            }
            CommandMenu("Агент") {
                Button("Скопіювати команду для Claude Code") { model.copyDoor() }
            }
        }
    }
}
struct Exports: View {
    let model: Model
    var body: some View {
        Button("PDF для заповнення…") { model.export(print: false) }
        Button("PDF для друку…") { model.export(print: true) }
    }
}
struct Templates: View {
    let model: Model
    var body: some View {
        ForEach(model.panels.templates) { template in
            Button(template.title) { model.template(template.id) }
        }
    }
}
struct Kinds: View {
    let model: Model
    var body: some View {
        ForEach(model.panels.kinds) { kind in
            Button(kind.title, systemImage: kind.icon) { model.add(kind) }
        }
    }
}
struct Main: View {
    @Bindable var model: Model
    @State private var panel = true

    var body: some View {
        HSplitView {
            list.frame(minWidth: 200, idealWidth: 250, maxWidth: 360)
            Sheets(model: model)
                .frame(minWidth: 320, maxWidth: .infinity, maxHeight: .infinity)
                .overlay {
                    if model.blocks.isEmpty {
                        VStack(spacing: 14) {
                            Text("Почни зі зразка або додай перший блок").font(.headline)
                            HStack { Templates(model: model) }
                        }
                        .padding(24)
                        .background(.regularMaterial, in: .rect(cornerRadius: 12))
                    }
                }
                .overlay(alignment: .bottom) { Foot(news: model.news) { model.undo() } }
        }
        .inspector(isPresented: $panel) {
            Panel(model: model).inspectorColumnWidth(min: 280, ideal: 310, max: 400)
        }
        .sheet(isPresented: $model.filling) { Filling(desk: model.desk, hands: model.hands) }
        .navigationTitle(model.name)
        .navigationSubtitle(model.saved ? "" : "не збережено")
        .toolbar {
            ToolbarItemGroup {
                Menu("Додати блок", systemImage: "plus") { Kinds(model: model) }
                    .help("Додати блок після вибраного")
                Toggle("Зони", systemImage: "rectangle.dashed", isOn: $model.zones)
                    .help("Показати, де можна писати")
                Button("Заповнити", systemImage: "pencil.and.scribble") { model.filling = true }
                    .help("Заповнити PDF-бланк від руки")
                Menu("Експортувати", systemImage: "square.and.arrow.up") { Exports(model: model) }
                Button("Налаштування", systemImage: "sidebar.trailing") { panel.toggle() }
            }
        }
    }
    private var list: some View {
        List(selection: $model.chosen) {
            ForEach(model.blocks) { block in
                let kind = model.kind(block.kind)
                Label {
                    Text(block.label.isEmpty ? kind?.title ?? "" : block.label)
                        .lineLimit(1)
                        .foregroundStyle(block.label.isEmpty ? .secondary : .primary)
                } icon: { Image(systemName: kind?.icon ?? "square") }
                    .help(kind?.title ?? "")
            }
            .onMove { model.move($0, $1) }
        }
        .onDeleteCommand { model.remove() }
        .contextMenu(forSelectionType: String.self) { ids in
            Button("Дублювати") {
                model.chosen = ids
                model.double()
            }
            Button("Прибрати") {
                model.chosen = ids
                model.remove()
            }
        }
    }
}
