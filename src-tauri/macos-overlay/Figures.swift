import SwiftUI

/// Whose agent it is. Each has a character of its own.
enum Provider: String, Decodable, CaseIterable {
    case claude, codex

    var name: String { self == .claude ? "Claude" : "Codex" }
}

@MainActor enum Pose {
    case standing, blinking, asleep, leftStep, rightStep, waving, cheering

    private static var drawn: [Provider: [Pose: CGImage]] = [:]

    func image(of provider: Provider) -> CGImage {
        if let image = Self.drawn[provider]?[self] { return image }
        let image = switch provider {
        case .claude: Crab.draw(self)
        case .codex: Cloud.draw(self)
        }
        Self.drawn[provider, default: [:]][self] = image
        return image
    }
}

/// Claude Code's crab, two points to a pixel, the way the terminal draws it.
@MainActor private enum Crab {
    static func draw(_ pose: Pose) -> CGImage {
        let hands = switch pose {
        case .waving: "..XXXXXXXXXXXX.X"
        case .cheering: "X.XXXXXXXXXXXX.X"
        default: "..XXXXXXXXXXXX.."
        }
        let head = ["..XXXXXXXXXXXX..", hands]
        let eyes = switch pose {
        case .blinking, .asleep: ["..XXXXXXXXXXXX..", "..XX.XXXXXX.XX.."]
        case .waving: ["..XX.XXXXXX.XXXX", "..XX.XXXXXX.XXXX"]
        case .cheering: ["XXXX.XXXXXX.XXXX", "XXXX.XXXXXX.XXXX"]
        default: ["..XX.XXXXXX.XX..", "..XX.XXXXXX.XX.."]
        }
        let arms = switch pose {
        case .waving: ["XXXXXXXXXXXXXX..", "XXXXXXXXXXXXXX.."]
        case .cheering: ["..XXXXXXXXXXXX..", "..XXXXXXXXXXXX.."]
        default: ["XXXXXXXXXXXXXXXX", "XXXXXXXXXXXXXXXX"]
        }
        let belly = ["..XXXXXXXXXXXX..", "..XXXXXXXXXXXX.."]
        let legs = switch pose {
        case .leftStep: ["...X.X....X.X...", ".....X......X..."]
        case .rightStep: ["...X.X....X.X...", "...X......X....."]
        default: ["...X.X....X.X...", "...X.X....X.X..."]
        }
        return Pixels.image(head + eyes + arms + belly + legs, color: NSColor(.crab))
    }
}

/// Codex's mark, up on two legs. Its prompt is the face, and the cursor blinks.
@MainActor private enum Cloud {
    /// Pixels to a point of the smallest one, enough for the largest on a Retina display.
    private static let sharpness: CGFloat = 4

    static func draw(_ pose: Pose) -> CGImage {
        let size = MascotView.figureSize
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        let context = CGContext(
            data: nil, width: Int(size.width * sharpness), height: Int(size.height * sharpness), bitsPerComponent: 8, bytesPerRow: 0,
            space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.scaleBy(x: sharpness, y: sharpness)
        context.setLineCap(.round)
        context.setLineJoin(.round)

        context.setStrokeColor(NSColor(Color(hex: 0x5A6BFF)).cgColor)
        context.setLineWidth(2.3)
        // Where the feet are, from the middle. One is up while the other pushes off.
        let feet: [(from: CGFloat, to: CGPoint)] = switch pose {
        case .leftStep: [(-3, CGPoint(x: -5.6, y: 2.6)), (3, CGPoint(x: 4.8, y: 1.2))]
        case .rightStep: [(-3, CGPoint(x: -4.8, y: 1.2)), (3, CGPoint(x: 5.6, y: 2.6))]
        default: [(-3.2, CGPoint(x: -3.2, y: 1.2)), (3.2, CGPoint(x: 3.2, y: 1.2))]
        }
        for (from, to) in feet { line([CGPoint(x: 16 + from, y: 6), CGPoint(x: 16 + to.x, y: to.y)], in: context) }
        let left = [CGPoint(x: 9.2, y: 10.5), CGPoint(x: 5, y: 15.5)]
        if pose == .cheering { line(left, in: context) }
        if pose == .cheering || pose == .waving { line(left.map { CGPoint(x: 32 - $0.x, y: $0.y) }, in: context) }

        // From here on in the units of the mark, which is 24 wide and is measured from its top.
        context.translateBy(x: 16 - 12 * scale, y: size.height)
        context.scaleBy(x: scale, y: -scale)
        context.saveGState()
        for lobe in 0..<6 {
            let angle = (15 + 60 * CGFloat(lobe)) * .pi / 180
            let middle = CGPoint(x: 12 + radius * cos(angle), y: 12 + radius * sin(angle))
            context.addEllipse(in: CGRect(origin: middle, size: .zero).insetBy(dx: -radius, dy: -radius))
        }
        context.clip()
        let colors = [0xB1A7FF, 0x7A9DFF, 0x4E57FF].map { NSColor(Color(hex: $0)).cgColor }
        context.drawLinearGradient(
            CGGradient(colorsSpace: space, colors: colors as CFArray, locations: nil)!, start: .zero, end: CGPoint(x: 0, y: 24), options: [])
        context.restoreGState()

        context.setStrokeColor(.white)
        context.setLineWidth(2)
        let prompt = [CGPoint(x: 6.6, y: 8.7), CGPoint(x: 8.5, y: 12.1), CGPoint(x: 6.6, y: 15.4)]
        line(pose == .asleep ? [CGPoint(x: 5.6, y: 15.4), CGPoint(x: 9.4, y: 15.4)] : prompt, in: context)
        if pose != .blinking { line([CGPoint(x: 12.8, y: 15.4), CGPoint(x: 17.5, y: 15.4)], in: context) }
        return context.makeImage()!
    }

    /// The mark is six circles that all meet in its middle.
    private static let radius: CGFloat = 6.1
    private static let scale: CGFloat = 0.72

    private static func line(_ points: [CGPoint], in context: CGContext) {
        context.addLines(between: points)
        context.strokePath()
    }
}

enum Glyph {
    static let exclamation = ["X", "X", "X", ".", "X"]
}

enum Pixels {
    static func image(_ rows: [String], color: NSColor) -> CGImage {
        let (width, height) = (rows[0].count, rows.count)
        let context = CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.setFillColor(color.cgColor)
        for (y, row) in rows.enumerated() {
            for (x, pixel) in row.enumerated() where pixel == "X" {
                context.fill(CGRect(x: x, y: height - 1 - y, width: 1, height: 1))
            }
        }
        return context.makeImage()!
    }
}
