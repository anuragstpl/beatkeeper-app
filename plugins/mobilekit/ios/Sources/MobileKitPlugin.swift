import AVFoundation
import GoogleMobileAds
import SwiftRs
import Tauri
import UIKit
import WebKit

class BannerArgs: Decodable {
  let adUnitId: String
  let background: String?
}

class BarsArgs: Decodable {
  let dark: Bool
}

class AwakeArgs: Decodable {
  let on: Bool
}

class AudioModeArgs: Decodable {
  let mode: String
}

struct MicrophonePermission: Encodable {
  let microphone: String
}

struct Layout: Encodable {
  let top: Double
  let bottom: Double
  let banner: Double
}

/// Native helpers for the app's web screens: AdMob bottom banner, safe-area
/// layout, keep-awake, audio session and microphone permission.
class MobileKitPlugin: Plugin {
  weak var webView: WKWebView?
  var banner: BannerView?
  var adsStarted = false

  @objc public override func load(webview: WKWebView) {
    self.webView = webview
  }

  private func layout() -> Layout {
    let insets = webView?.window?.safeAreaInsets ?? .zero
    let showing = banner != nil && banner?.isHidden == false
    return Layout(
      top: Double(insets.top),
      bottom: Double(insets.bottom),
      banner: showing ? Double(banner?.bounds.height ?? 0) : 0)
  }

  private func sendLayout() {
    try? trigger("layout", data: layout())
  }

  @objc public func getLayout(_ invoke: Invoke) {
    DispatchQueue.main.async { invoke.resolve(self.layout()) }
  }

  @objc public func showBanner(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BannerArgs.self)
    DispatchQueue.main.async {
      guard let webView = self.webView, let host = webView.superview else {
        invoke.reject("The app view is not ready yet")
        return
      }
      if !self.adsStarted {
        MobileAds.shared.start(completionHandler: nil)
        self.adsStarted = true
      }
      if self.banner == nil {
        let width = host.frame.inset(by: host.safeAreaInsets).width
        let view = BannerView(adSize: currentOrientationAnchoredAdaptiveBanner(width: width))
        view.adUnitID = args.adUnitId
        view.rootViewController = self.manager.viewController
        view.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(view)
        NSLayoutConstraint.activate([
          view.bottomAnchor.constraint(equalTo: host.safeAreaLayoutGuide.bottomAnchor),
          view.centerXAnchor.constraint(equalTo: host.centerXAnchor),
        ])
        view.load(Request())
        self.banner = view
      }
      if let hex = args.background, let color = UIColor(hex: hex) {
        self.banner?.backgroundColor = color
      }
      self.banner?.isHidden = false
      host.layoutIfNeeded()
      self.sendLayout()
      invoke.resolve(self.layout())
    }
  }

  @objc public func hideBanner(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.banner?.isHidden = true
      self.sendLayout()
      invoke.resolve(self.layout())
    }
  }

  /// Status bar text colour follows the view controller; dark screens want light text.
  @objc public func setSystemBars(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BarsArgs.self)
    DispatchQueue.main.async {
      self.manager.viewController?.overrideUserInterfaceStyle = args.dark ? .dark : .light
      self.manager.viewController?.setNeedsStatusBarAppearanceUpdate()
      invoke.resolve()
    }
  }

  @objc public func keepAwake(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(AwakeArgs.self)
    DispatchQueue.main.async {
      UIApplication.shared.isIdleTimerDisabled = args.on
      invoke.resolve()
    }
  }

  /// "playback" keeps sound going with the screen locked; "record" also opens the microphone.
  @objc public func setAudioMode(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(AudioModeArgs.self)
    let session = AVAudioSession.sharedInstance()
    do {
      if args.mode == "record" {
        try session.setCategory(.playAndRecord, mode: .measurement, options: [.defaultToSpeaker, .allowBluetooth])
      } else {
        try session.setCategory(.playback, mode: .default, options: [])
      }
      try session.setActive(true)
      invoke.resolve()
    } catch {
      invoke.reject(error.localizedDescription)
    }
  }

  private func microphoneState() -> String {
    switch AVAudioSession.sharedInstance().recordPermission {
    case .granted: return "granted"
    case .denied: return "denied"
    default: return "prompt"
    }
  }

  @objc public override func checkPermissions(_ invoke: Invoke) {
    invoke.resolve(MicrophonePermission(microphone: microphoneState()))
  }

  @objc public override func requestPermissions(_ invoke: Invoke) {
    AVAudioSession.sharedInstance().requestRecordPermission { _ in
      DispatchQueue.main.async {
        invoke.resolve(MicrophonePermission(microphone: self.microphoneState()))
      }
    }
  }
}

extension UIColor {
  convenience init?(hex: String) {
    var s = hex.trimmingCharacters(in: .whitespaces)
    if s.hasPrefix("#") { s.removeFirst() }
    guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
    self.init(
      red: CGFloat((v >> 16) & 0xFF) / 255,
      green: CGFloat((v >> 8) & 0xFF) / 255,
      blue: CGFloat(v & 0xFF) / 255,
      alpha: 1)
  }
}

@_cdecl("init_plugin_mobilekit")
func initPlugin() -> Plugin {
  return MobileKitPlugin()
}
