import SwiftUI

/// The island of one display. macOS has no such thing for apps to use, so it is a small panel
/// of our own that floats above the menu bar.
@MainActor final class Island {
    /// All there is, and what is shown of it.
    private var all = Snapshot()
    private var snapshot = Snapshot()
    /// Finished agents that were put away, as they were then.
    private var hidden: [String: Agent] = [:]
    /// Those that were done since the person last looked.
    private var finished: Set<String> = []
    private var panel: IslandPanel?
    private var activity: (any NSObjectProtocol)?
    private let window: NSWindow
    private let act: (Action, String) -> Void

    init(window: NSWindow, act: @escaping (Action, String) -> Void) {
        (self.window, self.act) = (window, act)
        // macOS says this for each step of a change in brightness too, over a hundred times a
        // second, and a new panel each time would keep the main thread from everything else.
        on(NSApplication.didChangeScreenParametersNotification) { island in
            guard island.panel?.spot != NSScreen.forIsland?.spot else { return }
            island.panel?.close()
            island.panel = nil
            island.refresh()
        }
        // The last one also tells when the window closes, for which there is no notification.
        for change in [
            NSWindow.didMiniaturizeNotification, NSWindow.didDeminiaturizeNotification,
            NSWindow.didChangeOcclusionStateNotification,
        ] {
            on(change, of: window) { $0.refresh() }
        }
        for change in [NSApplication.didHideNotification, NSApplication.didUnhideNotification] {
            on(change) { $0.refresh() }
        }
    }

    /// Without those that were put away, which come back as soon as anything about them changes.
    private func shown(_ next: Snapshot) -> Snapshot {
        hidden = hidden.filter { id, agent in next.agents.contains { $0.id == id && $0 == agent } }
        var shown = next
        shown.agents.removeAll { hidden[$0.id] != nil }
        shown.hidden = hidden.count
        shown.finished = finished
        return shown
    }

    private func perform(_ action: Action, _ id: String) {
        switch action {
        case .hide: hidden[id] = all.agents.first { $0.id == id && $0.status == .completed }
        case .seen: finished = []
        default: return act(action, id)
        }
        update(all)
    }

    /// Who is done now and was not before. It counts only while the island is there to tell it. The
    /// work of a helper is a part of its lead's, which tells when all of it is done.
    private func noteFinished(_ next: Snapshot) {
        let done = next.agents.filter { $0.status == .completed && $0.leadId == nil }
        finished.formIntersection(done.map(\.id))
        guard panel != nil else { return }
        for agent in done {
            guard let before = all.agents.first(where: { $0.id == agent.id }) else { continue }
            if before.status != .completed || before.task != agent.task { finished.insert(agent.id) }
        }
    }

    func update(_ all: Snapshot) {
        noteFinished(all)
        self.all = all
        let next = shown(all)
        let hasNew = !next.asked.isSubset(of: snapshot.asked)
        snapshot = next
        stayQuick(!all.agents.isEmpty)
        panel?.model.update(next)
        refresh()
        // In front of the app itself it is already on the screen.
        if hasNew, !(isWindowOpen && NSApp.isActive) { panel?.model.announceRequests() }
    }

    /// macOS slows down an app that nobody sees. While agents run they wait for its answers, so
    /// it is not slowed then. The Mac may still go to sleep.
    private func stayQuick(_ isNeeded: Bool) {
        if isNeeded, activity == nil {
            activity = ProcessInfo.processInfo.beginActivity(
                options: .userInitiatedAllowingIdleSystemSleep, reason: "Agents are running")
        } else if !isNeeded, let ended = activity {
            ProcessInfo.processInfo.endActivity(ended)
            activity = nil
        }
    }

    /// Another window may cover it, or it may be on another Space, and it is still open.
    private var isWindowOpen: Bool { window.isVisible && !window.isMiniaturized && !NSApp.isHidden }

    private func refresh() {
        let isWanted = switch snapshot.shows {
        case .minimized: !isWindowOpen
        case .always: true
        case .never: false
        }
        if isWanted, panel == nil, let screen = NSScreen.forIsland {
            panel = IslandPanel(screen: screen, snapshot: snapshot) { [weak self] in self?.perform($0, $1) }
            panel?.arrive()
        } else if !isWanted {
            panel?.leave()
            panel = nil
        }
    }

