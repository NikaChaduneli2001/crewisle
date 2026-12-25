import SwiftUI

enum Metrics {
    /// Its buttons fit beside the widest notch.
    static let openWidth: CGFloat = 544
    static let listHeight: CGFloat = 400
    /// Room around the island for its shadow.
    static let margin: CGFloat = 28
    /// The same to the left and right, where confetti flies.
    static let side: CGFloat = 100
    static let pillHeight: CGFloat = 30
    /// Between the top of a display without a notch and its island.
    static let gap: CGFloat = 2
}

struct IslandView: View {
    @ObservedObject var model: IslandModel
    /// Tells the panel where the island is, in its own coordinates.
    let onLayout: (CGRect) -> Void

    private var isOpen: Bool { model.form != .pill }

    private var shape: UnevenRoundedRectangle {
        let isTall = !model.snapshot.waiting.isEmpty || model.celebrates
        let bottom: CGFloat = isOpen || model.celebrates ? 22 : isTall ? 16 : model.notch == nil ? Metrics.pillHeight / 2 : 11
        let top: CGFloat = model.notch == nil ? bottom : 0
        return UnevenRoundedRectangle(
            topLeadingRadius: top, bottomLeadingRadius: bottom, bottomTrailingRadius: bottom, topTrailingRadius: top,
            style: .continuous)
    }

