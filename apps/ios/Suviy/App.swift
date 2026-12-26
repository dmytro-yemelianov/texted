import UIKit
import UniformTypeIdentifiers

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let browser = Browser(forOpening: [.plainText])

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        window = UIWindow(windowScene: scene)
        window?.rootViewController = browser
        window?.makeKeyAndVisible()
        if let url = options.urlContexts.first?.url { browser.read(url) }
        #if DEBUG
        // Tests start with a text of their own.
        if let text = ProcessInfo.processInfo.environment["SUVIY_TEXT"] {
            let url = FileManager.default.temporaryDirectory.appendingPathComponent("Лист.txt")
            try? text.write(to: url, atomically: true, encoding: .utf8)
            browser.read(url)
            return
        }
        #endif
        if options.urlContexts.isEmpty, let (url, caret) = Last.find() { browser.read(url, caret: caret) }
    }

    func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
        if let url = contexts.first?.url { browser.read(url) }
    }
}

/// The system's file browser: this device, iCloud Drive and other places.
final class Browser: UIDocumentBrowserViewController, UIDocumentBrowserViewControllerDelegate {
    override func viewDidLoad() {
        super.viewDidLoad()
        delegate = self
        allowsDocumentCreation = true
        allowsPickingMultipleItems = false
    }

    func documentBrowser(_ controller: UIDocumentBrowserViewController, didPickDocumentsAt urls: [URL]) {
        if let url = urls.first { read(url) }
    }

    /// A new text starts empty; the browser asks for its name and place.
    func documentBrowser(
        _ controller: UIDocumentBrowserViewController,
        didRequestDocumentCreationWithHandler importHandler: @escaping (URL?, UIDocumentBrowserViewController.ImportMode) -> Void
    ) {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("Новий текст.txt")
        do {
            try Data().write(to: url)
            importHandler(url, .move)
        } catch { importHandler(nil, .none) }
    }

    func documentBrowser(
        _ controller: UIDocumentBrowserViewController, didImportDocumentAt source: URL, toDestinationURL url: URL
    ) { read(url) }

    func documentBrowser(
        _ controller: UIDocumentBrowserViewController, failedToImportDocumentAt url: URL, error: Error?
    ) {
        let alert = UIAlertController(
            title: "Не вдалося створити", message: error?.localizedDescription, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Гаразд", style: .default))
        present(alert, animated: true)
    }

    func read(_ url: URL, caret: Int = 0) {
        let page = UINavigationController(rootViewController: ReaderController(url: url, caret: caret))
        page.modalPresentationStyle = .fullScreen
        if presentedViewController != nil {
            dismiss(animated: false) { self.present(page, animated: false) }
        } else {
            present(page, animated: view.window != nil)
        }
    }
}
