// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//
//  PeerBoltPlugin.swift (macOS)
//  PeerBolt Native Platform Plugin for macOS (§4.2, §5.1, §8.1, §8.4).
//

import FlutterMacOS
import AppKit
import Darwin
import Network
import CryptoKit
import Security
import ServiceManagement
import UserNotifications

public class PeerBoltPlugin: NSObject, FlutterPlugin, UNUserNotificationCenterDelegate {
    private var channel: FlutterMethodChannel?
    private var nwBrowser: NWBrowser?
    private var nwListener: NWListener?
    private var activeBridge: SwiftLoopbackBridge?
    private var transferActivity: NSObjectProtocol?
    private var activeSecurityScopedUrl: URL?
    private var activeSecurityScopedAccessGranted = false
    private var cachedWrappingKey: SymmetricKey?
    private var statusItem: NSStatusItem?
    private var statusMenuItem: NSMenuItem?
    private var clipboardSubmenu: NSMenu?
    private var trayClipboardPeers: [(id: String, name: String)] = []
    private var notifAuthRequested = false
    private static var minimizeToTrayEnabled = false
    private static var forceQuitRequested = false

    public static var isMinimizeToTrayEnabled: Bool {
        return minimizeToTrayEnabled && !forceQuitRequested
    }

    deinit {
        releaseSecurityScopedUrl()
    }

    private static let keyWrapService = "in.premansh.peerbolt.keywrap"
    private static let keyWrapAccount = "identity_master_key"

    private static weak var activeInstance: PeerBoltPlugin?

    public static func register(with registrar: FlutterPluginRegistrar) {
        let channel = FlutterMethodChannel(name: "in.premansh.peerbolt/native", binaryMessenger: registrar.messenger)
        let instance = PeerBoltPlugin()
        instance.channel = channel
        activeInstance = instance
        registrar.addMethodCallDelegate(instance, channel: channel)
        if Bundle.main.bundleIdentifier != nil {
            let center = UNUserNotificationCenter.current()
            center.delegate = instance
            instance.registerNotificationCategories()
        }
    }

    public static func emitDragState(_ dragging: Bool) {
        DispatchQueue.main.async {
            activeInstance?.channel?.invokeMethod("onDragStateChanged", arguments: ["dragging": dragging])
        }
    }

    public static func emitSharedPaths(_ paths: [String]) {
        DispatchQueue.main.async {
            activeInstance?.channel?.invokeMethod("onSharedContent", arguments: ["paths": paths])
        }
    }

