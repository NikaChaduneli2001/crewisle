import AppKit

// The functions Rust calls, all on the main thread. `src/island/mod.rs` and `src/lib.rs` declare them.

@MainActor private var island: Island?

@_cdecl("crewisle_is_open")
public func isOpen(_ bundle: UnsafePointer<CChar>) -> Bool {
    !NSRunningApplication.runningApplications(withBundleIdentifier: String(cString: bundle)).isEmpty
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
