import UIKit

/// The open file. The system decides when and how to write it; the page gives the bytes.
final class TextDocument: UIDocument {
    weak var paper: Paper?
    /// Something the writer should know: where a copy went, why nothing was saved.
    var told: (String) -> Void = { _ in }
    private(set) var problem: String?
    /// The bytes last read or written, so the page is not read again after its own save.
    private var known: Data?
    private var writing: Data?
    private var pause: Timer?

    private struct NoText: LocalizedError {
        var errorDescription: String? { "Текст ще не прочитано" }
    }

    override func load(fromContents contents: Any, ofType typeName: String?) throws {
        let data = contents as? Data ?? Data()
        let again = known != nil && known != data
        known = data
        if again { paper?.reread(fileURL) }
    }

    override func contents(forType typeName: String) throws -> Any {
        guard let (data, changed) = paper?.contents() else { throw NoText() }
        writing = data
        if changed { told("Старе кодування цього файлу не має всіх твоїх знаків, тому файл тепер у UTF-8.") }
        return data
    }

    override func save(to url: URL, for operation: UIDocument.SaveOperation, completionHandler: ((Bool) -> Void)?) {
        problem = nil
        super.save(to: url, for: operation) { [weak self] saved in
            if saved, let self {
                known = writing
                paper?.written(url)
            }
            completionHandler?(saved)
        }
    }

    override func handleError(_ error: Error, userInteractionPermitted: Bool) {
        problem = error.localizedDescription
        super.handleError(error, userInteractionPermitted: userInteractionPermitted)
    }

    /// The text changed: the file follows once the hand rests, not only when the system decides.
    func changed() {
        updateChangeCount(.done)
        pause?.invalidate()
        pause = Timer.scheduledTimer(withTimeInterval: 1.5, repeats: false) { [weak self] _ in
            self?.autosave(completionHandler: nil)
        }
    }

    // MARK: Two versions of one text. None is ever dropped without a copy.

    /// Another program replaced the file while this page had something new.
    override func revert(toContentsOf url: URL, completionHandler: ((Bool) -> Void)? = nil) {
        if hasUnsavedChanges, let copy = keepMine() {
            told("Файл змінили деінде. Тут тепер та версія, а твоя лежить у «\(copy)».")
        }
        super.revert(toContentsOf: url, completionHandler: completionHandler)
    }

    override func accommodatePresentedItemDeletion(completionHandler: @escaping (Error?) -> Void) {
        DispatchQueue.main.async {
            if let copy = self.keepMine() { self.told("Файл видалили деінде. Його текст лежить у «\(copy)».") }
        }
        super.accommodatePresentedItemDeletion(completionHandler: completionHandler)
    }

    /// iCloud found versions from two devices and chose one: the others become copies.
    func settleConflict() {
        guard documentState.contains(.inConflict) else { return }
        var copies: [String] = []
        for version in NSFileVersion.unresolvedConflictVersionsOfItem(at: fileURL) ?? [] {
            guard let data = try? Data(contentsOf: version.url), let copy = keep(data) else { continue }
            copies.append(copy)
            version.isResolved = true
        }
        if !copies.isEmpty {
            told("Цей текст змінили на двох пристроях. Інша версія лежить у «\(copies.joined(separator: "», «"))».")
        }
    }

    /// Puts the page's text into Suviy's own folder; says where, or nil if there is nothing to keep.
    func keepMine() -> String? { (paper?.contents()?.0).flatMap(keep) }

    private func keep(_ data: Data) -> String? {
        let form = DateFormatter()
        form.locale = Locale(identifier: "en_US_POSIX")
        form.dateFormat = "yyyy-MM-dd HH.mm.ss"
        let base = "\(fileURL.deletingPathExtension().lastPathComponent) — копія \(form.string(from: Date()))"
        let folder = URL.documentsDirectory
        for number in 1...99 {
            let name = (number == 1 ? base : "\(base) \(number)") + ".txt"
            do {
                try data.write(to: folder.appendingPathComponent(name), options: .withoutOverwriting)
                return "Файли → Сувій → \(name)"
            } catch CocoaError.fileWriteFileExists { continue } catch { return nil }
        }
        return nil
    }
}

/// The text to come back to after the app was closed by the system.
enum Last {
    private static let file = "last-file", caret = "last-caret"

    static func remember(_ url: URL, caret at: Int) {
        guard let mark = try? url.bookmarkData() else { return }
        UserDefaults.standard.set(mark, forKey: file)
        UserDefaults.standard.set(at, forKey: caret)
    }
    static func forget() { UserDefaults.standard.removeObject(forKey: file) }
    static func find() -> (URL, Int)? {
        guard let mark = UserDefaults.standard.data(forKey: file) else { return nil }
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: mark, bookmarkDataIsStale: &stale) else { return nil }
        return (url, UserDefaults.standard.integer(forKey: caret))
    }
}