    public func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
        switch call.method {
        case "startBonjourDiscovery":
            let args = call.arguments as? [String: Any]
            let serviceName = args?["serviceName"] as? String ?? ""
            let port = (args?["port"] as? UInt16) ?? 53330
            startBonjourDiscoveryInternal(serviceName: serviceName, port: port, result: result)

        case "stopBonjourDiscovery":
            stopBonjourDiscoveryInternal(result: result)

        case "openAwdlLoopbackBridge":
            guard let args = call.arguments as? [String: Any],
                  let port = args["rustLoopbackPort"] as? Int,
                  let tokenHex = args["authTokenHex"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "rustLoopbackPort and authTokenHex required", details: nil))
                return
            }
            openAwdlLoopbackBridgeInternal(port: UInt16(port), tokenHex: tokenHex, result: result)

        case "beginContinuedProcessingTask":
            // On macOS, prevent App Nap and idle sleep via ProcessInfo.beginActivity (§8.4)
            beginPowerActivityInternal(result: result)

        case "wrapIdentityKey":
            guard let args = call.arguments as? [String: Any],
                  let rawKeyHex = args["rawKeyHex"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "rawKeyHex required", details: nil))
                return
            }
            wrapIdentityKeyInternal(rawKeyHex: rawKeyHex, result: result)

        case "openFile", "openFolder":
            guard let args = call.arguments as? [String: Any],
                  let path = args["path"] as? String, !path.isEmpty else {
                result(false)
                return
            }
            let url = URL(fileURLWithPath: path)
            let ok = NSWorkspace.shared.open(url)
            result(ok)

        case "openUrl":
            guard let args = call.arguments as? [String: Any],
                  let raw = args["url"] as? String,
                  let url = URL(string: raw),
                  let scheme = url.scheme?.lowercased(),
                  (scheme == "http" || scheme == "https") else {
                result(false)
                return
            }
            result(NSWorkspace.shared.open(url))

        case "configureSystemTray":
            let args = call.arguments as? [String: Any]
            let enabled = args?["enabled"] as? Bool ?? false
            let statusLabel = args?["statusLabel"] as? String ?? "PeerBolt - Ready"
            var parsedPeers: [(id: String, name: String)]? = nil
            if let rawPeers = args?["clipboardPeers"] as? [[String: Any]] {
                parsedPeers = rawPeers.compactMap { item in
                    let pid = (item["peerId"] as? String) ?? (item["id"] as? String) ?? (item["peer_id"] as? String) ?? ""
                    let name = (item["name"] as? String) ?? (item["displayName"] as? String) ?? ""
                    guard !pid.isEmpty, !name.isEmpty else { return nil }
                    return (id: pid, name: name)
                }
            }
            DispatchQueue.main.async {
                self.configureSystemTrayInternal(enabled: enabled, statusLabel: statusLabel, clipboardPeers: parsedPeers)
                result(enabled)
            }

        case "bringWindowToFront":
            DispatchQueue.main.async {
                self.bringWindowToFrontInternal()
                result(true)
            }

        case "isWindowFocused":
            DispatchQueue.main.async {
                let focused = NSApp.isActive && NSApp.windows.contains { win in
                    win.isVisible && !win.isMiniaturized && win.isKeyWindow
                }
                result(focused)
            }

        case "hasNotificationPermission":
            DispatchQueue.main.async {
                self.hasNotificationPermissionInternal(result: result)
            }

        case "requestNotificationPermission":
            DispatchQueue.main.async {
                self.requestNotificationPermissionInternal(result: result)
            }

        case "showNotification":
            let args = call.arguments as? [String: Any] ?? [:]
            DispatchQueue.main.async {
                self.showNotificationInternal(args: args, result: result)
            }

        case "dismissNotification":
            let args = call.arguments as? [String: Any]
            let id = (args?["id"] as? NSNumber)?.intValue ?? 0
            DispatchQueue.main.async {
                self.dismissNotificationInternal(id: id)
                result(true)
            }

        case "readRichClipboard":
            DispatchQueue.main.async {
                result(self.readRichClipboardInternal())
            }

        case "writeClipboardImage":
            let args = call.arguments as? [String: Any]
            let path = (args?["path"] as? String) ?? ""
            DispatchQueue.main.async {
                result(self.writeClipboardImageInternal(path: path))
            }

        case "getPublicDownloadsDir":
            if let pw = getpwuid(getuid()), let homePtr = pw.pointee.pw_dir {
                let realHome = String(cString: homePtr)
                let downloads = (realHome as NSString).appendingPathComponent("Downloads/PeerBolt")
                result(downloads)
            } else {
                result(nil)
            }

        case "pickDirectoryWithBookmark":
            pickDirectoryWithBookmarkInternal(result: result)

        case "resolveDirectoryBookmark":
            guard let args = call.arguments as? [String: Any],
                  let bookmark = args["bookmark"] as? String, !bookmark.isEmpty else {
                result(FlutterError(code: "INVALID_ARGS", message: "bookmark required", details: nil))
                return
            }
            resolveDirectoryBookmarkInternal(bookmarkBase64: bookmark, result: result)

        case "releaseDirectoryBookmark":
            releaseSecurityScopedUrl()
            result(true)

        case "unwrapIdentityKey":
            guard let args = call.arguments as? [String: Any],
                  let wrappedHex = args["wrappedHex"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "wrappedHex required", details: nil))
                return
            }
            unwrapIdentityKeyInternal(wrappedHex: wrappedHex, result: result)

        case "setLaunchAtLogin":
            let args = call.arguments as? [String: Any]
            let enabled = (args?["enabled"] as? Bool) ?? false
            result(setLaunchAtLoginInternal(enabled: enabled))

        case "isLaunchAtLoginEnabled":
            result(isLaunchAtLoginEnabledInternal())

        default:
            result(FlutterMethodNotImplemented)
        }
    }

    // MARK: - Launch at Login (#41f / F3)

    private func launchAgentPlistURL() -> URL? {
        guard let library = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask).first else {
            return nil
        }
        return library
            .appendingPathComponent("LaunchAgents", isDirectory: true)
            .appendingPathComponent("in.premansh.peerbolt.autostart.plist")
    }

    private func setLaunchAtLoginInternal(enabled: Bool) -> Bool {
        if #available(macOS 13.0, *) {
            do {
                if enabled {
                    try SMAppService.mainApp.register()
                } else {
                    try SMAppService.mainApp.unregister()
                }
                return true
            } catch {
                // Fall back to user LaunchAgent plist when running ad-hoc / unsigned
            }
        }
        guard let plistUrl = launchAgentPlistURL(),
              let execPath = Bundle.main.executablePath else {
            return false
        }
        do {
            if enabled {
                try FileManager.default.createDirectory(
                    at: plistUrl.deletingLastPathComponent(),
                    withIntermediateDirectories: true
                )
                let plist: [String: Any] = [
                    "Label": "in.premansh.peerbolt.autostart",
                    "ProgramArguments": [execPath],
                    "RunAtLoad": true,
                ]
                let data = try PropertyListSerialization.data(
                    fromPropertyList: plist,
                    format: .xml,
                    options: 0
                )
                try data.write(to: plistUrl, options: .atomic)
            } else if FileManager.default.fileExists(atPath: plistUrl.path) {
                try FileManager.default.removeItem(at: plistUrl)
            }
            return true
        } catch {
            return false
        }
    }

    private func isLaunchAtLoginEnabledInternal() -> Bool {
        if #available(macOS 13.0, *) {
            if SMAppService.mainApp.status == .enabled {
                return true
            }
        }
        if let plistUrl = launchAgentPlistURL() {
            return FileManager.default.fileExists(atPath: plistUrl.path)
        }
        return false
    }

    // MARK: - Menu-Bar System Tray (#35)

    private func makePeerBoltStatusBarImage() -> NSImage {
        if let asset = NSImage(named: NSImage.Name("TrayIcon")) {
            let img = asset.copy() as? NSImage ?? asset
            img.size = NSSize(width: 18, height: 18)
            img.isTemplate = true
            img.accessibilityDescription = "PeerBolt"
            return img
        }
        let img = NSImage(size: NSSize(width: 18, height: 18), flipped: true) { rect in
            NSColor.black.setFill()
            let scale = min(rect.width, rect.height) / 76.0
            let ox = (rect.width - 108.0 * scale) / 2.0
            let oy = (rect.height - 108.0 * scale) / 2.0
            func pt(_ x: CGFloat, _ y: CGFloat) -> NSPoint {
                NSPoint(x: ox + x * scale, y: oy + y * scale)
            }
            let bolt = NSBezierPath()
            bolt.move(to: pt(60, 24))
            bolt.line(to: pt(35, 57))
            bolt.line(to: pt(52, 57))
            bolt.line(to: pt(48, 84))
            bolt.line(to: pt(73, 51))
            bolt.line(to: pt(56, 51))
            bolt.close()
            bolt.fill()

            let r: CGFloat = 6.2 * scale
            for center in [pt(34, 35), pt(74, 73)] {
                let dotRect = NSRect(x: center.x - r, y: center.y - r, width: r * 2, height: r * 2)
                NSBezierPath(ovalIn: dotRect).fill()
            }
            return true
        }
        img.isTemplate = true
        img.accessibilityDescription = "PeerBolt"
        return img
    }

    private func configureSystemTrayInternal(
        enabled: Bool,
        statusLabel: String,
        clipboardPeers: [(id: String, name: String)]?
    ) {
        PeerBoltPlugin.minimizeToTrayEnabled = enabled
        if let peers = clipboardPeers {
            self.trayClipboardPeers = peers
        }
        if !enabled {
            if let existing = statusItem {
                NSStatusBar.system.removeStatusItem(existing)
                statusItem = nil
                statusMenuItem = nil
                clipboardSubmenu = nil
            }
            return
        }

        if statusItem == nil {
            let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
            if let button = item.button {
                button.image = makePeerBoltStatusBarImage()
                button.imagePosition = .imageOnly
                button.toolTip = "PeerBolt"
            }
            let menu = NSMenu()
            let stItem = NSMenuItem(title: statusLabel, action: nil, keyEquivalent: "")
            stItem.isEnabled = false
            menu.addItem(stItem)
            menu.addItem(NSMenuItem.separator())

            let sendClipRoot = NSMenuItem(title: "Send Clipboard", action: nil, keyEquivalent: "")
            let clipSub = NSMenu()
            sendClipRoot.submenu = clipSub
            menu.addItem(sendClipRoot)
            menu.addItem(NSMenuItem.separator())

            let openItem = NSMenuItem(title: "Open PeerBolt", action: #selector(handleTrayOpen), keyEquivalent: "")
            openItem.target = self
            menu.addItem(openItem)

            let quitItem = NSMenuItem(title: "Quit PeerBolt", action: #selector(handleTrayQuit), keyEquivalent: "q")
            quitItem.target = self
            menu.addItem(quitItem)

            item.menu = menu
            self.statusItem = item
            self.statusMenuItem = stItem
            self.clipboardSubmenu = clipSub
        } else {
            self.statusMenuItem?.title = statusLabel
        }
        rebuildClipboardSubmenu()
    }

    private func rebuildClipboardSubmenu() {
        guard let sub = clipboardSubmenu else { return }
        sub.removeAllItems()
        if trayClipboardPeers.isEmpty {
            let empty = NSMenuItem(title: "No online trusted peers", action: nil, keyEquivalent: "")
            empty.isEnabled = false
            sub.addItem(empty)
        } else {
            for peer in trayClipboardPeers {
                let item = NSMenuItem(title: peer.name, action: #selector(handleTraySendClipboard(_:)), keyEquivalent: "")
                item.target = self
                item.representedObject = peer.id
                sub.addItem(item)
            }
        }
        sub.addItem(NSMenuItem.separator())
        let codeItem = NSMenuItem(title: "Enter Code / IP…", action: #selector(handleTraySendClipboardByCode), keyEquivalent: "")
        codeItem.target = self
        sub.addItem(codeItem)
    }

    @objc private func handleTraySendClipboard(_ sender: NSMenuItem) {
        guard let peerId = sender.representedObject as? String, !peerId.isEmpty else { return }
        channel?.invokeMethod("onTraySendClipboard", arguments: ["peerId": peerId])
    }

    @objc private func handleTraySendClipboardByCode() {
        let alert = NSAlert()
        alert.messageText = "Send Clipboard by Code or IP"
        alert.informativeText = "Enter a 6-digit PIN, PB- code, peerbolt:// URI, or IP:port:"
        alert.addButton(withTitle: "Send")
        alert.addButton(withTitle: "Cancel")
        let input = NSTextField(frame: NSRect(x: 0, y: 0, width: 280, height: 24))
        input.placeholderString = "084-073, PB-..., or 192.168.x.x"
        input.stringValue = UserDefaults.standard.string(forKey: "st_last_clip_code") ?? ""
        alert.accessoryView = input
        NSApp.activate(ignoringOtherApps: true)
        alert.window.initialFirstResponder = input
        if alert.runModal() == .alertFirstButtonReturn {
            let raw = input.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            if !raw.isEmpty {
                UserDefaults.standard.set(raw, forKey: "st_last_clip_code")
                channel?.invokeMethod("onTraySendClipboard", arguments: ["peerId": "code:\(raw)"])
            }
        }
    }

    // MARK: - Actionable Native Notifications (Phase 2A)

    private func registerNotificationCategories() {
        let offerCat = UNNotificationCategory(
            identifier: "pb_cat_offer",
            actions: [
                UNNotificationAction(identifier: "accept", title: "Accept", options: []),
                UNNotificationAction(identifier: "decline", title: "Decline", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        let sasCat = UNNotificationCategory(
            identifier: "pb_cat_sas",
            actions: [
                UNNotificationAction(identifier: "sas_confirm", title: "Match", options: []),
                UNNotificationAction(identifier: "sas_reject", title: "Reject", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        let copyCat = UNNotificationCategory(
            identifier: "pb_cat_copy",
            actions: [
                UNNotificationAction(identifier: "copy", title: "Copy", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        let clipMediaCat = UNNotificationCategory(
            identifier: "pb_cat_clip_media",
            actions: [
                UNNotificationAction(identifier: "save_clip", title: "Save", options: []),
                UNNotificationAction(identifier: "open_clip", title: "Open", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        let clipMediaCopyCat = UNNotificationCategory(
            identifier: "pb_cat_clip_media_copy",
            actions: [
                UNNotificationAction(identifier: "copy_clip", title: "Copy", options: []),
                UNNotificationAction(identifier: "save_clip", title: "Save", options: []),
                UNNotificationAction(identifier: "open_clip", title: "Open", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        let clipMediaCopyOpenCat = UNNotificationCategory(
            identifier: "pb_cat_clip_media_copy_open",
            actions: [
                UNNotificationAction(identifier: "copy_clip", title: "Copy", options: []),
                UNNotificationAction(identifier: "open_clip", title: "Open", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        let clipMediaOpenCat = UNNotificationCategory(
            identifier: "pb_cat_clip_media_open",
            actions: [
                UNNotificationAction(identifier: "open_clip", title: "Open", options: [])
            ],
            intentIdentifiers: [],
            options: []
        )
        UNUserNotificationCenter.current().setNotificationCategories([
            offerCat, sasCat, copyCat, clipMediaCat, clipMediaCopyCat, clipMediaCopyOpenCat, clipMediaOpenCat
        ])
    }

    private func staticCategoryIdentifier(for actionIds: [String]) -> String? {
        switch actionIds {
        case ["accept", "decline"]:
            return "pb_cat_offer"
        case ["sas_confirm", "sas_reject"]:
            return "pb_cat_sas"
        case ["copy"]:
            return "pb_cat_copy"
        case ["save_clip", "open_clip"]:
            return "pb_cat_clip_media"
        case ["copy_clip", "save_clip", "open_clip"]:
            return "pb_cat_clip_media_copy"
        case ["copy_clip", "open_clip"]:
            return "pb_cat_clip_media_copy_open"
        case ["open_clip"]:
            return "pb_cat_clip_media_open"
        default:
            return nil
        }
    }

    private func hasNotificationPermissionInternal(result: @escaping FlutterResult) {
        guard Bundle.main.bundleIdentifier != nil else {
            result(true)
            return
        }
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            let granted = settings.authorizationStatus == .authorized ||
                settings.authorizationStatus == .provisional
            DispatchQueue.main.async {
                result(granted)
            }
        }
    }

    private func requestNotificationPermissionInternal(result: @escaping FlutterResult) {
        guard Bundle.main.bundleIdentifier != nil else {
            result(true)
            return
        }
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        center.getNotificationSettings { settings in
            switch settings.authorizationStatus {
            case .authorized, .provisional:
                DispatchQueue.main.async { result(true) }
            case .notDetermined:
                self.notifAuthRequested = true
                center.requestAuthorization(options: [.alert, .sound]) { granted, _ in
                    DispatchQueue.main.async { result(granted) }
                }
            default:
                DispatchQueue.main.async { result(false) }
            }
        }
    }

    private func showNotificationInternal(args: [String: Any], result: @escaping FlutterResult) {
        guard Bundle.main.bundleIdentifier != nil else {
            result(false)
            return
        }
        let center = UNUserNotificationCenter.current()
        center.delegate = self

        let title = (args["title"] as? String) ?? "PeerBolt"
        let body = (args["body"] as? String) ?? ""
        let notifId = (args["id"] as? NSNumber)?.intValue ?? Int.random(in: 10000...999999)
        let session = (args["session"] as? NSNumber)?.intValue ?? 0
        let copyText = args["copyText"] as? String ?? ""
        let rawActions = args["actions"] as? [[String: Any]] ?? []

        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        content.sound = .default
        content.userInfo = [
            "session": session,
            "notifId": notifId,
            "copyText": copyText
        ]

        let reqId = "pb_\(notifId)"
        let parsedActions: [(id: String, label: String)] = rawActions.compactMap { m in
            let aid = (m["id"] as? String) ?? (m["actionId"] as? String) ?? ""
            let lbl = (m["label"] as? String) ?? (m["title"] as? String) ?? ""
            guard !aid.isEmpty, !lbl.isEmpty else { return nil }
            return (id: aid, label: lbl)
        }

        let scheduleNotification = {
            if !parsedActions.isEmpty {
                // Build a dynamic category using the localized labels from Dart so both English
                // and Hindi action buttons (plus Review/Open File/Open Folder/History) render accurately.
                let sig = parsedActions.map { "\($0.id)=\($0.label)" }.joined(separator: "|")
                var hash: UInt64 = 14695981039346656037
                for byte in sig.utf8 {
                    hash ^= UInt64(byte)
                    hash = hash &* 1099511628211
                }
                let catId = "pb_dyn_\(String(hash, radix: 16))"
                content.categoryIdentifier = catId
                let fgIds: Set<String> = ["review", "open_trusted", "open_partials", "open_history"]
                let unActions = parsedActions.map { act in
                    UNNotificationAction(
                        identifier: act.id,
                        title: act.label,
                        options: fgIds.contains(act.id) ? [.foreground] : []
                    )
                }
                let category = UNNotificationCategory(
                    identifier: catId,
                    actions: unActions,
                    intentIdentifiers: [],
                    options: []
                )
                center.getNotificationCategories { existing in
                    var updated = existing.filter { $0.identifier != catId }
                    updated.insert(category)
                    center.setNotificationCategories(updated)
                    let req = UNNotificationRequest(identifier: reqId, content: content, trigger: nil)
                    center.add(req, withCompletionHandler: nil)
                }
                return
            }
            let req = UNNotificationRequest(identifier: reqId, content: content, trigger: nil)
            center.add(req, withCompletionHandler: nil)
        }

        center.getNotificationSettings { settings in
            switch settings.authorizationStatus {
            case .authorized, .provisional:
                scheduleNotification()
            case .notDetermined:
                self.notifAuthRequested = true
                center.requestAuthorization(options: [.alert, .sound]) { granted, _ in
                    if granted {
                        scheduleNotification()
                    }
                }
            default:
                break
            }
        }
        result(true)
    }

    private func dismissNotificationInternal(id: Int) {
        guard Bundle.main.bundleIdentifier != nil, id != 0 else { return }
        let reqId = "pb_\(id)"
        let center = UNUserNotificationCenter.current()
        center.removePendingNotificationRequests(withIdentifiers: [reqId])
        center.removeDeliveredNotifications(withIdentifiers: [reqId])
    }

    public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        if #available(macOS 11.0, *) {
            completionHandler([.banner, .sound, .list])
        } else {
            completionHandler([.alert, .sound])
        }
    }

    public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let actionId = response.actionIdentifier
        let userInfo = response.notification.request.content.userInfo
        let session = (userInfo["session"] as? NSNumber)?.intValue ?? 0
        let notifId = (userInfo["notifId"] as? NSNumber)?.intValue ?? 0
        let copyText = (userInfo["copyText"] as? String) ?? ""

        DispatchQueue.main.async {
            if actionId == UNNotificationDefaultActionIdentifier {
                self.bringWindowToFrontInternal()
            } else if actionId != UNNotificationDismissActionIdentifier {
                if ["review", "open_trusted", "open_partials", "open_history"].contains(actionId) {
                    self.bringWindowToFrontInternal()
                }
                if actionId == "copy", !copyText.isEmpty {
                    let pb = NSPasteboard.general
                    pb.clearContents()
                    pb.setString(copyText, forType: .string)
                }
                var payload: [String: Any] = [
                    "actionId": actionId,
                    "session": session,
                    "id": notifId
                ]
                if !copyText.isEmpty {
                    payload["copyText"] = copyText
                }
                self.channel?.invokeMethod("onNotificationAction", arguments: payload)
            }
            completionHandler()
        }
    }

    private func bringWindowToFrontInternal() {
        NSApp.activate(ignoringOtherApps: true)
        for window in NSApp.windows {
            if window is MainFlutterWindow {
                if window.isMiniaturized { window.deminiaturize(nil) }
                window.makeKeyAndOrderFront(nil)
                return
            }
        }
        if let first = NSApp.windows.first {
            if first.isMiniaturized { first.deminiaturize(nil) }
            first.makeKeyAndOrderFront(nil)
        }
    }

    @objc private func handleTrayOpen() {
        bringWindowToFrontInternal()
    }

    @objc private func handleTrayQuit() {
        PeerBoltPlugin.forceQuitRequested = true
        NSApp.terminate(nil)
    }

    // MARK: - Rich Clipboard (Files, Screenshots, Text)

    private func writeClipboardImageInternal(path: String) -> Bool {
        guard !path.isEmpty, FileManager.default.fileExists(atPath: path) else { return false }
        let url = URL(fileURLWithPath: path)
        guard let image = NSImage(contentsOf: url) else { return false }
        let tiffData = image.tiffRepresentation
        var pngData: Data? = nil
        if let raw = try? Data(contentsOf: url),
           raw.count >= 8,
           raw.prefix(8) == Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
            pngData = raw
        } else if let tiff = tiffData,
                  let rep = NSBitmapImageRep(data: tiff) {
            pngData = rep.representation(using: .png, properties: [:])
        }

        let pb = NSPasteboard.general
        pb.clearContents()
        let item = NSPasteboardItem()
        var hasData = false
        if let png = pngData, !png.isEmpty {
            item.setData(png, forType: .png)
            hasData = true
        }
        if let tiff = tiffData, !tiff.isEmpty {
            item.setData(tiff, forType: .tiff)
            hasData = true
        }
        if hasData {
            return pb.writeObjects([item])
        }
        return pb.writeObjects([image])
    }

    private func readRichClipboardInternal() -> [String: Any] {
        let pb = NSPasteboard.general
        let maxImageBytes = 32 * 1024 * 1024

        // 1. Copied Finder file/folder URLs
        let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
        if let urls = pb.readObjects(forClasses: [NSURL.self], options: options) as? [URL] {
            let paths = urls
                .map { $0.path }
                .filter { !$0.isEmpty && FileManager.default.fileExists(atPath: $0) }
            if !paths.isEmpty {
                return ["kind": "files", "paths": paths]
            }
        }

        // 2. Copied image / screenshot (PNG directly or TIFF -> PNG in RAM)
        var pngData = pb.data(forType: .png)
        if pngData == nil, let tiff = pb.data(forType: .tiff),
           let rep = NSBitmapImageRep(data: tiff) {
            pngData = rep.representation(using: .png, properties: [:])
        }
        if let data = pngData, !data.isEmpty, data.count <= maxImageBytes {
            let fmt = DateFormatter()
            fmt.dateFormat = "yyyyMMdd_HHmmss"
            let name = "Clipboard_\(fmt.string(from: Date())).png"
            return [
                "kind": "image",
                "mime": "image/png",
                "name": name,
                "bytes": FlutterStandardTypedData(bytes: data)
            ]
        }

        // 3. Plain text
        if let text = pb.string(forType: .string), !text.isEmpty {
            return ["kind": "text", "text": text]
        }

        return ["kind": "empty"]
    }

    // MARK: - Bonjour Discovery (NWBrowser & NWListener §4.2, §4.3, §8.4)

    private func startBonjourDiscoveryInternal(serviceName: String, port: UInt16, result: @escaping FlutterResult) {
        stopBonjourDiscoveryInternal(result: nil)

        let parameters = NWParameters.tcp
        parameters.includePeerToPeer = true

        // 1. Advertise via NWListener
        do {
            let listener = try NWListener(using: parameters, on: NWEndpoint.Port(integerLiteral: port))
            var txtRecord = NWTXTRecord()
            txtRecord["v"] = "1"
            txtRecord["n"] = serviceName.isEmpty ? "macOS Peer" : serviceName
            txtRecord["c"] = "03" // AES-GCM + ChaCha20-Poly1305
            txtRecord["f"] = "0007"
            txtRecord["m"] = "0"

            listener.service = NWListener.Service(
                name: serviceName.isEmpty ? nil : serviceName,
                type: "_peerbolt._tcp",
                domain: "local.",
                txtRecord: txtRecord
            )
            listener.start(queue: .main)
            self.nwListener = listener
        } catch {
            result(FlutterError(code: "LISTENER_ERROR", message: error.localizedDescription, details: nil))
            return
        }

        // 2. Browse via NWBrowser
        let descriptor = NWBrowser.Descriptor.bonjour(type: "_peerbolt._tcp", domain: "local.")
        let browser = NWBrowser(for: descriptor, using: parameters)
        browser.browseResultsChangedHandler = { [weak self] results, changes in
            guard let self = self else { return }
            var peers: [[String: Any]] = []

            for res in results {
                var peerDict: [String: Any] = [:]
                switch res.endpoint {
                case .service(let name, let type, let domain, let interface):
                    peerDict["service_name"] = name
                    peerDict["service_type"] = type
                    peerDict["domain"] = domain
                    if let iface = interface {
                        peerDict["interface_name"] = iface.name
                        peerDict["interface_index"] = iface.index
                        let scopeId = if_nametoindex(iface.name)
                        peerDict["sin6_scope_id"] = scopeId
                    }
                default:
                    break
                }

                if case let .bonjour(record) = res.metadata {
                    peerDict["v"] = record.dictionary["v"] ?? "1"
                    peerDict["t"] = record.dictionary["t"] ?? ""
                    peerDict["n"] = record.dictionary["n"] ?? ""
                    peerDict["c"] = record.dictionary["c"] ?? ""
                    peerDict["f"] = record.dictionary["f"] ?? ""
                    peerDict["m"] = record.dictionary["m"] ?? "0"
                }

                peers.append(peerDict)
            }

            self.channel?.invokeMethod("onPeersDiscovered", arguments: ["peers": peers])
        }

        browser.start(queue: .main)
        self.nwBrowser = browser
        result(true)
    }

    private func stopBonjourDiscoveryInternal(result: FlutterResult?) {
        nwBrowser?.cancel()
        nwBrowser = nil
        nwListener?.cancel()
        nwListener = nil
        if let activity = transferActivity {
            ProcessInfo.processInfo.endActivity(activity)
            transferActivity = nil
        }
        result?(true)
    }

    // MARK: - AWDL Loopback Bridge (§8.1, §8.4)

    private func openAwdlLoopbackBridgeInternal(port: UInt16, tokenHex: String, result: @escaping FlutterResult) {
        guard let tokenData = Data(hexString: tokenHex), tokenData.count == 16 else {
            result(FlutterError(code: "INVALID_TOKEN", message: "16-byte token hex required", details: nil))
            return
        }

        activeBridge?.teardown()

        let bridge = SwiftLoopbackBridge(rustPort: port, authToken: tokenData)
        activeBridge = bridge
        bridge.start { success, errorMsg in
            if success {
                result(true)
            } else {
                result(FlutterError(code: "BRIDGE_ERROR", message: errorMsg ?? "Loopback bridge failed", details: nil))
            }
        }
    }

    // MARK: - macOS Power Activity (App Nap & Sleep Prevention §8.4)

    private func beginPowerActivityInternal(result: @escaping FlutterResult) {
        if let existing = transferActivity {
            ProcessInfo.processInfo.endActivity(existing)
        }

        transferActivity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleSystemSleepDisabled],
            reason: "PeerBolt Transfer"
        )
        result(true)
    }

    // MARK: - Security-Scoped Bookmarks (§8.4, Phase 1 #11)

    private func releaseSecurityScopedUrl() {
        if activeSecurityScopedAccessGranted, let url = activeSecurityScopedUrl {
            url.stopAccessingSecurityScopedResource()
        }
        activeSecurityScopedUrl = nil
        activeSecurityScopedAccessGranted = false
    }

    private func pickDirectoryWithBookmarkInternal(result: @escaping FlutterResult) {
        DispatchQueue.main.async { [weak self] in
            let panel = NSOpenPanel()
            panel.canChooseDirectories = true
            panel.canChooseFiles = false
            panel.canCreateDirectories = true
            panel.allowsMultipleSelection = false
            panel.prompt = "Select Receive Folder"
            panel.begin { [weak self] response in
                guard let self = self else { return }
                guard response == .OK, let url = panel.url else {
                    result(nil)
                    return
                }
                do {
                    let bookmarkData = try url.bookmarkData(
                        options: .withSecurityScope,
                        includingResourceValuesForKeys: nil,
                        relativeTo: nil
                    )
                    self.releaseSecurityScopedUrl()
                    self.activeSecurityScopedUrl = url
                    self.activeSecurityScopedAccessGranted = url.startAccessingSecurityScopedResource()
                    result([
                        "path": url.path,
                        "bookmark": bookmarkData.base64EncodedString()
                    ])
                } catch {
                    result(FlutterError(
                        code: "BOOKMARK_CREATE_FAILED",
                        message: error.localizedDescription,
                        details: nil
                    ))
                }
            }
        }
    }

    private func resolveDirectoryBookmarkInternal(bookmarkBase64: String, result: @escaping FlutterResult) {
        guard let data = Data(base64Encoded: bookmarkBase64) else {
            result(FlutterError(code: "INVALID_BOOKMARK", message: "Invalid base64 bookmark data", details: nil))
            return
        }
        do {
            var isStale = false
            let url = try URL(
                resolvingBookmarkData: data,
                options: .withSecurityScope,
                relativeTo: nil,
                bookmarkDataIsStale: &isStale
            )
            self.releaseSecurityScopedUrl()
            guard url.startAccessingSecurityScopedResource() else {
                result(FlutterError(
                    code: "BOOKMARK_ACCESS_DENIED",
                    message: "Could not start accessing security-scoped resource",
                    details: nil
                ))
                return
            }
            self.activeSecurityScopedUrl = url
            self.activeSecurityScopedAccessGranted = true
            var updatedBase64 = bookmarkBase64
            if isStale, let refreshed = try? url.bookmarkData(
                options: .withSecurityScope,
                includingResourceValuesForKeys: nil,
                relativeTo: nil
            ) {
                updatedBase64 = refreshed.base64EncodedString()
            }
            result([
                "path": url.path,
                "bookmark": updatedBase64,
                "stale": isStale
            ])
        } catch {
            result(FlutterError(
                code: "BOOKMARK_RESOLVE_FAILED",
                message: error.localizedDescription,
                details: nil
            ))
        }
    }

    // MARK: - Keychain KeyWrap (§5.1, §8.4)
    // Uses Data Protection Keychain on signed Apple builds, and falls back to the
    // standard macOS Login Keychain on ad-hoc signed builds so plaintext fallback is never needed.

    private func getOrCreateWrappingKeyInStore(useDataProtection: Bool) throws -> SymmetricKey {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: PeerBoltPlugin.keyWrapService,
            kSecAttrAccount as String: PeerBoltPlugin.keyWrapAccount,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne
        ]
        if useDataProtection {
            query[kSecUseDataProtectionKeychain as String] = true
        }

        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecSuccess, let keyData = item as? Data {
            let key = SymmetricKey(data: keyData)
            cachedWrappingKey = key
            return key
        }
        if status == errSecMissingEntitlement {
            throw NSError(
                domain: "PeerBoltKeychainMac",
                code: Int(status),
                userInfo: [NSLocalizedDescriptionKey: "Data Protection Keychain requires a signed Apple certificate"]
            )
        }
        guard status == errSecItemNotFound else {
            throw NSError(
                domain: "PeerBoltKeychainMac",
                code: Int(status),
                userInfo: [NSLocalizedDescriptionKey: "SecItemCopyMatching failed: \(status)"]
            )
        }

        let newKey = SymmetricKey(size: .bits256)
        let keyData = newKey.withUnsafeBytes { Data($0) }

        var addQuery: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: PeerBoltPlugin.keyWrapService,
            kSecAttrAccount as String: PeerBoltPlugin.keyWrapAccount,
            kSecValueData as String: keyData
        ]
        if useDataProtection {
            addQuery[kSecUseDataProtectionKeychain as String] = true
            addQuery[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        }

        let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
        if addStatus == errSecDuplicateItem {
            var retryItem: CFTypeRef?
            let retryStatus = SecItemCopyMatching(query as CFDictionary, &retryItem)
            if retryStatus == errSecSuccess, let existingData = retryItem as? Data {
                let key = SymmetricKey(data: existingData)
                cachedWrappingKey = key
                return key
            }
        }
        guard addStatus == errSecSuccess else {
            throw NSError(
                domain: "PeerBoltKeychainMac",
                code: Int(addStatus),
                userInfo: [NSLocalizedDescriptionKey: "SecItemAdd failed: \(addStatus)"]
            )
        }

        cachedWrappingKey = newKey
        return newKey
    }

    private func getOrCreateWrappingKey() throws -> SymmetricKey {
        if let cached = cachedWrappingKey {
            return cached
        }
        do {
            return try getOrCreateWrappingKeyInStore(useDataProtection: true)
        } catch let err as NSError where err.code == Int(errSecMissingEntitlement) {
            return try getOrCreateWrappingKeyInStore(useDataProtection: false)
        }
    }

    private func wrapIdentityKeyInternal(rawKeyHex: String, result: @escaping FlutterResult) {
        guard let rawData = Data(hexString: rawKeyHex), rawData.count == 32 else {
            result(FlutterError(code: "INVALID_KEY", message: "Raw key must be 32 bytes hex", details: nil))
            return
        }

        do {
            let key = try getOrCreateWrappingKey()
            let sealed = try AES.GCM.seal(rawData, using: key)
            guard let combined = sealed.combined else {
                result(FlutterError(code: "SEAL_FAILED", message: "Failed to combine ciphertext", details: nil))
                return
            }
            result(combined.hexString)
        } catch {
            result(FlutterError(code: "WRAP_FAILED", message: error.localizedDescription, details: nil))
        }
    }

    private func unwrapIdentityKeyInternal(wrappedHex: String, result: @escaping FlutterResult) {
        guard let combinedData = Data(hexString: wrappedHex) else {
            result(FlutterError(code: "INVALID_WRAPPED_DATA", message: "Invalid hex string", details: nil))
            return
        }

        do {
            let key = try getOrCreateWrappingKey()
            let box = try AES.GCM.SealedBox(combined: combinedData)
            let decrypted = try AES.GCM.open(box, using: key)
            result(decrypted.hexString)
        } catch {
            result(FlutterError(code: "UNWRAP_FAILED", message: error.localizedDescription, details: nil))
        }
    }
}

// MARK: - Swift Loopback Bridge (macOS §8.1, §8.4)

public class SwiftLoopbackBridge {
    private let rustPort: UInt16
    private let authToken: Data
    private var loopbackConn: NWConnection?
    private var p2pConn: NWConnection?
    private let queue = DispatchQueue(label: "in.premansh.peerbolt.loopback.mac", qos: .userInteractive)
    private var isTerminated = false

    public init(rustPort: UInt16, authToken: Data) {
        self.rustPort = rustPort
        self.authToken = authToken
    }

    public func start(completion: @escaping (Bool, String?) -> Void) {
        let params = NWParameters.tcp
        let host = NWEndpoint.Host("127.0.0.1")
        let port = NWEndpoint.Port(integerLiteral: rustPort)

        let conn = NWConnection(host: host, port: port, using: params)
        self.loopbackConn = conn

        conn.stateUpdateHandler = { [weak self] state in
            guard let self = self else { return }
            switch state {
            case .ready:
                conn.send(content: self.authToken, completion: .contentProcessed { [weak self] error in
                    guard let self = self else { return }
                    if let error = error {
                        completion(false, "Failed to send auth token: \(error)")
                        self.teardown()
                    } else {
                        completion(true, nil)
                        self.startPumping()
                    }
                })
            case .failed(let err):
                completion(false, "Loopback connection failed: \(err)")
                self.teardown()
            default:
                break
            }
        }

        conn.start(queue: queue)
    }

    public func attachP2PConnection(_ p2p: NWConnection) {
        self.p2pConn = p2p
        p2p.start(queue: queue)
        startPumping()
    }

    private func startPumping() {
        pumpLoopbackToP2P()
        pumpP2PToLoopback()
    }

    private func pumpLoopbackToP2P() {
        guard !isTerminated, let loopback = loopbackConn, let p2p = p2pConn else { return }

        loopback.receive(minimumIncompleteLength: 1, maximumLength: 65535) { [weak self] content, context, isComplete, error in
            guard let self = self, !self.isTerminated else { return }
            if let data = content, !data.isEmpty {
                p2p.send(content: data, completion: .contentProcessed { [weak self] sendErr in
                    if sendErr == nil {
                        self?.pumpLoopbackToP2P()
                    } else {
                        self?.teardown()
                    }
                })
            } else if isComplete || error != nil {
                self.teardown()
            }
        }
    }

    private func pumpP2PToLoopback() {
        guard !isTerminated, let loopback = loopbackConn, let p2p = p2pConn else { return }

        p2p.receive(minimumIncompleteLength: 1, maximumLength: 65535) { [weak self] content, context, isComplete, error in
            guard let self = self, !self.isTerminated else { return }
            if let data = content, !data.isEmpty {
                loopback.send(content: data, completion: .contentProcessed { [weak self] sendErr in
                    if sendErr == nil {
                        self?.pumpP2PToLoopback()
                    } else {
                        self?.teardown()
                    }
                })
            } else if isComplete || error != nil {
                self.teardown()
            }
        }
    }

    public func teardown() {
        guard !isTerminated else { return }
        isTerminated = true
        loopbackConn?.cancel()
        loopbackConn = nil
        p2pConn?.cancel()
        p2pConn = nil
    }
}

// MARK: - Hex Helpers

extension Data {
    public init?(hexString: String) {
        let cleanHex = hexString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard cleanHex.count % 2 == 0 else { return nil }
        var data = Data(capacity: cleanHex.count / 2)
        var index = cleanHex.startIndex
        while index < cleanHex.endIndex {
            let nextIndex = cleanHex.index(index, offsetBy: 2)
            let byteString = cleanHex[index..<nextIndex]
            guard let byte = UInt8(byteString, radix: 16) else { return nil }
            data.append(byte)
            index = nextIndex
        }
        self = data
    }

    public var hexString: String {
        return map { String(format: "%02x", $0) }.joined()
    }
}

