import Combine
import SwiftUI

/// The character of whoever's agents these are. It walks and thinks while they work, comes down
/// to wait beside whatever needs an answer, and cheers when one is done. In the list each agent
/// has one of its own, which stays on its spot and sleeps when there is nothing to do.
/// Where it cheers with room around it, it runs after the pointer and leaps when it is pressed.
struct Mascot: NSViewRepresentable {
    enum Mood { case working, waiting, cheering, idle, sleeping }

    /// Room for a character and the few steps it takes to either side.
    nonisolated static let size = CGSize(width: 52, height: 20)

    let mood: Mood
    /// Who shows it. Several take turns while they work.
    let cast: [Provider]
    var roams = true
    var touches: Touches?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeNSView(context: Context) -> MascotView { MascotView(roams: roams, touches: touches) }
    func updateNSView(_ view: MascotView, context: Context) { view.show(mood, cast, isMoving: !reduceMotion) }
}

/// Core Animation plays every loop by itself, so a walking character costs this process nothing.
final class MascotView: NSView {
    /// Everything is drawn in units of the smallest one, and grows with the height of the view.
    private let stage = CALayer()
    private let body = CALayer()
    /// Turns within its body, which moves.
    private let figure = CALayer()
    private let thoughts = (0..<3).map { _ in CALayer() }
    private let sign = CALayer()
    private let roams: Bool
    private var shown: (mood: Mascot.Mood, cast: [Provider], isMoving: Bool)?
    /// Wide enough to run about.
    private var isWide = false
    /// Where it is or runs to, when it cheers.
    private var goal: CGFloat = 0
    private var isRunning = false
    private var runs = 0
    private var touching: AnyCancellable?

    nonisolated static let figureSize = CGSize(width: 32, height: 20)
    private static let steps = Mascot.size.width - figureSize.width

    init(roams: Bool, touches: Touches?) {
        self.roams = roams
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = false
        for pixels in [figure, sign] { pixels.magnificationFilter = .nearest }
        figure.minificationFilter = .trilinear
        for corner in [stage, body, sign] { corner.anchorPoint = .zero }
        layer?.addSublayer(stage)
        body.bounds.size = Self.figureSize
        figure.frame = body.bounds
        body.addSublayer(figure)
        stage.addSublayer(body)
        for (index, dot) in thoughts.enumerated() {
            dot.frame = CGRect(x: 36 + CGFloat(index) * 5, y: 12, width: 3, height: 3)
            stage.addSublayer(dot)
        }
        stage.addSublayer(sign)
        touching = touches?.sink { [weak self] in self?.feel($0) }
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        // Core Animation drops running animations when a view leaves its window.
        if window != nil, let shown {
            self.shown = nil
            show(shown.mood, shown.cast, isMoving: shown.isMoving)
        }
    }

    private var scale: CGFloat { max(bounds.height / Mascot.size.height, 0.1) }

    override func layout() {
        super.layout()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        stage.setAffineTransform(CGAffineTransform(scaleX: scale, y: scale))
        CATransaction.commit()
        let isWide = bounds.width / scale > 2 * Mascot.size.width
        guard isWide != self.isWide else { return }
        self.isWide = isWide
        if let shown, shown.mood == .cheering {
            self.shown = nil
            show(.cheering, shown.cast, isMoving: shown.isMoving)
        }
    }

    func show(_ mood: Mascot.Mood, _ cast: [Provider], isMoving: Bool) {
        if let shown, shown == (mood, cast, isMoving) { return }
        shown = (mood, cast, isMoving)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        for part in [body, figure, sign] + thoughts { part.removeAllAnimations() }
        runs += 1
        isRunning = false
        for part in [sign] + thoughts { part.opacity = 0 }
        for dot in thoughts { dot.backgroundColor = NSColor(.muted).cgColor }
        goal = isWide ? (bounds.width / scale - Self.figureSize.width) / 2 : Self.steps / 2
        body.position = CGPoint(x: mood == .working && roams ? 0 : mood == .cheering ? goal : Self.steps / 2, y: 0)
        figure.contents = image(mood == .sleeping ? .asleep : .standing)

        switch mood {
        case .working:
            if !roams {
                if isMoving { walkOnTheSpot() }
            } else if isMoving {
                walkAndThink(cast)
            } else {
                for dot in thoughts { dot.opacity = 1 }
            }
        case .waiting:
            place(Glyph.exclamation, color: .waiting, at: CGPoint(x: 46, y: 6))
            sign.opacity = 1
            if isMoving { hopAndWave() }
        case .cheering:
            figure.contents = image(.cheering)
            if isMoving { jumpAndDance() }
        case .sleeping:
            if isMoving { breathe() }
        case .idle:
            if isMoving { pose([(0, .standing), (3.8, .blinking), (3.95, .standing)], 4.2) }
        }
    }

    /// Of the first in the cast, who is the only one unless they walk.
    private func image(_ pose: Pose) -> CGImage { pose.image(of: shown?.cast.first ?? .claude) }

