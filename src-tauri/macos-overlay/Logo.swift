import Combine
import SwiftUI

/// The app's own logo: an island that is awake. It looks out of the real one while no character
/// is there, blinks, looks around, and follows the pointer when that is on the island.
struct Logo: NSViewRepresentable {
    /// What it is drawn in. It grows with the height of the view.
    nonisolated static let size = CGSize(width: 36, height: 20)

    static func width(for height: CGFloat) -> CGFloat { (height * size.width / size.height).rounded() }

    let touches: Touches
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeNSView(context: Context) -> LogoView { LogoView(touches: touches) }
    func updateNSView(_ view: LogoView, context: Context) { view.isMoving = !reduceMotion }
}

/// Each movement is a short one with a pause after it, in which nothing is drawn.
final class LogoView: NSView {
    var isMoving = false { didSet { if isMoving != oldValue { live() } } }
    private let stage = CALayer()
    private let eyes = CALayer()
    /// The left one and the right one.
    private let pair = [CAShapeLayer(), CAShapeLayer()]
    private var life: Task<Void, Never>?
    private var watching: AnyCancellable?
    /// Where it looks, from -1 to 1 to the right and up.
    private var gaze = CGPoint.zero
    /// The pointer is on the island, so it looks at that and not around.
    private var isWatching = false

    private static let middle = CGPoint(x: Logo.size.width / 2, y: Logo.size.height / 2)
    /// How far the light around it reaches.
    private static let glow: CGFloat = 3
    /// How far the eyes can move.
    private static let reach = CGSize(width: 6.6, height: 2.6)

    init(touches: Touches) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = false
        stage.anchorPoint = .zero
        let island = CALayer()
        island.frame = CGRect(origin: .zero, size: Logo.size).insetBy(dx: -Self.glow, dy: -Self.glow)
        island.contents = Self.island
        stage.addSublayer(island)
        eyes.position = Self.middle
        stage.addSublayer(eyes)
        layer?.addSublayer(stage)
        for (eye, side) in zip(pair, [-1.0, 1]) {
            eye.bounds.size = CGSize(width: 5, height: 8.6)
            eye.position.x = side * 5
            eye.path = CGPath(ellipseIn: eye.bounds, transform: nil)
            eye.fillColor = NSColor(Color(hex: 0xFFF8EE)).cgColor
            eyes.addSublayer(eye)
        }
        watching = touches.sink { [weak self] in self?.feel($0) }
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func layout() {
        super.layout()
        let scale = max(bounds.height / Logo.size.height, 0.1)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        stage.setAffineTransform(CGAffineTransform(scaleX: scale, y: scale))
        for eye in pair { eye.contentsScale = scale * (window?.backingScaleFactor ?? 2) }
        CATransaction.commit()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        live()
    }

    private func live() {
        life?.cancel()
        guard window != nil, isMoving else { return look(at: .zero, for: 0) }
        life = Task { [weak self] in
            while true {
                let isAside = self.map { !$0.isWatching && $0.gaze != .zero } ?? false
                try? await Task.sleep(for: .milliseconds(isAside ? .random(in: 500...1100) : .random(in: 800...2400)))
                guard !Task.isCancelled, let self else { return }
                self.doSomething()
            }
        }
    }

    private func doSomething() {
        if isWatching { return blink() }
        if gaze != .zero {
            // Now and then to the other side first, but it always comes back to the middle.
            guard Int.random(in: 0..<3) == 0 else { return look(at: .zero, for: 0.24) }
            // Eyes that turn far close on the way.
            blink()
            return glance(gaze.x > 0 ? -1 : 1)
        }
        switch Int.random(in: 0..<10) {
        case 0..<4: blink()
        case 4: blink(times: 2)
        default: glance(Bool.random() ? 1 : -1)
        }
    }

    private func glance(_ side: CGFloat) {
        look(at: CGPoint(x: side * .random(in: 0.6...1), y: .random(in: -0.8...0.8)), for: 0.24)
    }

    private func feel(_ touch: Touch) {
        guard isMoving else { return }
        switch touch {
        case .moved(let point):
            isWatching = true
            let pointer = convert(point, from: window?.contentView)
            let target = CGPoint(
                x: min(max((pointer.x - bounds.midX) / 90, -1), 1), y: min(max((pointer.y - bounds.midY) / 40, -1), 1))
            if hypot(target.x - gaze.x, target.y - gaze.y) > 0.06 { look(at: target, for: 0.14) }
        case .pressed: blink()
        case .left:
            isWatching = false
            look(at: .zero, for: 0.3)
        }
    }

    private func look(at target: CGPoint, for length: Double) {
        gaze = target
        CATransaction.begin()
        CATransaction.setAnimationDuration(length)
        CATransaction.setAnimationTimingFunction(CAMediaTimingFunction(name: .easeInEaseOut))
        eyes.position = CGPoint(x: Self.middle.x + target.x * Self.reach.width, y: Self.middle.y + target.y * Self.reach.height)
        // The one at the edge turns away from us.
        for (eye, side) in zip(pair, [-1.0, 1]) {
            eye.transform = CATransform3DMakeScale(1 - 0.22 * max(0, side * target.x), 1, 1)
        }
        CATransaction.commit()
    }

    private func blink(times: Float = 1) {
        let lid = CAKeyframeAnimation(keyPath: "transform.scale.y")
        (lid.values, lid.keyTimes) = ([1, 0.1, 0.1, 1], [0, 0.35, 0.5, 1])
        (lid.duration, lid.repeatCount) = (0.22, times)
        for eye in pair { eye.add(lid, forKey: "blink") }
    }

    /// Black as the real one, with the light of its work around it. The eyes are not in it.
    private static let island: CGImage = {
        let sharpness: CGFloat = 6
        let size = CGSize(width: Logo.size.width + 2 * glow, height: Logo.size.height + 2 * glow)
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        let context = CGContext(
            data: nil, width: Int(size.width * sharpness), height: Int(size.height * sharpness), bitsPerComponent: 8, bytesPerRow: 0,
            space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.scaleBy(x: sharpness, y: sharpness)
        let frame = CGRect(origin: .zero, size: size).insetBy(dx: glow + 0.65, dy: glow + 0.65)
        func pill(_ inset: CGFloat) -> CGPath {
            let frame = frame.insetBy(dx: inset, dy: inset)
            return CGPath(roundedRect: frame, cornerWidth: frame.height / 2, cornerHeight: frame.height / 2, transform: nil)
        }
        let colors = [0x74DCFF, 0x3B82FF, 0xFF8347, 0xFFC773].map { NSColor(Color(hex: $0)).cgColor }
        let light = CGGradient(colorsSpace: space, colors: colors as CFArray, locations: [0, 0.36, 0.6, 1])!
        /// A line of light along the edge.
        func shine(_ width: CGFloat, _ strength: CGFloat) {
            context.saveGState()
            context.setAlpha(strength)
            // What is between two pills. A stroked path would show its corners.
            context.addPath(pill(-width / 2))
            context.addPath(pill(width / 2))
            context.clip(using: .evenOdd)
            context.drawLinearGradient(
                light, start: CGPoint(x: frame.minX, y: frame.maxY), end: CGPoint(x: frame.maxX, y: frame.minY),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
            context.restoreGState()
        }
        // Many faint ones on top of each other fade out as light does.
        for width in stride(from: 2 * glow, to: 1.2, by: -0.3) { shine(width, 0.05) }
        context.addPath(pill(0))
        context.setFillColor(.black)
        context.fillPath()
        shine(1.2, 1)
        return context.makeImage()!
    }()
}