    private func on(_ name: Notification.Name, of object: NSWindow? = nil, _ then: @escaping @MainActor (Island) -> Void) {
        NotificationCenter.default.addObserver(forName: name, object: object, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                if let self { then(self) }
            }
        }
    }
}

/// Floats above everything without taking the focus from the app that has it. Clicks beside
/// the island pass through, because the panel is transparent there.
final class IslandPanel: NSPanel {
    /// Whether it is on the screen now.
    static private(set) var isUp = false
    let model: IslandModel
    /// What it was made for.
    let spot: NSScreen.Spot

    init(screen: NSScreen, snapshot: Snapshot, act: @escaping (Action, String) -> Void) {
        spot = screen.spot
        model = IslandModel(snapshot: snapshot, notch: spot.notch, act: act)
        let size = CGSize(
            width: Metrics.openWidth + 2 * Metrics.side, height: 60 + Metrics.listHeight + Metrics.margin)
        let frame = CGRect(
            x: (spot.frame.midX - size.width / 2).rounded(), y: spot.frame.maxY - size.height, width: size.width,
            height: size.height)
        super.init(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        level = .statusBar
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        backgroundColor = .clear
        isOpaque = false
        hasShadow = false
        hidesOnDeactivate = false
        canHide = false
        isReleasedWhenClosed = false
        isMovable = false
        animationBehavior = .none
        title = "Crewisle Island"
        let view = IslandHost(model: model)
        contentView = view
        setFrame(frame, display: true)
    }

    func arrive() {
        orderFrontRegardless()
        Self.isUp = true
        // One turn later, so that there is a first picture to start from.
        Task { model.show(true) }
    }

    func leave() {
        Self.isUp = false
        ignoresMouseEvents = true
        model.show(false)
        Task {
            try? await Task.sleep(for: .milliseconds(300))
            close()
        }
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
    /// AppKit would push it down, below the menu bar.
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
}

/// Hosts the views and notices the pointer, also while another app is in front.
final class IslandHost: NSHostingView<IslandView> {
    private let model: IslandModel
    private var island = CGRect.zero
    private var area: NSTrackingArea?

    init(model: IslandModel) {
        self.model = model
        super.init(rootView: IslandView(model: model) { _ in })
        sizingOptions = []
        rootView = IslandView(model: model) { [weak self] frame in self?.track(frame) }
    }

    @available(*, unavailable) required init(rootView: IslandView) { fatalError() }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override var safeAreaInsets: NSEdgeInsets { NSEdgeInsets() }
    /// The first click counts, though the panel never has the focus.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    private func track(_ frame: CGRect) {
        guard frame != island else { return }
        island = frame
        if let area { removeTrackingArea(area) }
        let area = NSTrackingArea(rect: frame, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways], owner: self)
        addTrackingArea(area)
        self.area = area
        // The island can grow or shrink under a pointer that does not move.
        guard let pointer = window.map({ convert($0.mouseLocationOutsideOfEventStream, from: nil) }) else { return }
        let isInside = frame.contains(pointer)
        if isInside != model.isHovered { hover(isInside) }
        if isInside { model.touches.send(.moved(pointer)) }
    }

    private func hover(_ isInside: Bool) {
        model.hover(isInside)
        if !isInside { model.touches.send(.left) }
    }

    override func mouseMoved(with event: NSEvent) {
        super.mouseMoved(with: event)
        let pointer = convert(event.locationInWindow, from: nil)
        if island.contains(pointer) { model.touches.send(.moved(pointer)) }
    }

    override func mouseEntered(with event: NSEvent) {
        event.trackingArea === area ? hover(true) : super.mouseEntered(with: event)
    }

    override func mouseExited(with event: NSEvent) {
        event.trackingArea === area ? hover(false) : super.mouseExited(with: event)
    }
}

extension NSScreen {
    /// All that the place and the shape of the island depend on.
    struct Spot: Equatable {
        let frame: CGRect
        let notch: CGSize?
    }

    var spot: Spot { Spot(frame: frame, notch: notch) }

    /// The display with a notch, or else the main one, which macOS lists first.
    static var forIsland: NSScreen? { screens.first { $0.notch != nil } ?? screens.first }

    /// The size of the camera housing. The menu bar is as high as it is.
    var notch: CGSize? {
        guard let left = auxiliaryTopLeftArea, let right = auxiliaryTopRightArea, safeAreaInsets.top > 0 else { return nil }
        return CGSize(width: frame.width - left.width - right.width, height: safeAreaInsets.top)
    }
}
