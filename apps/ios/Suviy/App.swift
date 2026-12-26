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
        }
        #endif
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
        allowsDocumentCreation = false
        allowsPickingMultipleItems = false
    }

    func documentBrowser(_ controller: UIDocumentBrowserViewController, didPickDocumentsAt urls: [URL]) {
        if let url = urls.first { read(url) }
    }

    func read(_ url: URL) {
        let page = UINavigationController(rootViewController: ReaderController(url: url))
        page.modalPresentationStyle = .fullScreen
        if presentedViewController != nil {
            dismiss(animated: false) { self.present(page, animated: false) }
        } else {
            present(page, animated: view.window != nil)
        }
    }
}
