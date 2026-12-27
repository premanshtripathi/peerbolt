// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//
//  PeerBoltPlugin.swift (iOS)
//  PeerBolt Native Platform Plugin for iOS & iPadOS (§4.2, §4.8, §5.1, §8.1).
//

import Flutter
import UIKit
import Network
import NetworkExtension
import CryptoKit
import Security
import BackgroundTasks
import UserNotifications

public class PeerBoltPlugin: NSObject, FlutterPlugin {
    private var channel: FlutterMethodChannel?
    private var nwBrowser: NWBrowser?
    private var nwListener: NWListener?
    private var activeBridge: SwiftLoopbackBridge?
    private var bgTaskId: UIBackgroundTaskIdentifier = .invalid
    private var warningTimer: Timer?

    private static let keyWrapService = "in.premansh.peerbolt.keywrap"
    private static let keyWrapAccount = "identity_master_key"

    public static func register(with registrar: FlutterPluginRegistrar) {
        let channel = FlutterMethodChannel(name: "in.premansh.peerbolt/native", binaryMessenger: registrar.messenger())
        let instance = PeerBoltPlugin()
        instance.channel = channel
        registrar.addMethodCallDelegate(instance, channel: channel)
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

        case "joinQrHotspot":
            guard let args = call.arguments as? [String: Any],
                  let ssid = args["ssid"] as? String,
                  let psk = args["psk"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "ssid and psk required", details: nil))
                return
            }
            joinQrHotspotInternal(ssid: ssid, psk: psk, result: result)

        case "openAwdlLoopbackBridge":
            guard let args = call.arguments as? [String: Any],
                  let port = args["rustLoopbackPort"] as? Int,
                  let tokenHex = args["authTokenHex"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "rustLoopbackPort and authTokenHex required", details: nil))
                return
            }
            openAwdlLoopbackBridgeInternal(port: UInt16(port), tokenHex: tokenHex, result: result)

        case "beginContinuedProcessingTask":
            beginContinuedProcessingTaskInternal(result: result)

        case "wrapIdentityKey":
            guard let args = call.arguments as? [String: Any],
                  let rawKeyHex = args["rawKeyHex"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "rawKeyHex required", details: nil))
                return
            }
            wrapIdentityKeyInternal(rawKeyHex: rawKeyHex, result: result)

        case "hasNotificationPermission":
            hasNotificationPermissionInternal(result: result)

        case "requestNotificationPermission":
            requestNotificationPermissionInternal(result: result)

        case "unwrapIdentityKey":
            guard let args = call.arguments as? [String: Any],
                  let wrappedHex = args["wrappedHex"] as? String else {
                result(FlutterError(code: "INVALID_ARGS", message: "wrappedHex required", details: nil))
                return
            }
            unwrapIdentityKeyInternal(wrappedHex: wrappedHex, result: result)

        default:
            result(FlutterMethodNotImplemented)
        }
    }

    // MARK: - Notification Permissions (UNUserNotificationCenter)

    private func hasNotificationPermissionInternal(result: @escaping FlutterResult) {
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            let granted: Bool
            if #available(iOS 14.0, *) {
                granted = settings.authorizationStatus == .authorized ||
                    settings.authorizationStatus == .provisional ||
                    settings.authorizationStatus == .ephemeral
            } else {
                granted = settings.authorizationStatus == .authorized ||
                    settings.authorizationStatus == .provisional
            }
            DispatchQueue.main.async {
                result(granted)
            }
        }
    }

    private func requestNotificationPermissionInternal(result: @escaping FlutterResult) {
        let center = UNUserNotificationCenter.current()
        center.getNotificationSettings { settings in
            switch settings.authorizationStatus {
            case .authorized, .provisional:
                DispatchQueue.main.async { result(true) }
            case .notDetermined:
                center.requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
                    DispatchQueue.main.async { result(granted) }
                }
            default:
                if #available(iOS 14.0, *), settings.authorizationStatus == .ephemeral {
                    DispatchQueue.main.async { result(true) }
                } else {
                    DispatchQueue.main.async { result(false) }
                }
            }
        }
    }

    // MARK: - Bonjour Discovery (NWBrowser & NWListener §4.2, §4.3, §8.1)

    private func startBonjourDiscoveryInternal(serviceName: String, port: UInt16, result: @escaping FlutterResult) {
        stopBonjourDiscoveryInternal(result: nil)

        let parameters = NWParameters.tcp
        parameters.includePeerToPeer = true

        // 1. Advertise via NWListener
        do {
            let listener = try NWListener(using: parameters, on: NWEndpoint.Port(integerLiteral: port))
            var txtRecord = NWTXTRecord()
            txtRecord["v"] = "1"
            txtRecord["n"] = serviceName.isEmpty ? "iOS Peer" : serviceName
            txtRecord["c"] = "03" // AES-GCM + ChaCha20-Poly1305
            txtRecord["f"] = "0007" // zstd + multipath + aware bridge
            txtRecord["m"] = "0"

            listener.service = NWListener.Service(
                name: serviceName.isEmpty ? nil : serviceName,
                type: "_peerbolt._tcp",
                domain: "local.",
                txtRecord: txtRecord
            )
            listener.stateUpdateHandler = { state in
                switch state {
                case .ready:
                    break
                case .failed(let err):
                    print("[PeerBoltPlugin] NWListener failed: \(err)")
                default:
                    break
                }
            }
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

                // Parse TXT record metadata (§4.3)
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

            self.channel?.invokeMethod("onPeersDiscovered", ["peers": peers])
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
        result?(true)
    }

    // MARK: - Hotspot Join (NEHotspotConfigurationManager §8.1)

    private func joinQrHotspotInternal(ssid: String, psk: String, result: @escaping FlutterResult) {
        let config = NEHotspotConfiguration(ssid: ssid, passphrase: psk, isWEP: false)
        config.joinOnce = true

        NEHotspotConfigurationManager.shared.apply(config) { error in
            if let error = error as NSError? {
                if error.domain == NEHotspotConfigurationErrorDomain &&
                    error.code == NEHotspotConfigurationError.alreadyAssociated.rawValue {
                    // Already connected to target Wi-Fi / hotspot
                    result(true)
                } else {
                    result(FlutterError(code: "HOTSPOT_JOIN_FAILED", message: error.localizedDescription, details: nil))
                }
            } else {
                result(true)
            }
        }
    }

    // MARK: - AWDL Loopback Bridge (§8.1)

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

    // MARK: - Background Tasks & Power Locks (§8.1)

    private func beginContinuedProcessingTaskInternal(result: @escaping FlutterResult) {
        // 1. Traditional beginBackgroundTask for iOS < 26
        if bgTaskId != .invalid {
            UIApplication.shared.endBackgroundTask(bgTaskId)
        }

        bgTaskId = UIApplication.shared.beginBackgroundTask(withName: "PeerBoltTransfer") { [weak self] in
            guard let self = self else { return }
            self.warningTimer?.invalidate()
            self.warningTimer = nil
            UIApplication.shared.endBackgroundTask(self.bgTaskId)
            self.bgTaskId = .invalid
        }

        // 20s warning timer (trigger warning when background time limit approaches)
        warningTimer?.invalidate()
        warningTimer = Timer.scheduledTimer(withTimeInterval: 10.0, repeats: false) { _ in
            let content = UNMutableNotificationContent()
            content.title = "PeerBolt Transfer"
            content.body = "Transfer will be paused by background time limit — tap to return to PeerBolt"
            content.sound = .default
            let request = UNNotificationRequest(identifier: "transfer_warning", content: content, trigger: nil)
            UNUserNotificationCenter.current().add(request, withCompletionHandler: nil)
        }

        // 2. iOS 26+ Continued Processing Task Hook (§8.1)
        if #available(iOS 26.0, *) {
            let request = BGContinuedProcessingTaskRequest(identifier: "in.premansh.peerbolt.transfer")
            request.title = "PeerBolt File Transfer"
            do {
                try BGTaskScheduler.shared.submit(request)
            } catch {
                print("[PeerBoltPlugin] BGContinuedProcessingTask submission note: \(error)")
            }
        }

        result(true)
    }

    // MARK: - Keychain KeyWrap Bridge (§5.1)

    private func getOrCreateWrappingKey() throws -> SymmetricKey {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: PeerBoltPlugin.keyWrapService,
            kSecAttrAccount as String: PeerBoltPlugin.keyWrapAccount,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne
        ]

        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecSuccess, let keyData = item as? Data {
            return SymmetricKey(data: keyData)
        }

        // Generate new 256-bit AES-GCM wrapping key
        let newKey = SymmetricKey(size: .bits256)
        let keyData = newKey.withUnsafeBytes { Data($0) }

        let addQuery: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: PeerBoltPlugin.keyWrapService,
            kSecAttrAccount as String: PeerBoltPlugin.keyWrapAccount,
            kSecValueData as String: keyData,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        ]

        let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
        guard addStatus == errSecSuccess || addStatus == errSecDuplicateItem else {
            throw NSError(domain: "PeerBoltKeychain", code: Int(addStatus), userInfo: [NSLocalizedDescriptionKey: "SecItemAdd failed: \(addStatus)"])
        }

        return newKey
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

// MARK: - Swift Loopback Bridge (§8.1)

public class SwiftLoopbackBridge {
    private let rustPort: UInt16
    private let authToken: Data
    private var loopbackConn: NWConnection?
    private var p2pConn: NWConnection?
    private let queue = DispatchQueue(label: "in.premansh.peerbolt.loopback", qos: .userInteractive)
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
                // Send 16-byte hijack token immediately (§8.1)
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

        // Backpressure chaining: receive 1 to 65535 bytes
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

        // Backpressure chaining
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

