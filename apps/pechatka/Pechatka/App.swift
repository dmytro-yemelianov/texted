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
/// Samples to begin with, as pictures.
struct Samples: View {
    let model: Model
    var body: some View {
        Tiles(least: 116) {
            ForEach(model.panels.design.templates) { template in
                Tile(title: template.title, image: model.tiles["template"]?[template.id]) { model.template(template.id) }
            }
        }
    }
}
/// The three sides of the stamp, each as it is now.
struct Sides: View {
    let model: Model
    var body: some View {
        HStack(spacing: 14) {
            ForEach(Side.allCases, id: \.self) { side in
                let chosen = model.side == side
                Button { model.side = side } label: {
                    VStack(spacing: 4) {
                        ZStack {
                            Color.white
                            if let image = model.sides[side] {
                                Image(decorative: image, scale: 2).resizable().aspectRatio(contentMode: .fit)
                            } else {
                                Image(systemName: side.icon).foregroundStyle(.gray)
                            }
                        }
                        .frame(width: 104, height: 72)
                        .clipShape(.rect(cornerRadius: 7))
                        .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(chosen ? Color.accentColor : .gray.opacity(0.35), lineWidth: chosen ? 2.5 : 1) }
                        Text(side.title).font(.callout).fontWeight(chosen ? .semibold : .regular)
                            .foregroundStyle(chosen ? .primary : .secondary)
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(side.title)
                .accessibilityAddTraits(chosen ? .isSelected : [])
            }
        }
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity)
        .background(.bar)
    }
}
struct Main: View {
    @Bindable var model: Model
    @State private var panel = true
    @State private var adding = false
    @State private var sampling = false

    var body: some View {
        HSplitView {
            list.frame(minWidth: 190, idealWidth: 230, maxWidth: 340)
            VStack(spacing: 0) {
                Sides(model: model)
                Divider()
                if model.side == .rubber { Rubber(model: model) } else { Board(model: model) }
            }
                .frame(minWidth: 380, maxWidth: .infinity, maxHeight: .infinity)
                .overlay {
                    if model.parts.isEmpty {
                        VStack(spacing: 14) {
                            Text("Почни зі зразка або додай першу частину").font(.headline)
                            Samples(model: model).frame(maxWidth: 540)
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
            ToolbarItemGroup {
                Button("Зразки", systemImage: "square.grid.2x2") { sampling = true }
                    .help("Почати зі зразка")
                    .popover(isPresented: $sampling, arrowEdge: .bottom) {
                        // What is there is not lost: one undo brings it back.
                        Samples(model: model).frame(width: 400).padding(14)
                            .onChange(of: model.design["title"] as? String) { sampling = false }
                    }
                Button("Додати частину", systemImage: "plus") { adding = true }
                    .help("Додати частину поверх вибраної")
                    .popover(isPresented: $adding, arrowEdge: .bottom) {
                        Tiles(least: 92) {
                            ForEach(model.panels.design.kinds) { kind in
                                Tile(title: kind.title, image: model.tiles["kind"]?[kind.id], icon: kind.icon) {
                                    adding = false
                                    model.add(kind)
                                }
                            }
                        }
                        .frame(width: 420).padding(14)
                    }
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
                let title = part.label.isEmpty ? model.kind(part.kind)?.title ?? "" : part.label
                VStack(spacing: 3) {
                    if let image = model.tiles["part"]?[part.id] {
                        Image(decorative: image, scale: 2).resizable().aspectRatio(contentMode: .fit).frame(height: 54)
                            .clipShape(.rect(cornerRadius: 5))
                    }
                    Text(title).font(.caption).lineLimit(1)
                }
                .frame(maxWidth: .infinity).padding(.vertical, 2)
                .help(model.kind(part.kind)?.title ?? "")
                .accessibilityElement().accessibilityLabel(title)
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
