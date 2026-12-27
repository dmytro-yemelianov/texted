import UIKit

/// One open text: the paper, its title and what went wrong.
final class ReaderController: UIViewController {
    private let document: TextDocument
    private let paper = Paper()
    private var granted = false
    private let caret: Int
    private var url: URL { document.fileURL }

    init(url: URL, caret: Int = 0) {
        document = TextDocument(fileURL: url)
        self.caret = caret
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        name()
        navigationItem.leftBarButtonItem = UIBarButtonItem(
            title: "Файли", style: .plain, target: self, action: #selector(close))
        paper.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(paper)
        NSLayoutConstraint.activate([
            paper.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            paper.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            paper.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            paper.trailingAnchor.constraint(equalTo: view.trailingAnchor),
        ])
        #if DEBUG
        // The system's own text view, for tests to compare with.
        if ProcessInfo.processInfo.environment["SUVIY_WRITE"] == "system" {
            let plain = UITextView(frame: view.bounds.insetBy(dx: 40, dy: 120))
            plain.accessibilityIdentifier = "system"
            plain.font = .systemFont(ofSize: 26)
            plain.text = ProcessInfo.processInfo.environment["SUVIY_TEXT"]
            view.addSubview(plain)
            return
        }
        // Writes the file as another program would, for tests.
        if let other = ProcessInfo.processInfo.environment["SUVIY_OTHER"] {
            toolbarItems = [UIBarButtonItem(title: "Інша програма", primaryAction: UIAction(title: "Інша програма") { [url] _ in
                DispatchQueue.global().async {
                    NSFileCoordinator().coordinate(writingItemAt: url, options: .forReplacing, error: nil) {
                        try? Data(other.utf8).write(to: $0)
                    }
                }
            })]
            navigationController?.isToolbarHidden = false
        }
        #endif
        paper.coloured = { [weak self] in self?.view.backgroundColor = $0 }
        paper.failed = { [weak self] in self?.fail($0) }
        paper.changed = { [weak self] in self?.document.changed() }
        paper.writing = { [weak self] writing in
            guard let self else { return }
            guard writing else { return navigationItem.rightBarButtonItems = [look] }
            // Back to the text: the choice is made.
            if let look = presentedViewController as? Look, !look.isBeingDismissed, look.modalPresentationStyle == .pageSheet {
                look.dismiss(animated: true)
            }
            let rest = UIBarButtonItem(title: "Готово", style: .done, target: self, action: #selector(rest))
            // The row above the keyboard has them on iPhone.
            guard traitCollection.userInterfaceIdiom != .phone else {
                return navigationItem.rightBarButtonItems = [rest]
            }
            let styles = UIBarButtonItem(image: UIImage(systemName: "pencil.and.outline"), menu: paper.styles())
            styles.accessibilityLabel = "Від руки"
            navigationItem.rightBarButtonItems = [rest, styles, look]
        }
        paper.asksForLook = { [weak self] in self?.chooseLook() }
        navigationItem.rightBarButtonItems = [look]
        document.paper = paper
        document.told = { [weak self] in self?.tell($0) }
        let center = NotificationCenter.default
        center.addObserver(
            self, selector: #selector(documentMoved), name: UIDocument.stateChangedNotification, object: document)
        center.addObserver(self, selector: #selector(remember), name: UIScene.willDeactivateNotification, object: nil)
        // The page also reads the file itself, so the permission lasts as long as the page.
        granted = url.startAccessingSecurityScopedResource()
        document.open { [weak self] opened in
            guard let self else { return }
            guard opened else { return fail(document.problem ?? "Файл не читається.") }
            paper.writes = !document.documentState.contains(.editingDisabled)
                && FileManager.default.isWritableFile(atPath: url.path)
            paper.open(url, caret: caret)
            remember()
        }
    }

    private lazy var look: UIBarButtonItem = {
        let look = UIBarButtonItem(image: Look.picture, style: .plain, target: self, action: #selector(chooseLook))
        look.accessibilityLabel = Look.name
        return look
    }()

    @objc private func chooseLook() {
        guard paper.reader != nil, presentedViewController == nil else { return }
        let phone = traitCollection.userInterfaceIdiom == .phone
        let sheet = Look(paper: paper, from: look)
        if phone { rest() }
        present(sheet, animated: true)
    }

    private func name() { title = url.deletingPathExtension().lastPathComponent }

    @objc private func documentMoved() {
        name()
        navigationItem.prompt = document.documentState.contains(.savingError) ? "Не збережено" : nil
        document.settleConflict()
    }

    @objc private func remember() { Last.remember(url, caret: paper.caret) }

    @objc private func rest() { _ = paper.resignFirstResponder() }

    private func tell(_ message: String) {
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Гаразд", style: .default))
        show(alert)
    }

    private func fail(_ message: String) {
        let alert = UIAlertController(title: "Не вдалося відкрити", message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Гаразд", style: .default) { [weak self] _ in self?.leave() })
        show(alert)
    }

    /// One message may still be on the screen when the next one comes.
    private func show(_ alert: UIAlertController) {
        var top: UIViewController = self
        while let next = top.presentedViewController { top = next }
        top.present(alert, animated: true)
    }

    /// Leaves only when the text is in its file, or in a copy.
    @objc private func close() {
        rest()
        guard !document.documentState.contains(.closed) else { return leave() }
        document.close { [weak self] saved in
            guard let self else { return }
            if saved { return leave() }
            let alert = UIAlertController(
                title: "Не вдалося зберегти", message: document.problem, preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: "Спробувати ще", style: .default) { _ in self.close() })
            alert.addAction(UIAlertAction(title: "Зберегти копію", style: .default) { _ in
                if self.document.keepMine() != nil { self.leave() } else { self.close() }
            })
            alert.addAction(UIAlertAction(title: "Лишитися", style: .cancel))
            show(alert)
        }
    }

    private func leave() {
        Last.forget()
        NotificationCenter.default.removeObserver(self)
        paper.close()
        if granted { url.stopAccessingSecurityScopedResource() }
        granted = false
        dismiss(animated: true)
    }
}
