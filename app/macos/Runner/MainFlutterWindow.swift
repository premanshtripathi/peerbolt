import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow, NSWindowDelegate {
  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)
    SecureSharePlugin.register(with: flutterViewController.registrar(forPlugin: "SecureSharePlugin"))

    // Enable native macOS drag-and-drop (#31) and close-to-tray delegate (#35)
    self.registerForDraggedTypes([.fileURL])
    self.delegate = self

    super.awakeFromNib()
  }

  func windowShouldClose(_ sender: NSWindow) -> Bool {
    if SecureSharePlugin.isMinimizeToTrayEnabled {
      sender.orderOut(nil)
      return false
    }
    return true
  }

  override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    let hasFiles = sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
    if hasFiles {
      SecureSharePlugin.emitDragState(true)
      return .copy
    }
    return []
  }

  override func draggingExited(_ sender: NSDraggingInfo?) {
    SecureSharePlugin.emitDragState(false)
  }

  override func draggingEnded(_ sender: NSDraggingInfo) {
    SecureSharePlugin.emitDragState(false)
  }

  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    SecureSharePlugin.emitDragState(false)
    guard let urls = sender.draggingPasteboard.readObjects(
      forClasses: [NSURL.self],
      options: [.urlReadingFileURLsOnly: true]
    ) as? [URL] else {
      return false
    }
    let paths = urls.map { $0.path }.filter { !$0.isEmpty }
    if paths.isEmpty { return false }
    SecureSharePlugin.emitSharedPaths(paths)
    return true
  }
}
