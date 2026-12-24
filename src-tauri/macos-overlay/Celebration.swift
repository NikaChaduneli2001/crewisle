import Combine
import SwiftUI

// What the island does when an agent is done. As with the crab, Core Animation plays it all, so
// it can go on until somebody looks without costing this process anything.

/// What the pointer does on the island, in the coordinates of its panel, from the top left.
enum Touch {
    case moved(CGPoint), pressed(CGPoint), left
}

typealias Touches = PassthroughSubject<Touch, Never>

extension CAAnimation {
    /// Loops that go on for long are drawn less often than the display could.
    func calm() { preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30) }
}

private extension NSView {
    /// From the panel's coordinates to those of this view.
    func here(_ point: CGPoint) -> CGPoint { convert(point, from: window?.contentView) }
}

// MARK: - Confetti

/// Thrown from both lower corners of the island each time `burst` goes up, and from wherever
/// the person presses.
struct Confetti: NSViewRepresentable {
    static let size = CGSize(width: 480, height: 300)
    /// How much of it is above the lower edge of the island.
    static let above: CGFloat = 60

    let burst: Int
    /// Of the island above it.
    let width: CGFloat
    let touches: Touches
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeNSView(context: Context) -> ConfettiView { ConfettiView(burst: burst, touches: touches) }
    func updateNSView(_ view: ConfettiView, context: Context) {
        view.isMoving = !reduceMotion
        view.show(burst, width: width)
    }
}

final class ConfettiView: NSView {
    var isMoving = true
    private var shown: Int
    private var pressing: AnyCancellable?
    private static let colors: [Color] = [.accent, .deep, .waiting, .core, .ink]
    private static let gravity: CGFloat = 300
    /// How much the air slows it down.
    private static let drag: CGFloat = 1.9

    init(burst: Int, touches: Touches) {
        shown = burst
        super.init(frame: .zero)
        wantsLayer = true
        pressing = touches.sink { [weak self] touch in
            if case .pressed(let point) = touch, let self { self.burst(24, from: self.here(point), towards: 0, force: 240) }
        }
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    func show(_ burst: Int, width: CGFloat) {
        guard burst != shown else { return }
        shown = burst
        let edge = bounds.maxY - Confetti.above
        for side in [-1.0, 1.0] as [CGFloat] {
            let corner = CGPoint(x: bounds.midX + side * (width / 2 - 14), y: edge + 8)
            self.burst(38, from: corner, towards: side, force: 260)
        }
    }

    /// `side` is where most of it flies: to the left, up, or to the right.
    private func burst(_ count: Int, from start: CGPoint, towards side: CGFloat, force: CGFloat) {
        guard isMoving else { return }
        for index in 0..<count {
            let angle = .pi / 2 - side * 0.25 + .random(in: -1.2...1.2)
            let speed = force * .random(in: 0.35...1)
            throwPaper(index, from: start, speed: CGVector(dx: cos(angle) * speed, dy: sin(angle) * speed))
        }
    }

    private func throwPaper(_ index: Int, from start: CGPoint, speed: CGVector) {
        let paper = CALayer()
        let isNear = index % 4 == 0
        let size = CGFloat.random(in: 3...5) * (isNear ? 1.5 : 1)
        // Squares like the crab's own pixels, strips and dots.
        paper.bounds.size = CGSize(width: size, height: index % 3 == 1 ? size * 2 : size)
        paper.cornerRadius = index % 3 == 2 ? size / 2 : 0
        paper.backgroundColor = NSColor(Self.colors[index % Self.colors.count]).cgColor
        paper.opacity = 0
        layer?.addSublayer(paper)

        let length = Double.random(in: 1.5...2.6)
        let flight = CAKeyframeAnimation(keyPath: "position")
        let sway = CGFloat.random(in: 3...10), phase = CGFloat.random(in: 0...6), weight = CGFloat.random(in: 0.7...1.2)
        flight.values = (0...24).map { step -> CGPoint in
            let time = CGFloat(step) / 24 * length
            // The air takes the speed of the throw, and then it sails down.
            let thrown = (1 - exp(-Self.drag * time)) / Self.drag
            let fall = Self.gravity * weight * (time - thrown) / Self.drag
            let swing = sway * sin(time * 5 + phase) * min(time, 1)
            return CGPoint(x: start.x + speed.dx * thrown + swing, y: start.y + speed.dy * thrown - fall)
        }
        let spin = CABasicAnimation(keyPath: "transform.rotation.z")
        (spin.fromValue, spin.toValue) = (Double.random(in: 0...3), Double.random(in: -9...9))
        // Turning over in the air makes it look like paper.
        let flutter = CABasicAnimation(keyPath: "transform.scale.x")
        (flutter.fromValue, flutter.toValue) = (1, -1)
        (flutter.duration, flutter.autoreverses, flutter.repeatCount) = (.random(in: 0.16...0.34), true, .infinity)
        let fade = CAKeyframeAnimation(keyPath: "opacity")
        (fade.values, fade.keyTimes) = ([1, 1, 0], [0, 0.7, 1])

        let all = CAAnimationGroup()
        all.animations = [flight, spin, flutter, fade]
        all.duration = length
        all.beginTime = CACurrentMediaTime() + .random(in: 0...0.3)
        CATransaction.begin()
        CATransaction.setCompletionBlock { paper.removeFromSuperlayer() }
        paper.add(all, forKey: "fly")
        CATransaction.commit()
    }
}

// MARK: - The edge

/// Colored light that runs around the edge of the island, and later rests there and breathes.
struct Aurora: NSViewRepresentable {
    let shape: UnevenRoundedRectangle
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeNSView(context: Context) -> AuroraView { AuroraView(isMoving: !reduceMotion) }
    func updateNSView(_ view: AuroraView, context: Context) { view.shape = shape }
}

final class AuroraView: NSView {
    var shape = UnevenRoundedRectangle() { didSet { needsLayout = true } }
    /// How far the glow reaches out of the island and into it.
    private static let reach: CGFloat = 14
    private let line = CAShapeLayer()
    /// The line, blurred.
    private let glow = CALayer()
    private let lights = [CAGradientLayer(), CAGradientLayer()]
    private let isMoving: Bool

