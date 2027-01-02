import SwiftUI

final class Delegate: NSObject, NSApplicationDelegate {
    static weak var model: Model?
    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }
    /// Nothing is asked: the stamp comes back at the next start as it is.
    func applicationWillTerminate(_: Notification) { MainActor.assumeIsolated { Self.model?.keep() } }
}

@main
struct PechatkaApp: App {
    @NSApplicationDelegateAdaptor(Delegate.self) private var delegate
    @State private var model = Model()

    var body: some Scene {
        Window("Печатка", id: "main") {
            Main(model: model)
                .frame(minWidth: 900, minHeight: 540)
                .onAppear { Delegate.model = model }
                .onOpenURL { model.open($0) }
        }
        .defaultSize(width: 1240, height: 820)
        .defaultLaunchBehavior(.presented)
        .restorationBehavior(.disabled)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Нова") { model.begin() }.keyboardShortcut("n")
                Menu("Нова із зразка") { Templates(model: model) }
                Button("Відкрити…") { model.open() }.keyboardShortcut("o")
            }
            CommandGroup(replacing: .saveItem) {
                Button("Зберегти") { model.save() }.keyboardShortcut("s")
                Button("Зберегти як…") { model.save(elsewhere: true) }.keyboardShortcut("s", modifiers: [.command, .shift])
                Divider()
                Menu("Експортувати") { Exports(model: model) }
            }
            CommandGroup(replacing: .undoRedo) {
                Button("Скасувати") { model.undo() }.keyboardShortcut("z")
                Button("Повторити") { model.redo() }.keyboardShortcut("z", modifiers: [.command, .shift])
            }
            CommandGroup(after: .pasteboard) {
                Button("Скопіювати відбиток") { model.copyPrint() }.keyboardShortcut("c", modifiers: [.command, .shift])
            }
            CommandGroup(before: .toolbar) {
                ForEach(Array(Side.allCases.enumerated()), id: \.element) { at, side in
                    Button(side.title) { model.side = side }.keyboardShortcut(KeyEquivalent(Character("\(at + 1)")))
                }
                Divider()
            }
            // These are never dimmed: that comes late, and swallows a quick key.
            CommandMenu("Частина") {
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
        Button("Відбиток на папері…") { model.exportPrint(clear: false) }
        Button("Лише чорнило, без паперу…") { model.exportPrint(clear: true) }
        Button("Кілька різних відбитків…") { model.exportMany() }
        Divider()
        Button("Макет, SVG…") { model.exportDrawing(mirror: false) }
        Button("Для виготовлення, дзеркально, SVG…") { model.exportDrawing(mirror: true) }
    }
}
struct Templates: View {
    let model: Model
    var body: some View {
        ForEach(model.panels.design.templates) { template in
            Button(template.title) { model.template(template.id) }
        }
    }
}
struct Kinds: View {
    let model: Model
    var body: some View {
        ForEach(model.panels.design.kinds) { kind in
            Button(kind.id == "picture" ? kind.title + "…" : kind.title, systemImage: kind.icon) { model.add(kind) }
        }
    }
}
struct Main: View {
    @Bindable var model: Model
    @State private var panel = true

    var body: some View {
        HSplitView {
            list.frame(minWidth: 190, idealWidth: 230, maxWidth: 340)
            Board(model: model)
                .frame(minWidth: 320, maxWidth: .infinity, maxHeight: .infinity)
                .overlay {
                    if model.parts.isEmpty {
                        VStack(spacing: 14) {
                            Text("Почни зі зразка або додай першу частину").font(.headline)
                            LazyVGrid(columns: [GridItem(.adaptive(minimum: 170))]) { Templates(model: model) }.frame(maxWidth: 540)
                        }
                        .padding(24)
                        .background(.regularMaterial, in: .rect(cornerRadius: 12))
                        .padding()
                    }
                }
                .overlay(alignment: .bottom) { Foot(news: model.news) { model.undo() } }
        }
        .inspector(isPresented: $panel) {
            Panel(model: model).inspectorColumnWidth(min: 280, ideal: 310, max: 400)
        }
        .navigationTitle(model.name)
        .navigationSubtitle(model.saved ? "" : "не збережено")
        .toolbar {
            ToolbarItem(placement: .principal) {
                Picker("Вигляд", selection: $model.side) {
                    ForEach(Side.allCases, id: \.self) { Label($0.title, systemImage: $0.icon).tag($0) }
                }
                .pickerStyle(.segmented).labelStyle(.titleAndIcon)
            }
            ToolbarItemGroup {
                Menu("Додати частину", systemImage: "plus") { Kinds(model: model) }
                    .help("Додати частину поверх вибраної")
                Button("Інший відбиток", systemImage: "dice") { model.again() }
                    .help("Притиснути ще раз: кожен відбиток трохи інший")
                Menu("Експортувати", systemImage: "square.and.arrow.up") { Exports(model: model) }
                Button("Налаштування", systemImage: "sidebar.trailing") { panel.toggle() }
            }
        }
    }
    private var list: some View {
        List(selection: $model.chosen) {
            ForEach(model.parts) { part in
                let kind = model.kind(part.kind)
                Label {
                    Text(part.label.isEmpty ? kind?.title ?? "" : part.label)
                        .lineLimit(1)
                        .foregroundStyle(part.label.isEmpty ? .secondary : .primary)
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
        // Settings of a part are seen beside the drawing.
        .onChange(of: model.chosen) { if !model.chosen.isEmpty { model.side = .design } }
    }
}
