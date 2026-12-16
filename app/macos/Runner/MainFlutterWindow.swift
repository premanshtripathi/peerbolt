// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow, NSWindowDelegate, NSDraggingDestination {
  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)
    PeerBoltPlugin.register(with: flutterViewController.registrar(forPlugin: "PeerBoltPlugin"))

    // Enable native macOS drag-and-drop (#31) and close-to-tray delegate (#35)
    self.registerForDraggedTypes([.fileURL])
    self.delegate = self

    super.awakeFromNib()
  }

  func windowShouldClose(_ sender: NSWindow) -> Bool {
    if PeerBoltPlugin.isMinimizeToTrayEnabled {
      sender.orderOut(nil)
      return false
    }
    return true
  }

  func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    let hasFiles = sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
    if hasFiles {
      PeerBoltPlugin.emitDragState(true)
      return .copy
    }
    return []
  }

  func draggingExited(_ sender: NSDraggingInfo?) {
    PeerBoltPlugin.emitDragState(false)
  }

  func draggingEnded(_ sender: NSDraggingInfo) {
    PeerBoltPlugin.emitDragState(false)
  }

  func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    PeerBoltPlugin.emitDragState(false)
    guard let urls = sender.draggingPasteboard.readObjects(
      forClasses: [NSURL.self],
      options: [.urlReadingFileURLsOnly: true]
    ) as? [URL] else {
      return false
    }
    let paths = urls.map { $0.path }.filter { !$0.isEmpty }
    if paths.isEmpty { return false }
    PeerBoltPlugin.emitSharedPaths(paths)
    return true
  }
}