    init(isMoving: Bool) {
        self.isMoving = isMoving
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = false
        (line.fillColor, line.strokeColor, line.lineWidth) = (nil, .black, 2)
        let colors: [Color] = [.accent, .deep, .accent, .waiting, .core, .waiting, .accent.opacity(0.35), .accent]
        for (light, mask) in zip(lights, [line, glow]) {
            light.type = .conic
            (light.startPoint, light.endPoint) = (CGPoint(x: 0.5, y: 0.5), CGPoint(x: 0.5, y: 0))
            light.colors = colors.map { NSColor($0).cgColor }
            let edge = CALayer()
            edge.mask = mask
            edge.addSublayer(light)
            layer?.addSublayer(edge)
        }
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func layout() {
        super.layout()
        guard bounds.width > 4, bounds.height > 4 else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        // SwiftUI counts from the top, a layer from the bottom.
        var flip = CGAffineTransform(translationX: 0, y: bounds.height).scaledBy(x: 1, y: -1)
        line.path = shape.path(in: bounds.insetBy(dx: 1, dy: 1)).cgPath.copy(using: &flip)
        line.frame = bounds
        glow.frame = bounds.insetBy(dx: -Self.reach, dy: -Self.reach)
        glow.contents = line.path.flatMap { blurred($0, size: glow.bounds.size) }
        let side = hypot(glow.bounds.width, glow.bounds.height)
        for light in lights {
            light.bounds.size = CGSize(width: side, height: side)
            light.position = CGPoint(x: bounds.midX, y: bounds.midY)
        }
        CATransaction.commit()
    }

    /// Drawn once for each size. Blurring in Core Animation would be done again for every picture.
    private func blurred(_ path: CGPath, size: CGSize) -> CGImage? {
        let context = CGContext(
            data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        context?.translateBy(x: Self.reach, y: Self.reach)
        context?.setLineWidth(2.5)
        context?.setShadow(offset: .zero, blur: Self.reach, color: .black)
        for _ in 0..<2 {
            context?.addPath(path)
            context?.strokePath()
        }
        return context?.makeImage()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil, isMoving, line.animation(forKey: "draw") == nil else { return }
        let draw = CABasicAnimation(keyPath: "strokeEnd")
        (draw.fromValue, draw.toValue, draw.duration) = (0, 1, 0.9)
        draw.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        line.add(draw, forKey: "draw")
        for light in lights {
            let turn = CABasicAnimation(keyPath: "transform.rotation.z")
            (turn.fromValue, turn.toValue, turn.duration) = (0, -2 * Double.pi, 5)
            // For a minute. It costs the most of all this, and nobody may come for hours.
            turn.repeatCount = 12
            turn.calm()
            light.add(turn, forKey: "turn")
        }
        let start = CACurrentMediaTime() + 0.6
        let appear = CABasicAnimation(keyPath: "opacity")
        (appear.fromValue, appear.toValue, appear.duration) = (0, 1, 0.5)
        (appear.beginTime, appear.fillMode) = (start, .backwards)
        glow.add(appear, forKey: "appear")
        let breathe = CABasicAnimation(keyPath: "opacity")
        (breathe.fromValue, breathe.toValue, breathe.duration, breathe.beginTime) = (1, 0.45, 1.6, start + 0.5)
        (breathe.autoreverses, breathe.repeatCount, breathe.isRemovedOnCompletion) = (true, .infinity, false)
        breathe.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        breathe.calm()
        glow.add(breathe, forKey: "breathe")
    }
}

// MARK: - The mark

/// A check mark that pops up, draws itself and sends out two rings.
struct DoneMark: NSViewRepresentable {
    static let side: CGFloat = 24
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeNSView(context: Context) -> DoneMarkView { DoneMarkView(isMoving: !reduceMotion) }
    func updateNSView(_ view: DoneMarkView, context: Context) {}
}

final class DoneMarkView: NSView {
    private let disc = CALayer()
    private let check = CAShapeLayer()
    private let rings = (0..<2).map { _ in CAShapeLayer() }
    private let isMoving: Bool

    init(isMoving: Bool) {
        self.isMoving = isMoving
        super.init(frame: CGRect(x: 0, y: 0, width: DoneMark.side, height: DoneMark.side))
        wantsLayer = true
        layer?.masksToBounds = false
        let frame = bounds, color = NSColor(.deep).cgColor
        for ring in rings {
            ring.frame = frame
            ring.path = CGPath(ellipseIn: frame, transform: nil)
            (ring.fillColor, ring.strokeColor, ring.lineWidth, ring.opacity) = (nil, color, 1.5, 0)
            layer?.addSublayer(ring)
        }
        (disc.frame, disc.backgroundColor, disc.cornerRadius) = (frame, color, frame.width / 2)
        layer?.addSublayer(disc)
        let line = CGMutablePath()
        line.addLines(between: [CGPoint(x: 7, y: 12), CGPoint(x: 10.5, y: 8.2), CGPoint(x: 17, y: 15.8)])
        (check.frame, check.path, check.fillColor) = (frame, line, nil)
        (check.strokeColor, check.lineWidth, check.lineCap, check.lineJoin) = (NSColor(.canvas).cgColor, 2.6, .round, .round)
        disc.addSublayer(check)
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil, isMoving, disc.animation(forKey: "pop") == nil else { return }
        let start = CACurrentMediaTime() + 0.25
        let pop = CASpringAnimation(keyPath: "transform.scale")
        (pop.fromValue, pop.toValue, pop.damping, pop.stiffness, pop.mass) = (0.01, 1, 9, 260, 0.8)
        (pop.beginTime, pop.duration, pop.fillMode) = (start, pop.settlingDuration, .backwards)
        disc.add(pop, forKey: "pop")
        let draw = CABasicAnimation(keyPath: "strokeEnd")
        (draw.fromValue, draw.toValue, draw.duration) = (0, 1, 0.35)
        (draw.beginTime, draw.fillMode) = (start + 0.2, .backwards)
        draw.timingFunction = CAMediaTimingFunction(name: .easeOut)
        check.add(draw, forKey: "draw")
        for (index, ring) in rings.enumerated() {
            let grow = CABasicAnimation(keyPath: "transform.scale")
            (grow.fromValue, grow.toValue) = (1, 2.4)
            let fade = CABasicAnimation(keyPath: "opacity")
            (fade.fromValue, fade.toValue) = (0.7, 0)
            let ripple = CAAnimationGroup()
            // It goes out once a while, with a pause as long as the group is longer than its parts.
            (grow.duration, fade.duration, ripple.duration) = (1.3, 1.3, 3.6)
            (ripple.animations, ripple.repeatCount, ripple.isRemovedOnCompletion) = ([grow, fade], .infinity, false)
            ripple.beginTime = start + 0.2 + Double(index) * 0.35
            ripple.calm()
            ring.add(ripple, forKey: "ripple")
        }
    }
}

// MARK: - The light under the pointer

struct Spotlight: NSViewRepresentable {
    let touches: Touches

    func makeNSView(context: Context) -> SpotlightView { SpotlightView(touches: touches) }
    func updateNSView(_ view: SpotlightView, context: Context) {}
}

final class SpotlightView: NSView {
    private let light = CAGradientLayer()
    private var moving: AnyCancellable?

    init(touches: Touches) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = true
        light.type = .radial
        (light.startPoint, light.endPoint) = (CGPoint(x: 0.5, y: 0.5), CGPoint(x: 1, y: 1))
        light.colors = [0.3, 0.1, 0].map { NSColor(Color.deep.opacity($0)).cgColor }
        light.bounds.size = CGSize(width: 340, height: 340)
        light.opacity = 0
        layer?.addSublayer(light)
        moving = touches.sink { [weak self] touch in
            guard let self, case .moved(let point) = touch else { return }
            CATransaction.begin()
            CATransaction.setAnimationDuration(self.light.opacity == 0 ? 0 : 0.18)
            self.light.position = self.here(point)
            CATransaction.commit()
            self.light.opacity = 1
        }
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
