import UIKit

/// One open text: the paper, its title and what went wrong.
final class ReaderController: UIViewController {
    private let url: URL
    private let paper = Paper()
    private var granted = false

    init(url: URL) {
        self.url = url
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        title = url.deletingPathExtension().lastPathComponent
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
        paper.coloured = { [weak self] in self?.view.backgroundColor = $0 }
        #if DEBUG
        paper.writes = ProcessInfo.processInfo.environment["SUVIY_WRITE"] != nil
        // The system's own text view, for tests to compare with.
        if ProcessInfo.processInfo.environment["SUVIY_WRITE"] == "system" {
            let plain = UITextView(frame: view.bounds.insetBy(dx: 40, dy: 120))
            plain.accessibilityIdentifier = "system"
            plain.font = .systemFont(ofSize: 26)
            plain.text = ProcessInfo.processInfo.environment["SUVIY_TEXT"]
            view.addSubview(plain)
            return
        }
        #endif
        paper.failed = { [weak self] in self?.show($0) }
        fetch()
    }

    /// Waits until the file is on the device: iCloud may keep only its name here.
    private func fetch() {
        granted = url.startAccessingSecurityScopedResource()
        let url = url
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            var problem: NSError?
            NSFileCoordinator().coordinate(readingItemAt: url, error: &problem) { _ in }
            DispatchQueue.main.async {
                if let problem { self?.show(problem.localizedDescription) } else { self?.paper.open(url) }
            }
        }
    }

    private func show(_ message: String) {
        let alert = UIAlertController(title: "Не вдалося відкрити", message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Гаразд", style: .default) { [weak self] _ in self?.close() })
        present(alert, animated: true)
    }

    @objc private func close() {
        paper.close()
        if granted { url.stopAccessingSecurityScopedResource() }
        granted = false
        dismiss(animated: true)
    }
}
