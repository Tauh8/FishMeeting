import AppKit
import ApplicationServices
import FishMeetingCore
import Synchronization

/// Called only on the detection monitor's worker queue, never on the audio or UI thread.
/// Match the window owner to the same bundle used for the per-app audio tap.
final class WorkspaceMeetingWindows: MeetingWindowProviding {
  private struct Cache: Sendable {
    var keys = Set<String>()
    var documents = false
    var sampled: TimeInterval = -.infinity
    var values: [MeetingWindowEvidence] = []
  }
  private let cache = Mutex(Cache())

  func windows(for apps: [AppIdentity], allowBrowserDocuments: Bool) -> [MeetingWindowEvidence]? {
    guard !apps.isEmpty, CGPreflightScreenCaptureAccess() else { return nil }
    let keys = Set(apps.map(\.key))
    let now = ProcessInfo.processInfo.systemUptime
    if let hit = cache.withLock({ state -> [MeetingWindowEvidence]? in
      guard state.documents == allowBrowserDocuments, state.keys == keys,
            now - state.sampled < 1.25 else { return nil }
      return state.values
    }) { return hit }

    var owners: [Int32: String] = [:]
    for key in keys {
      for app in NSRunningApplication.runningApplications(withBundleIdentifier: key) where !app.isTerminated {
        owners[app.processIdentifier] = key
      }
    }
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                kCGNullWindowID) as? [[String: Any]] else { return nil }
    var result: [MeetingWindowEvidence] = []
    for row in list {
      guard let pid = row[kCGWindowOwnerPID as String] as? Int32, let bundle = owners[pid],
            let wid = row[kCGWindowNumber as String] as? UInt32, wid != 0,
            let layer = row[kCGWindowLayer as String] as? Int, (0...8).contains(layer),
            (row[kCGWindowAlpha as String] as? Double ?? 1) > 0,
            let bounds = row[kCGWindowBounds as String] as? [String: Any],
            let frame = CGRect(dictionaryRepresentation: bounds as CFDictionary),
            frame.width >= 320, frame.height >= 180,
            let title = row[kCGWindowName as String] as? String, !title.isEmpty else { continue }
      result.append(.init(id: wid, pid: pid, bundle: bundle, title: title, size: frame.size))
    }
    if allowBrowserDocuments && AXIsProcessTrusted() {
      for (pid, bundle) in owners where MeetingBrowsers.isBrowser(appKey: bundle) {
        let indices = result.indices.filter { result[$0].pid == pid }
        guard !indices.isEmpty, let (title, site) = Self.browserDocument(pid) else { continue }
        let matching = indices.filter { result[$0].title == title }
        if matching.count == 1, let index = matching.first { result[index].site = site }
      }
    }
    cache.withLock { $0 = Cache(keys: keys, documents: allowBrowserDocuments, sampled: now, values: result) }
    DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + 2) { [weak self] in
      self?.cache.withLock { if $0.sampled == now { $0 = Cache() } }
    }
    return result
  }

  /// Opt-in only. Read two attributes of the main window, never enumerate tabs,
  /// walk the page tree or send Apple Events. Some browsers expose no document URL.
  private static func browserDocument(_ pid: Int32) -> (String, MeetingSite)? {
    func value(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
      var result: CFTypeRef?
      guard AXUIElementCopyAttributeValue(element, key as CFString, &result) == .success else { return nil }
      return result
    }
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 0.08)
    guard let ref = value(app, kAXMainWindowAttribute), CFGetTypeID(ref) == AXUIElementGetTypeID() else { return nil }
    let window = ref as! AXUIElement
    AXUIElementSetMessagingTimeout(window, 0.08)
    guard let title = value(window, kAXTitleAttribute) as? String, !title.isEmpty,
          let document = value(window, kAXDocumentAttribute) ?? value(window, kAXURLAttribute),
          let url = (document as? URL) ?? (document as? String).flatMap({ URL(string: $0) }),
          let site = MeetingSite.classify(url) else { return nil }
    return (title, site)
  }

  /// Fail closed for automatic web captures if the user changes tabs or closes the window.
  nonisolated static func sameBrowserPage(_ match: MeetingWindowEvidence) -> Bool {
    guard let row = (CGWindowListCopyWindowInfo(.optionIncludingWindow, match.id)
                     as? [[String: Any]])?.first,
          row[kCGWindowOwnerPID as String] as? Int32 == match.pid,
          let title = row[kCGWindowName as String] as? String else { return false }
    return String(title.trimmingCharacters(in: .whitespacesAndNewlines).prefix(512)) == match.title
  }
}