    var body: some View {
        VStack(spacing: 0) {
            // Without a notch there is nothing to say above what is said already.
            if model.notch != nil || !model.celebrates { Header(model: model) }
            if isOpen {
                AgentList(model: model).transition(.opacity)
            } else if let first = model.snapshot.waiting.first {
                Lookout(first: first, agents: model.snapshot.waiting)
                    .onTapGesture { model.open(.full) }
                    .transition(.opacity)
            } else if model.celebrates {
                DoneCard(agents: model.snapshot.done).padding(.top, model.notch == nil ? 6 : 0).onTapGesture { model.open(.finished) }.transition(.opacity)
            }
        }
        .frame(width: isOpen ? Metrics.openWidth : nil)
        .overlayPreferenceValue(MascotSpot.Key.self) { spot in
            GeometryReader { proxy in
                if let spot {
                    let place = proxy[spot.place]
                    Mascot(mood: model.mood, cast: model.snapshot.cast(model.mood), touches: model.touches)
                        .frame(width: place.width, height: place.height)
                        .position(x: place.midX, y: place.midY)
                        // It climbs up into the island, and back down out of it.
                        .offset(y: model.isPresent ? 0 : 36)
                        // The list can be scrolled, and it is not a part of it.
                        .opacity(isOpen && place.minY < model.headerHeight ? 0 : 1)
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .background {
            if model.form == .finished { Spotlight(touches: model.touches).transition(.opacity) }
        }
        .background(shape.fill(.black))
        .clipShape(shape)
        .overlay(shape.strokeBorder(.white.opacity(isOpen || model.notch == nil ? 0.1 : 0), lineWidth: 0.5))
        .overlay { if model.cheers { Aurora(shape: shape).allowsHitTesting(false).transition(.opacity) } }
        .overlay {
            GeometryReader { proxy in
                Confetti(burst: model.bursts, width: proxy.size.width, touches: model.touches)
                    .frame(width: Confetti.size.width, height: Confetti.size.height)
                    .position(x: proxy.size.width / 2, y: proxy.size.height + Confetti.size.height / 2 - Confetti.above)
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .opacity(model.isPresent ? 1 : 0)
        .shadow(color: .black.opacity(isOpen ? 0.45 : 0), radius: 14, y: 6)
        .background(
            GeometryReader { proxy in
                let frame = proxy.frame(in: .global)
                Color.clear.onAppear { onLayout(frame) }.onChange(of: frame) { onLayout($0) }
            }
        )
        .padding(.top, model.notch == nil ? Metrics.gap : 0)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .environment(\.colorScheme, .dark)
    }
}

/// Under the closed island when an agent is done, until the person looks.
private struct DoneCard: View {
    let agents: [Agent]

    private var title: String { agents.count == 1 ? "\(agents[0].name) is done" : "\(agents.count) agents are done" }
    private var detail: String? {
        agents.count == 1 ? agents[0].task ?? agents[0].activity : agents.map(\.name).joined(separator: ", ")
    }

    var body: some View {
        HStack(spacing: 10) {
            MascotSpot.view(rank: 1, width: 78, height: 30)
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.system(size: 13, weight: .semibold)).foregroundStyle(Color.ink)
                if let detail { Text(detail).font(.system(size: 11.5)).foregroundStyle(Color.muted) }
            }
            .lineLimit(1)
            .frame(maxWidth: 210, alignment: .leading)
            // It pops up again for each one more.
            DoneMark().frame(width: DoneMark.side, height: DoneMark.side).id(agents.count).padding(.leading, 4)
        }
        .fixedSize()
        .padding(.leading, 12).padding(.trailing, 18).padding(.top, 6).padding(.bottom, 13)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}

/// Under the closed island while something needs an answer. The character has come down here.
private struct Lookout: View {
    let first: Agent
    let agents: [Agent]

    private var text: String {
        if agents.count == 1 { return first.requests.isEmpty ? "\(first.name) has a question" : "\(first.name) needs your OK" }
        let what = agents.allSatisfy { $0.question == nil } ? "need your OK" : "wait for you"
        return "\(first.name) and \(agents.count - 1) more \(what)"
    }

    var body: some View {
        HStack(spacing: 6) {
            MascotSpot.view(rank: 1)
            Text(text)
                .font(.system(size: 12, weight: .medium)).foregroundStyle(Color.ink).lineLimit(1)
        }
        .frame(maxWidth: 270)
        .fixedSize()
        .padding(.horizontal, 14).padding(.top, 4).padding(.bottom, 8)
        .contentShape(Rectangle())
    }
}

/// The whole island while it is closed, and its top edge while it is open. Nothing can be
/// seen behind a notch, so its two halves stay on either side of it.
private struct Header: View {
    @ObservedObject var model: IslandModel

    private var isOpen: Bool { model.form != .pill }
    private var count: Int { model.snapshot.agents.count }
    private var waiting: Int { model.snapshot.waiting.count }
    /// What there is on either side of the notch while it is closed.
    private var side: CGFloat? { model.notch == nil || isOpen ? nil : Logo.width(for: model.logoHeight) + 14 }

    var body: some View {
        HStack(spacing: model.notch == nil && !isOpen && count > 0 ? 8 : 0) {
            HStack(spacing: 8) {
                if model.hasMascotOnTop {
                    MascotSpot.view(rank: 0)
                } else {
                    Logo(touches: model.touches).frame(width: Logo.width(for: model.logoHeight), height: model.logoHeight)
                        .transition(.scale(scale: 0.5).combined(with: .opacity))
                }
                if isOpen, count > 0 {
                    Text(summary).foregroundStyle(Color.muted).lineLimit(1).transition(.opacity)
                }
            }
            .frame(width: side)
            if isOpen { Spacer(minLength: model.notch?.width ?? 0) } else if let notch = model.notch { Color.clear.frame(width: notch.width) }
            HStack(spacing: 6) {
                if isOpen {
                    HStack(spacing: 14) {
                        if model.form == .finished { Button("Show all") { model.open(.full) } }
                        Button("Open app") { model.perform(.openApp) }
                    }
                    .buttonStyle(.plain).foregroundStyle(Color.muted).lineLimit(1).transition(.opacity)
                } else {
                    if waiting > 0 {
                        Text("\(waiting)")
                            .foregroundStyle(.black).padding(.horizontal, 5).frame(minWidth: 16, minHeight: 16)
                            .background(Capsule().fill(Color.waiting))
                    }
                    if count > 0 { Text("\(count)").foregroundStyle(Color.ink) }
                }
            }
            .frame(width: side)
        }
        .font(.system(size: isOpen ? 11.5 : 12, weight: isOpen ? .regular : .semibold).monospacedDigit())
        .padding(.horizontal, isOpen ? 16 : model.notch == nil ? 11 : 0)
        .frame(height: model.headerHeight)
        .contentShape(Rectangle())
        .onTapGesture { model.open(model.form == .full ? .pill : .full) }
        .accessibilityElement(children: isOpen ? .contain : .ignore)
        .accessibilityLabel("Crewisle. \(summary)")
        .accessibilityAddTraits(isOpen ? [] : .isButton)
    }

    private var summary: String {
        let questions = model.snapshot.waiting.filter { $0.requests.isEmpty }.count
        if questions > 0, questions == waiting { return questions == 1 ? "1 question" : "\(questions) questions" }
        if waiting > 0 { return questions == 0 ? "\(waiting) to approve" : "\(waiting) wait for you" }
        if !model.snapshot.done.isEmpty { return "\(model.snapshot.done.count) done" }
        return count == 0 ? "No agents" : count == 1 ? "1 agent" : "\(count) agents"
    }
}

private struct AgentList: View {
    @ObservedObject var model: IslandModel
    @State private var height: CGFloat = 0

    /// Agents by project. Those that wait for an answer come first, then those that were just done.
    private var groups: [(project: String, agents: [Agent])] {
        let finished = model.snapshot.finished
        let shown = switch model.form {
        case .requests: model.snapshot.waiting
        case .finished: model.snapshot.agents.filter { $0.isWaiting || finished.contains($0.id) }
        case .pill, .full: model.snapshot.agents
        }
        let place = { (agent: Agent) in agent.isWaiting ? 0 : finished.contains(agent.id) ? 1 : 2 }
        return Dictionary(grouping: shown, by: \.project)
            .map { (project: $0.key, agents: $0.value.sorted { (place($0), $0.name) < (place($1), $1.name) }) }
            .sorted { (place($0.agents[0]), $0.project) < (place($1.agents[0]), $1.project) }
    }

    var body: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 10) {
                if model.snapshot.agents.isEmpty {
                    Text(model.snapshot.hidden == 0 ? "No agents are running" : "Finished agents are hidden until they work again")
                        .foregroundStyle(Color.muted).padding(.horizontal, 8).padding(.vertical, 6)
                }
                ForEach(groups, id: \.project) { group in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(group.project)
                            .font(.system(size: 11)).foregroundStyle(Color.faint).lineLimit(1).padding(.horizontal, 8)
                        ForEach(group.agents) {
                            AgentRow(
                                agent: $0, isNews: model.snapshot.finished.contains($0.id),
                                isFirst: $0.id == model.snapshot.waiting.first?.id,
                                lines: model.form == .finished ? 4 : 1, act: model.perform)
                        }
                    }
                }
                if model.form == .finished, model.cheers { Playground(touches: model.touches) }
            }
            .padding(.horizontal, 8).padding(.top, 4).padding(.bottom, 10)
            .background(
                GeometryReader { proxy in
                    Color.clear.onAppear { height = proxy.size.height }.onChange(of: proxy.size.height) { height = $0 }
                })
        }
        .frame(height: min(height, Metrics.listHeight))
        .font(.system(size: 12.5))
    }
}

