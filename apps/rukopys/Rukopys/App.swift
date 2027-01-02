import SwiftUI

final class Delegate: NSObject, NSApplicationDelegate {
    static weak var model: Model?
    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }
    /// Nothing is asked: the document comes back at the next start as it is.
    func applicationWillTerminate(_: Notification) { MainActor.assumeIsolated { Self.model?.keep() } }
}

@main
struct RukopysApp: App {
    @NSApplicationDelegateAdaptor(Delegate.self) private var delegate
    @State private var model = Model()

    var body: some Scene {
        Window("Рукопис", id: "main") {
            Main(model: model)
                .frame(minWidth: 860, minHeight: 520)
                .onAppear { Delegate.model = model }
                .onOpenURL { model.open($0) }
        }
        .defaultSize(width: 1280, height: 860)
        // There is one window, and the document comes back by itself: nothing else is restored.
        .defaultLaunchBehavior(.presented)
        .restorationBehavior(.disabled)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Новий") { model.begin() }.keyboardShortcut("n")
                Button("Відкрити…") { model.open() }.keyboardShortcut("o")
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
            // The desk keeps the only history there is, with what agents did in it.
            CommandGroup(replacing: .undoRedo) {
                Button("Скасувати") { model.undo() }.keyboardShortcut("z")
                Button("Повторити") { model.redo() }.keyboardShortcut("z", modifiers: [.command, .shift])
            }
            CommandMenu("Позначки") { Marks(model: model) }
            CommandMenu("Агент") {
                Button("Скопіювати команду для Claude Code") { model.copyDoor() }
            }
        }
    }
}
struct Exports: View {
    let model: Model
    var body: some View {
        Button("PDF із чіткими лініями…") { model.export(.pdf) }
        Button("PDF зі справжнім чорнилом…") { model.export(.realPDF) }
        Button("Зображення JPEG…") { model.export(.picture) }
        Button("SVG…") { model.export(.svg) }
    }
}
struct Marks: View {
    let model: Model
    var body: some View {
        ForEach(model.panels.text.styles) { style in
            Button(style.title) { model.mark(style) }
        }
    }
}
struct Main: View {
    @Bindable var model: Model
    @State private var panel = true

    var body: some View {
        HSplitView {
            TextEditor(text: Binding(get: { model.text }, set: { model.type($0) }), selection: $model.selection)
                .font(.system(size: 15))
                .lineSpacing(4)
                .scrollContentBackground(.hidden)
                .padding(12)
                .overlay(alignment: .topLeading) {
                    if model.text.isEmpty {
                        Text("Пиши тут, а на аркуші з’явиться рукопис")
                            .font(.system(size: 15))
                            .foregroundStyle(.secondary)
                            .padding(.init(top: 12, leading: 17, bottom: 0, trailing: 0))
                            .allowsHitTesting(false)
                    }
                }
                .background(Color(nsColor: .textBackgroundColor))
                .frame(minWidth: 220, idealWidth: 320, maxWidth: 440)
            Sheets(model: model)
                .frame(minWidth: 320, maxWidth: .infinity, maxHeight: .infinity)
                .overlay(alignment: .bottom) { Foot(model: model) }
        }
        .inspector(isPresented: $panel) {
            Panel(model: model).inspectorColumnWidth(min: 270, ideal: 300, max: 380)
        }
        .navigationTitle(model.name)
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItemGroup {
                Menu("Позначки", systemImage: "pencil.line") { Marks(model: model) }
                    .help("Підкреслити, закреслити або обвести виділені слова")
                Menu {
                    Picker("Швидкість", selection: $model.pace) {
                        Text("Як людина").tag(1.0)
                        Text("У 5 разів швидше").tag(5.0)
                        Text("У 20 разів швидше").tag(20.0)
                    }
                    .pickerStyle(.inline)
                } label: {
                    Label(model.playing == nil ? "Писати" : "Зупинити", systemImage: model.playing == nil ? "play.fill" : "stop.fill")
                        .accessibilityLabel(model.playing == nil ? "Писати" : "Зупинити")
                } primaryAction: {
                    model.playing == nil ? model.play() : model.stop()
                }
                .help("Показати, як перо пише текст")
                Toggle("Справжній папір", systemImage: "drop.fill", isOn: $model.real)
                    .help("Справжнє чорнило й папір або лише лінії")
                Menu("Експортувати", systemImage: "square.and.arrow.up") { Exports(model: model) }
                Button("Налаштування", systemImage: "sidebar.trailing") { panel.toggle() }
            }
        }
    }
    private var subtitle: String {
        let count = model.pages?.pages.count ?? 1
        let form = switch (count % 10, count % 100) {
        case (_, 11...14): "аркушів"
        case (1, _): "аркуш"
        case (2...4, _): "аркуші"
        default: "аркушів"
        }
        return "\(count) \(form)" + (model.saved ? "" : ", не збережено")
    }
}
/// What just happened. A change by an agent can be taken back right here.
struct Foot: View {
    let model: Model
    var body: some View {
        Group {
            if let news = model.news {
                HStack(spacing: 10) {
                    if news.wrong { Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange) }
                    Text(news.text).lineLimit(3).textSelection(.enabled)
                    if news.agent { Button("Скасувати") { model.undo() } }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 9)
                .background(.regularMaterial, in: .rect(cornerRadius: 10))
                .padding(16)
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: model.news)
    }
}
