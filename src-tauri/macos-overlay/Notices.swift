import AppKit
import UserNotifications

// The system's own notifications. macOS only gives them to a signed app in a bundle, so the
// program that `tauri dev` runs has none. `src/notices.rs` decides what is worth one.

@MainActor private var notices: Notices?

@_cdecl("crewisle_notices_start")
public func startNotices(
    _ open: @escaping @Sendable @convention(c) (UnsafePointer<CChar>) -> Void,
    _ access: @escaping @Sendable @convention(c) (UnsafePointer<CChar>) -> Void
) {
    MainActor.assumeIsolated {
        guard Bundle.main.bundleURL.pathExtension == "app" else { return "unavailable".withCString(access) }
        notices = Notices(open: { $0.withCString(open) }, access: { $0.withCString(access) })
    }
}

/// Asks the person for permission, which macOS does only once.
@_cdecl("crewisle_notices_ask")
public func askForNotices() {
    MainActor.assumeIsolated { notices?.ask() }
}

@_cdecl("crewisle_notices_post")
public func postNotice(_ json: UnsafePointer<UInt8>, _ length: Int) {
    let data = Data(bytes: json, count: length)
    MainActor.assumeIsolated {
        guard let notice = try? JSONDecoder().decode(Notice.self, from: data) else { return }
        notices?.post(notice)
    }
}

@_cdecl("crewisle_notices_withdraw")
public func withdrawNotice(_ agent: UnsafePointer<CChar>) {
    let agent = String(cString: agent)
    MainActor.assumeIsolated { notices?.withdraw(agent) }
}

struct Notice: Decodable, Sendable {
    let agent: String
    let title: String
    let project: String
    let text: String
    /// The agent waits for an answer.
    let isRequest: Bool
    /// And has done so for a while.
    let isReminder: Bool
}

@MainActor final class Notices: NSObject, UNUserNotificationCenterDelegate {
    private let center = UNUserNotificationCenter.current()
    private let open: @Sendable (String) -> Void
    private let access: @Sendable (String) -> Void

    init(open: @escaping @Sendable (String) -> Void, access: @escaping @Sendable (String) -> Void) {
        (self.open, self.access) = (open, access)
        super.init()
        center.delegate = self
        // Whoever opens the app has seen them. It may also have been allowed in System Settings meanwhile.
        NotificationCenter.default.addObserver(
            forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.center.removeAllDeliveredNotifications()
                self?.tellAccess()
            }
        }
        tellAccess()
    }

    func ask() {
        center.requestAuthorization(options: [.alert, .sound]) { [weak self] _, _ in
            Task { @MainActor in self?.tellAccess() }
        }
    }

    private func tellAccess() {
        let access = access
        center.getNotificationSettings { settings in
            let answer = switch settings.authorizationStatus {
            case .notDetermined: "not_asked"
            case .denied: "denied"
            default: "granted"
            }
            access(answer)
        }
    }

    /// Whoever looks at the app sees it there, and the island already shows a request. Neither
    /// was enough if it still waits.
    func post(_ notice: Notice) {
        guard notice.isReminder || !(NSApp.isActive || notice.isRequest && IslandPanel.isUp) else { return }
        let content = UNMutableNotificationContent()
        content.title = notice.title
        content.subtitle = notice.project
        content.body = notice.text
        content.sound = notice.isRequest ? .default : nil
        // One for each agent: the latest is what counts.
        center.add(UNNotificationRequest(identifier: notice.agent, content: content, trigger: nil))
    }

    func withdraw(_ agent: String) {
        center.removeDeliveredNotifications(withIdentifiers: [agent])
    }

    /// With the app in front macOS shows only what is let through here, which can only be a reminder.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler show: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        show([.banner, .list, .sound])
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        let agent = response.notification.request.identifier
        if response.actionIdentifier == UNNotificationDefaultActionIdentifier {
            Task { @MainActor in self.open(agent) }
        }
        done()
    }
}