private struct AgentRow: View {
    let agent: Agent
    /// It was done since the person last looked.
    let isNews: Bool
    /// The first that waits for an answer. The character that came down to it is its icon.
    let isFirst: Bool
    /// How much of its last words there is room for.
    let lines: Int
    let act: (Action, String) -> Void
    @State private var isHovered = false

    private var canHide: Bool { isHovered && agent.status == .completed }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button { act(.openAgent, agent.id) } label: {
                HStack(alignment: .top, spacing: 12) {
                    icon
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 8) {
                            Text(agent.name).fontWeight(.medium).foregroundStyle(Color.ink)
                            Text(agent.account).foregroundStyle(Color.faint)
                            Spacer(minLength: 8)
                            Circle().fill(agent.status.color).frame(width: 6, height: 6)
                            HStack(spacing: 0) {
                                Text(agent.label)
                                if let since = agent.waitingSince { WaitingTime(since: since) }
                            }
                            .foregroundStyle(agent.status.color).layoutPriority(1)
                        }
                        .padding(.trailing, canHide ? 24 : 0)
                        if let task = agent.task { Text(task).foregroundStyle(Color.muted) }
                        if let activity = agent.activity, !agent.isWaiting {
                            Text(activity).foregroundStyle(lines > 1 ? Color.muted : Color.faint).lineLimit(lines)
                                .multilineTextAlignment(.leading)
                        }
                    }
                    .lineLimit(1)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens its terminal")
            ForEach(agent.requests) { RequestCard(request: $0, agentName: agent.name, act: act) }
            if let question = agent.question {
                QuestionCard(question: question, agentName: agent.name) { act(.openAgent, agent.id) }
            }
        }
        .padding(.horizontal, 8).padding(.vertical, 7)
        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(background))
        .overlay(alignment: .topTrailing) {
            if canHide {
                HideButton(name: agent.name) { act(.hide, agent.id) }.padding(.top, 5).padding(.trailing, 6).transition(.opacity)
            }
        }
        .onHover { inside in withAnimation(.easeOut(duration: 0.12)) { isHovered = inside } }
    }

    /// The character of whose agent it is. It has the room beside itself that its sign needs.
    private var icon: some View {
        Group {
            if isFirst {
                MascotSpot.view(rank: 2)
            } else {
                Mascot(mood: isNews ? .idle : agent.mood, cast: [agent.provider], roams: false)
                    .frame(width: Mascot.size.width, height: Mascot.size.height)
            }
        }
        .frame(width: MascotView.figureSize.width)
        .padding(.top, 2)
        .accessibilityElement()
        .accessibilityLabel(agent.provider.name)
    }

    private var background: Color {
        if agent.isWaiting { return .waiting.opacity(0.1) }
        if isNews { return .running.opacity(isHovered ? 0.2 : 0.12) }
        return .white.opacity(isHovered ? 0.07 : 0)
    }
}

