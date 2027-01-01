import AppKit

// The functions Rust calls, on the main thread unless they say otherwise. Rust declares them where it uses them.

@MainActor private var island: Island?

@_cdecl("crewisle_is_open")
public func isOpen(_ bundle: UnsafePointer<CChar>) -> Bool {
    !NSRunningApplication.runningApplications(withBundleIdentifier: String(cString: bundle)).isEmpty
}

/// Asks an app to quit the way its own menu does, so that it can ask about what is not saved.
@_cdecl("crewisle_quit")
public func quit(_ pid: Int32) -> Bool {
    NSRunningApplication(processIdentifier: pid)?.terminate() ?? false
}

/// Moves a file or folder to the Trash, from where the person can put it back. On any thread.
@_cdecl("crewisle_trash")
public func trash(_ path: UnsafePointer<CChar>) -> Bool {
    (try? FileManager.default.trashItem(at: URL(fileURLWithPath: String(cString: path)), resultingItemURL: nil)) != nil
}

/// macOS puts a button for its Writing Tools beside the cursor of every text field, and takes a
/// terminal for one. The setting of WKWebView leaves that button there, so the answer to whether
/// it may show is given here. The tools stay in the menus.
@MainActor private func hideWritingButton() {
    guard let view = NSClassFromString("WKWebView") else { return }
    let never: @convention(block) (AnyObject) -> Bool = { _ in false }
    class_replaceMethod(view, Selector(("allowsWritingToolsAffordance")), imp_implementationWithBlock(never), "B@:")
}

@_cdecl("crewisle_island_start")
public func start(_ window: UnsafeRawPointer, _ act: @escaping @Sendable @convention(c) (Int32, UnsafePointer<CChar>) -> Void) {
    let address = UInt(bitPattern: window)
    MainActor.assumeIsolated {
        let window = Unmanaged<NSWindow>.fromOpaque(UnsafeRawPointer(bitPattern: address)!).takeUnretainedValue()
        hideWritingButton()
        island = Island(window: window) { action, id in id.withCString { act(action.rawValue, $0) } }
    }
}

@_cdecl("crewisle_island_update")
public func update(_ json: UnsafePointer<UInt8>, _ length: Int) {
    let data = Data(bytes: json, count: length)
    MainActor.assumeIsolated {
        do {
            island?.update(try JSONDecoder().decode(Snapshot.self, from: data))
        } catch {
            NSLog("The island could not read an update: \(error)")
        }
    }
}
