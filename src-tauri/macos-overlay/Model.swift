import SwiftUI

/// What Rust sends each time something changes. The field names match `src/island/mod.rs`.
struct Snapshot: Decodable, Equatable {
    enum Shows: String, Decodable { case minimized, always, never }

    var shows = Shows.never
    var agents: [Agent] = []
    /// How many finished ones the person has put away. Rust does not know of them.
    var hidden = 0
    /// Those that were done since the person last looked. Rust does not know of them either.
    var finished: Set<String> = []

    private enum CodingKeys: CodingKey { case shows, agents }

    /// Those that wait for the person.
    var waiting: [Agent] { agents.filter(\.isWaiting) }

    /// Everything that waits for an answer, to tell what is new.
    var asked: Set<String> {
        Set(waiting.flatMap { agent in
            agent.requests.map(\.id) + (agent.question.map { ["\(agent.id) \(agent.waitingSince ?? "") \($0)"] } ?? [])
        })
    }

    var done: [Agent] { agents.filter { finished.contains($0.id) } }

    /// The only ones there are, if they are one team. A lead brings in no more than have a dot each.
    var onlyTeam: Team? {
        let teams = Team.all(agents)
        return teams.count == 1 && !teams[0].helpers.isEmpty ? teams[0] : nil
    }

    func lead(of agent: Agent) -> Agent? { agent.leadId.flatMap { id in agents.first { $0.id == id } } }

    /// Of the agent that matters most. It is `sleeping` if none does anything.
    var mood: Mascot.Mood {
        [.waiting, .working, .idle].first { mood in agents.contains { $0.mood == mood } } ?? .sleeping
    }

    /// Whose character shows the mood. All that work take turns, and else it is the one it is about.
    func cast(_ mood: Mascot.Mood) -> [Provider] {
        let shown = mood == .cheering ? done : agents.filter { $0.mood == mood }
        let providers = shown.prefix(mood == .working ? shown.count : 1).map(\.provider)
        return Provider.allCases.filter(providers.contains)
    }
}

/// An agent with those that it has brought in for its task, if there are any.
struct Team: Identifiable {
    let lead: Agent
    let helpers: [Agent]

    var id: String { lead.id }
    var agents: [Agent] { [lead] + helpers }

    /// A helper whose lead is not among them stands for itself.
    static func all(_ agents: [Agent]) -> [Team] {
        let ids = Set(agents.map(\.id))
        return agents.filter { $0.leadId.map { !ids.contains($0) } ?? true }
            .map { lead in Team(lead: lead, helpers: agents.filter { $0.leadId == lead.id }) }
    }
}

struct Agent: Decodable, Equatable, Identifiable {
    let id: String
    /// The agent that brought it in.
    let leadId: String?
    let name: String
    let project: String
    let account: String
    let provider: Provider
    let task: String?
    let activity: String?
    let status: Status
    /// What it asks, in one line.
    let question: String?
    /// The same in full, if it can be answered here. Anything else is answered in its terminal.
    let ask: Ask?
    let waitingSince: String?
    let requests: [Request]

    var isWaiting: Bool { !requests.isEmpty || question != nil }
    var label: String { question != nil && requests.isEmpty ? "Has a question" : status.label }
    /// It can go on beside its question.
    var color: Color { isWaiting ? .waiting : status.color }

    var mood: Mascot.Mood {
        if isWaiting { return .waiting }
        if status.isWorking { return .working }
        return status == .waitingInput || status == .waitingApproval ? .idle : .sleeping
    }
}

struct Ask: Decodable, Equatable, Identifiable {
    let id: Int
    let text: String
    /// What to choose from. It would take the first one itself.
    let options: [String]
}

struct Request: Decodable, Equatable, Identifiable {
    let id: String
    let title: String
    let detail: String
    let reason: String?
}

enum Status: String, Decodable {
    case idle, starting, running, completed, failed, stopped
    case waitingApproval = "waiting_approval"
    case waitingInput = "waiting_input"

    var isWorking: Bool { self == .running || self == .starting }

    var label: String {
        switch self {
        case .idle: "Idle"
        case .starting: "Starting"
        case .running: "Running"
        case .waitingApproval: "Waiting for approval"
        case .waitingInput: "Waiting for input"
        case .completed: "Completed"
        case .failed: "Failed"
        case .stopped: "Stopped"
        }
    }

    var color: Color {
        switch self {
        case .starting, .running: .running
        case .waitingApproval, .waitingInput: .waiting
        case .failed: .failed
        case .completed: .ink
        case .idle, .stopped: .muted
        }
    }
}