    private func pose(_ poses: [(Double, Pose)], _ length: Double) {
        loop(figure, "contents", poses.map { ($0, image($1)) }, length)
    }

    private func place(_ glyph: [String], color: Color, at position: CGPoint) {
        sign.contents = Pixels.image(glyph, color: NSColor(color))
        sign.bounds.size = CGSize(width: CGFloat(glyph[0].count) * 2, height: CGFloat(glyph.count) * 2)
        sign.position = position
    }

    /// To the right, a look around, back to the left, and then a thought. If there are several,
    /// one leaves through the top afterwards and the next one comes in there.
    private func walkAndThink(_ cast: [Provider]) {
        let (stride, length) = (0.15, 9.0)
        let walks = [(from: 0.0, to: 1.8), (from: 3.2, to: 5.0)]
        var poses: [(Double, Pose)] = []
        for walk in walks {
            for step in 0..<Int((walk.to - walk.from) / stride) {
                poses.append((walk.from + Double(step) * stride, step % 2 == 0 ? .leftStep : .rightStep))
            }
            poses += [(walk.to, .standing), (walk.to + 0.6, .blinking), (walk.to + 0.75, .standing)]
        }
        poses += [(7.2, .blinking), (7.35, .standing)]
        let turns = cast.enumerated().flatMap { turn, provider in
            poses.map { (Double(turn) * length + $0, $1.image(of: provider)) }
        }
        loop(figure, "contents", turns, length * Double(cast.count))

        let path = CAKeyframeAnimation(keyPath: "position.x")
        path.values = [0, Self.steps, Self.steps, 0, 0]
        path.keyTimes = [0, 1.8, 3.2, 5.0, length].map { NSNumber(value: $0 / length) }
        play(path, on: body, length)
        if cast.count > 1 {
            let change = CAKeyframeAnimation(keyPath: "position.y")
            change.values = [26, 0, 0, 26]
            change.keyTimes = [0, 0.35, 8.72, length].map { NSNumber(value: $0 / length) }
            change.timingFunctions = [.easeOut, .linear, .easeIn].map { CAMediaTimingFunction(name: $0) }
            play(change, on: body, length)
        }

        for (index, dot) in thoughts.enumerated() {
            let start = 5.4 + Double(index) * 0.35
            loop(dot, "opacity", [(0, 0), (start, 1), (6.9, 0), (6.95 + Double(index) * 0.35, 1), (8.7, 0)], length)
        }
    }

    private func walkOnTheSpot() {
        let steps = (0..<16).map { (Double($0) * 0.15, $0 % 2 == 0 ? Pose.leftStep : .rightStep) }
        pose(steps + [(2.4, .standing), (2.9, .blinking), (3.05, .standing)], 3.6)
    }

    private func hopAndWave() {
        pose([(0, .standing), (0.9, .waving), (1.1, .standing), (1.3, .waving), (1.5, .standing), (2.3, .blinking), (2.45, .standing)], 2.8)
        let hop = CAKeyframeAnimation(keyPath: "position.y")
        hop.values = [0, 4, 0, 3, 0, 0]
        hop.keyTimes = [0, 0.05, 0.1, 0.14, 0.18, 1]
        hop.timingFunctions = [.easeOut, .easeIn, .easeOut, .easeIn, .linear].map { CAMediaTimingFunction(name: $0) }
        play(hop, on: body, 2.8)
        loop(sign, "opacity", [(0, 1), (2.0, 0.25), (2.4, 1)], 2.8)
    }

    /// Two jumps with both arms up, a few steps to either side, and a breath before it starts over.
    private func jumpAndDance() {
        let length = 3.6
        let middle = goal
        var poses: [(Double, Pose)] = [(0, .cheering), (0.4, .standing), (0.5, .cheering), (0.9, .standing)]
        for step in 0..<8 { poses.append((1.3 + Double(step) * 0.16, step % 2 == 0 ? .waving : .cheering)) }
        poses += [(2.6, .standing), (3.0, .blinking), (3.15, .standing)]
        pose(poses, length)

        let jump = CAKeyframeAnimation(keyPath: "position.y")
        jump.values = [0, 8, 0, 0, 6, 0, 0]
        jump.keyTimes = [0, 0.2, 0.4, 0.5, 0.7, 0.9, length].map { NSNumber(value: $0 / length) }
        jump.timingFunctions = [.easeOut, .easeIn, .linear, .easeOut, .easeIn, .linear].map { CAMediaTimingFunction(name: $0) }
        play(jump, on: body, length)
        let sway = CAKeyframeAnimation(keyPath: "position.x")
        sway.values = [middle, middle, middle - 4, middle + 4, middle - 4, middle + 4, middle, middle]
        sway.keyTimes = [0, 1.3, 1.46, 1.78, 2.1, 2.42, 2.6, length].map { NSNumber(value: $0 / length) }
        play(sway, on: body, length)

        // The three dots fly off as sparks.
        for (index, (dot, color)) in zip(thoughts, [Color.accent, .waiting, .deep]).enumerated() {
            dot.backgroundColor = NSColor(color).cgColor
            let side = CGFloat(index - 1)
            let flight = CAKeyframeAnimation(keyPath: "position")
            flight.values = [
                CGPoint(x: middle + 16, y: 14), CGPoint(x: middle + 16 + side * 18, y: 24 + (index == 1 ? 3 : 0)),
                CGPoint(x: middle + 16 + side * 24, y: 12), CGPoint(x: middle + 16 + side * 24, y: 12),
            ]
            flight.keyTimes = [0, 0.3, 0.8, length].map { NSNumber(value: $0 / length) }
            play(flight, on: dot, length)
            loop(dot, "opacity", [(0, 0), (0.08, 1), (0.6, 0.5), (0.75, 0)], length)
        }
    }

