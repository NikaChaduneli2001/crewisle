import ImageIO
import UniformTypeIdentifiers

// The functions Rust calls for attached pictures, on any thread. `src/agents/attachments.rs`
// declares them.

/// The longest side Claude makes use of. More would only make the file larger.
private let longestSide = 2576

private func open(_ path: UnsafePointer<CChar>) -> CGImageSource? {
    let url = URL(fileURLWithPath: String(cString: path))
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil), CGImageSourceGetCount(source) > 0,
        let type = CGImageSourceGetType(source), UTType(type as String)?.conforms(to: .image) == true
    else { return nil }
    return source
}

/// The picture as it is meant to be seen: phones store one taken upright lying on its side.
private func upright(_ source: CGImageSource, side: Int) -> CGImage? {
    let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: side,
    ]
    return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
}

private func write(_ image: CGImage, to path: UnsafePointer<CChar>, as type: UTType) -> Bool {
    let url = URL(fileURLWithPath: String(cString: path))
    guard let target = CGImageDestinationCreateWithURL(url as CFURL, type.identifier as CFString, 1, nil) else { return false }
    CGImageDestinationAddImage(target, image, [kCGImageDestinationLossyCompressionQuality: 0.88] as CFDictionary)
    return CGImageDestinationFinalize(target)
}

/// Writes a JPEG to `target` if Claude could not read the picture as it is, or would see it
/// turned. Returns 0 if `path` is no picture, 1 if it can stay as it is, 2 if one was written
/// and 3 if that failed.
@_cdecl("crewisle_picture_prepare")
public func preparePicture(_ path: UnsafePointer<CChar>, _ target: UnsafePointer<CChar>) -> Int32 {
    guard let source = open(path), let type = CGImageSourceGetType(source) else { return 0 }
    let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any]
    let turned = (properties?[kCGImagePropertyOrientation] as? Int ?? 1) != 1
    let known = [UTType.png, .jpeg, .gif, .webP].contains { $0.identifier == type as String }
    if known, !turned { return 1 }
    guard let image = upright(source, side: longestSide) else { return 3 }
    return write(image, to: target, as: .jpeg) ? 2 : 3
}

/// Writes a small PNG of a picture to `target`.
@_cdecl("crewisle_picture_preview")
public func previewPicture(_ path: UnsafePointer<CChar>, _ target: UnsafePointer<CChar>, _ side: Int32) -> Bool {
    guard let source = open(path), let image = upright(source, side: Int(side)) else { return false }
    return write(image, to: target, as: .png)
}