/// The colors of the main window, from `src/styles.css`.
extension Color {
    static let ink = Color(hex: 0xFFF8EE)
    static let muted = Color(hex: 0xA9B1C3)
    static let faint = Color(hex: 0x838CA1)
    static let accent = Color(hex: 0x74DCFF)
    static let deep = Color(hex: 0x3B82FF)
    /// The core of the logo.
    static let core = Color(hex: 0xFF8347)
    static let crab = Color(hex: 0xDF7A60)
    static let running = Color(hex: 0x74DCFF)
    static let waiting = Color(hex: 0xFFC773)
    static let failed = Color(hex: 0xFF7A87)
    static let added = Color(hex: 0x7FE3AC)
    static let canvas = Color(hex: 0x05070C)

    init(hex: UInt32) {
        self.init(
            red: Double(hex >> 16 & 0xFF) / 255, green: Double(hex >> 8 & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }
}

enum Action: Int32 {
    case openApp, openAgent, approve, reject
    /// With the question and the number of the option.
    case answer
    /// These stay here in the island.
    case hide, seen
}

/// What the island shows and how far it is open.
@MainActor final class IslandModel: ObservableObject {
    /// `finished` is what was just done, with its results.
    enum Form { case pill, requests, finished, full }

    @Published var snapshot: Snapshot
    @Published private(set) var form = Form.pill
    /// False while it comes and goes.
    @Published private(set) var isPresent = false
    /// How often there was something to celebrate.
    @Published private(set) var bursts = 0
    /// The size of the camera housing, on a display that has one.
    let notch: CGSize?
    /// What the pointer does, for what follows it without SwiftUI drawing anything again.
    let touches = Touches()
    private let act: (Action, String) -> Void
    private var closing: Task<Void, Never>?
    private(set) var isHovered = false

    init(snapshot: Snapshot, notch: CGSize?, act: @escaping (Action, String) -> Void) {
        (self.snapshot, self.notch, self.act) = (snapshot, notch, act)
    }

    /// Until the person looks. A request comes first.
    var celebrates: Bool { form == .pill && cheers }
    /// The character does, also while the results are read.
    var cheers: Bool { (form == .pill || form == .finished) && snapshot.waiting.isEmpty && !snapshot.done.isEmpty }
    var mood: Mascot.Mood { cheers ? .cheering : snapshot.mood }
    /// It is up in the closed island while its agents are at it. Otherwise the logo is there.
    var hasMascotOnTop: Bool { form == .pill && [.working, .idle].contains(mood) }
    /// As large as fits beside the notch with its light.
    var logoHeight: CGFloat { notch.map { $0.height - 7 } ?? 24 }
    var headerHeight: CGFloat { notch?.height ?? (form == .pill ? Metrics.pillHeight : 34) }

    /// Opening waits a moment, so that passing by on the way to the menu bar opens nothing.
    func hover(_ inside: Bool) {
        isHovered = inside
        closing?.cancel()
        if inside, form == .pill {
            closing = after(.milliseconds(140)) { $0.open($0.celebrates ? .finished : .full) }
        } else if !inside, form != .pill {
            closing = after(.milliseconds(form == .requests ? 2500 : 350)) { $0.open(.pill) }
        }
    }

    func show(_ isPresent: Bool) {
        withAnimation(isPresent ? .spring(response: 0.5, dampingFraction: 0.7) : .easeIn(duration: 0.22)) {
            self.isPresent = isPresent
        }
    }

    func open(_ form: Form) {
        closing?.cancel()
        let wasRead = (self.form == .full || self.form == .finished) && form == .pill
        withAnimation(.spring(response: 0.36, dampingFraction: 0.84)) { self.form = form }
        if wasRead, !snapshot.finished.isEmpty { act(.seen, "") }
    }

    /// A request or question that nobody looks at closes again. The pill stays yellow until it
    /// is answered.
    func announceRequests() {
        guard form == .pill else { return }
        open(.requests)
        closing = after(.seconds(12)) { if !$0.isHovered { $0.open(.pill) } }
    }

    func perform(_ action: Action, _ id: String = "") {
        act(action, id)
        if action == .openApp || action == .openAgent { open(.pill) }
    }

    func update(_ next: Snapshot) {
        let isDone = form == .pill && !next.finished.isSubset(of: snapshot.finished)
        withAnimation(.spring(response: isDone ? 0.45 : 0.36, dampingFraction: isDone ? 0.5 : 0.84)) { snapshot = next }
        if isDone, next.waiting.isEmpty { bursts += 1 }
        // Everything in it was put away, or works again.
        if form == .finished, next.done.isEmpty { open(isHovered ? .full : .pill) }
        if form == .requests, next.waiting.isEmpty {
            closing?.cancel()
            closing = after(.milliseconds(500)) { $0.open(.pill) }
        }
    }

    private func after(_ delay: Duration, _ then: @escaping @MainActor (IslandModel) -> Void) -> Task<Void, Never> {
        Task { [weak self] in
            try? await Task.sleep(for: delay)
            if let self, !Task.isCancelled { then(self) }
        }
    }
}