/// Where the character runs after the pointer. Pressing makes it leap and throws confetti.
private struct Playground: View {
    let touches: Touches

    var body: some View {
        MascotSpot.view(rank: 1, width: nil, height: 30)
            .padding(.horizontal, 8).padding(.top, 14)
            .contentShape(Rectangle())
            .onTapGesture(coordinateSpace: .global) { touches.send(.pressed($0)) }
            .accessibilityHidden(true)
    }
}

/// Puts a finished agent out of sight. Its session goes on, and it is back once it works.
private struct HideButton: View {
    let name: String
    let hide: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: hide) {
            Image(systemName: "xmark")
                .font(.system(size: 9, weight: .bold)).foregroundStyle(isHovered ? Color.ink : Color.muted)
                .frame(width: 20, height: 20)
                .background(Circle().fill(.white.opacity(isHovered ? 0.2 : 0.1)))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help("Hide until it works again")
        .accessibilityLabel("Hide \(name)")
    }
}

/// How long an agent has waited for the person, from the first full minute on.
private struct WaitingTime: View {
    let since: String

    var body: some View {
        if let start = try? Date(since, strategy: Self.format) {
            TimelineView(.periodic(from: start, by: 60)) { context in
                // The first turn of a timeline can be a moment too early for its minute.
                let minutes = Int((context.date.timeIntervalSince(start) + 1) / 60)
                if minutes > 0 { Text(minutes < 60 ? ", \(minutes) min" : ", \(minutes / 60) h \(minutes % 60) min") }
            }
        }
    }

    private static let format = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
}

/// Something that is answered in the agent's terminal, to which this leads.
private struct QuestionCard: View {
    let question: String
    let agentName: String
    let open: () -> Void

    var body: some View {
        HStack(alignment: .bottom, spacing: 12) {
            Text(question).fontWeight(.medium).foregroundStyle(Color.waiting).lineLimit(4)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, minHeight: 26, alignment: .leading)
            CardButton(title: "Answer in the terminal", foreground: .canvas, background: .ink, press: open)
                .accessibilityLabel("Answer \(agentName) in the terminal")
        }
    }
}

private struct CardButton: View {
    let title: String
    let foreground: Color
    let background: Color
    let press: () -> Void

    var body: some View {
        Button(action: press) {
            Text(title).fontWeight(.medium).foregroundStyle(foreground).lineLimit(1).fixedSize()
                .padding(.horizontal, 13).frame(height: 26)
                .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(background))
        }
        .buttonStyle(.plain)
    }
}

private struct RequestCard: View {
    let request: Request
    let agentName: String
    let act: (Action, String) -> Void
    /// The card can open under a pointer that was about to click something else.
    @State private var isArmed = false
    @State private var isSent = false

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(request.title).fontWeight(.medium).foregroundStyle(Color.waiting).layoutPriority(1)
                if let reason = request.reason { Text(reason).foregroundStyle(Color.muted) }
            }
            .lineLimit(1)
            if !request.detail.isEmpty {
                Text(request.detail)
                    .font(.system(size: 11.5, design: .monospaced)).foregroundStyle(Color.ink)
                    .lineLimit(6).truncationMode(.middle)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 9).padding(.vertical, 7)
                    .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Color.canvas))
            }
            HStack(spacing: 8) {
                Spacer()
                answer("Reject", .reject, foreground: .ink, background: .white.opacity(0.14))
                answer("Approve", .approve, foreground: .canvas, background: .ink)
            }
        }
        .task {
            try? await Task.sleep(for: .milliseconds(600))
            isArmed = true
        }
    }

    private func answer(_ title: String, _ action: Action, foreground: Color, background: Color) -> some View {
        CardButton(title: title, foreground: foreground, background: background) {
            isSent = true
            act(action, request.id)
        }
        .opacity(isArmed && !isSent ? 1 : 0.5)
        .allowsHitTesting(isArmed && !isSent)
        .accessibilityLabel("\(title) for \(agentName): \(request.title)")
    }
}
