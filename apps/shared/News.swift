import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// Something that happened, said at the foot of the window.
struct News: Equatable {
    let text: String
    var agent = false
    var wrong = false
}

/// What just happened. A change by an agent can be taken back right here.
struct Foot: View {
    let news: News?
    let undo: () -> Void
    var body: some View {
        Group {
            if let news {
                HStack(spacing: 10) {
                    if news.wrong { Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange) }
                    Text(news.text).lineLimit(3).textSelection(.enabled)
                    if news.agent { Button("Скасувати") { undo() } }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 9)
                .background(.regularMaterial, in: .rect(cornerRadius: 10))
                .padding(16)
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: news)
    }
}

/// The desk speaks to agents, in English; here is what a person is likely to meet. `more` is
/// what only one of the apps says.
func explained(_ error: Error, _ more: [String: String] = [:]) -> String {
    let error = error.localizedDescription
    let known = [
        "is there already": "Файл із такою назвою вже є",
        "is open": "Інше вікно цього застосунку вже відкрите. Агенти працюють із ним, а не з цим",
        "from a newer version": "Файл створено в новішій версії застосунку",
        "not a document": "Це не документ цього застосунку або він пошкоджений",
        "from another program": "Це документ іншого застосунку",
        "No such file": "Файлу немає на місці",
        "Permission denied": "Немає дозволу на цю теку чи файл",
        "No space left": "На диску немає місця",
    ].merging(more) { $1 }
    return known.first { error.contains($0.key) }?.value ?? "Не вийшло: \(error)"
}
@MainActor
func ask(for type: UTType, name: String) -> URL? {
    let panel = NSSavePanel()
    panel.allowedContentTypes = [type]
    panel.nameFieldStringValue = name
    return panel.runModal() == .OK ? panel.url : nil
}
/// Whether a document with changes may be left.
@MainActor
func askToLeave(_ name: String, save: () -> Bool) -> Bool {
    let alert = NSAlert()
    alert.messageText = "Зберегти зміни в «\(name)»?"
    alert.addButton(withTitle: "Зберегти")
    alert.addButton(withTitle: "Скасувати")
    alert.addButton(withTitle: "Не зберігати")
    switch alert.runModal() {
    case .alertFirstButtonReturn: return save()
    case .alertThirdButtonReturn: return true
    default: return false
    }
}
@MainActor
func copyCommand(door: String, name: String) {
    let door = Bundle.main.bundleURL.appending(path: "Contents/MacOS/\(door)").path
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString("claude mcp add \(name) -- '\(door)'", forType: .string)
}