    private func feel(_ touch: Touch) {
        guard let shown, shown.mood == .cheering, shown.isMoving, isWide else { return }
        switch touch {
        case .moved(let point):
            let room = bounds.width / scale - Self.figureSize.width
            let target = min(max(convert(point, from: window?.contentView).x / scale - Self.figureSize.width / 2, 0), room)
            if abs(target - goal) > 7 { run(to: target) }
        case .pressed: leap()
        case .left: break
        }
    }

    private func run(to target: CGFloat) {
        let from = body.presentation()?.position.x ?? body.position.x
        goal = target
        runs += 1
        let run = runs
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        CATransaction.setCompletionBlock { [weak self] in
            // Another run, or another mood, may have begun meanwhile.
            guard let self, self.runs == run else { return }
            self.isRunning = false
            self.figure.contents = self.image(.cheering)
            self.jumpAndDance()
        }
        if !isRunning {
            isRunning = true
            for key in ["position.x", "position.y"] { body.removeAnimation(forKey: key) }
            for dot in thoughts { dot.removeAllAnimations() }
            pose([(0, .leftStep), (0.09, .rightStep)], 0.18)
        }
        body.position.x = target
        let way = CABasicAnimation(keyPath: "position.x")
        (way.fromValue, way.toValue) = (from, target)
        way.duration = max(0.15, abs(target - from) / 170)
        way.timingFunction = CAMediaTimingFunction(name: .easeOut)
        body.add(way, forKey: "position.x")
        CATransaction.commit()
    }

    /// A somersault, on top of whatever it is doing.
    private func leap() {
        let up = CAKeyframeAnimation(keyPath: "position.y")
        (up.values, up.keyTimes, up.duration, up.isAdditive) = ([0, 15, 0, 3, 0], [0, 0.38, 0.76, 0.88, 1], 0.7, true)
        up.timingFunctions = [.easeOut, .easeIn, .easeOut, .easeIn].map { CAMediaTimingFunction(name: $0) }
        body.add(up, forKey: "leap")
        let turn = CABasicAnimation(keyPath: "transform.rotation.z")
        (turn.fromValue, turn.toValue, turn.duration) = (0, (Bool.random() ? 2 : -2) * Double.pi, 0.53)
        turn.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        figure.add(turn, forKey: "turn")
    }

    private func breathe() {
        let breath = CAKeyframeAnimation(keyPath: "transform.scale.y")
        breath.values = [1, 0.9, 1]
        play(breath, on: body, 3.2)
    }

    /// Repeats `frames`, each shown from its second on until the next one.
    private func loop(_ layer: CALayer, _ key: String, _ frames: [(Double, Any)], _ length: Double) {
        let animation = CAKeyframeAnimation(keyPath: key)
        animation.calculationMode = .discrete
        animation.values = frames.map(\.1)
        animation.keyTimes = (frames.map(\.0) + [length]).map { NSNumber(value: $0 / length) }
        play(animation, on: layer, length)
    }

    private func play(_ animation: CAAnimation, on layer: CALayer, _ length: Double) {
        animation.duration = length
        animation.repeatCount = .infinity
        animation.isRemovedOnCompletion = false
        animation.calm()
        layer.add(animation, forKey: (animation as? CAPropertyAnimation)?.keyPath)
    }
}

/// A place where the character can be. It goes to the one that matters most.
struct MascotSpot: Equatable {
    let rank: Int
    let place: Anchor<CGRect>

    struct Key: PreferenceKey {
        static let defaultValue: MascotSpot? = nil
        static func reduce(value: inout MascotSpot?, nextValue: () -> MascotSpot?) {
            guard let next = nextValue() else { return }
            if value.map({ next.rank > $0.rank }) ?? true { value = next }
        }
    }

    /// Without a width it is as wide as there is room.
    static func view(rank: Int, width: CGFloat? = Mascot.size.width, height: CGFloat = Mascot.size.height) -> some View {
        Color.clear
            .frame(maxWidth: width ?? .infinity)
            .frame(width: width, height: height)
            .anchorPreference(key: Key.self, value: .bounds) { MascotSpot(rank: rank, place: $0) }
    }
}
