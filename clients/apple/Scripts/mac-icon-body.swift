// Draws a full-bleed square icon into the body of Apple's macOS app icon template: an 824 px
// rounded rectangle with continuous corners (radius 185.4 px) centred on a 1024 px canvas, with
// everything outside it transparent. generate-appicon.sh cuts the `mac` images from the result.
//
//   swift mac-icon-body.swift <source.png> <out.png>

import CoreGraphics
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

let canvas = 1024.0
let body = 824.0
let radius = 185.4

let arguments = CommandLine.arguments
guard arguments.count == 3 else {
    FileHandle.standardError.write(Data("usage: mac-icon-body.swift <source.png> <out.png>\n".utf8))
    exit(2)
}
guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: arguments[1]) as CFURL, nil),
      let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
else {
    FileHandle.standardError.write(Data("mac-icon-body: cannot read \(arguments[1])\n".utf8))
    exit(1)
}

let space = image.colorSpace.flatMap { $0.model == .rgb ? $0 : nil }
    ?? CGColorSpace(name: CGColorSpace.sRGB)!
guard let context = CGContext(
    data: nil, width: Int(canvas), height: Int(canvas), bitsPerComponent: 8, bytesPerRow: 0,
    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    FileHandle.standardError.write(Data("mac-icon-body: cannot make a drawing context\n".utf8))
    exit(1)
}

let frame = CGRect(x: (canvas - body) / 2, y: (canvas - body) / 2, width: body, height: body)
context.clear(CGRect(x: 0, y: 0, width: canvas, height: canvas))
context.addPath(RoundedRectangle(cornerRadius: radius, style: .continuous).path(in: frame).cgPath)
context.clip()
context.interpolationQuality = .high
context.draw(image, in: frame)

guard let drawn = context.makeImage(),
      let out = CGImageDestinationCreateWithURL(
          URL(fileURLWithPath: arguments[2]) as CFURL, UTType.png.identifier as CFString, 1, nil)
else {
    FileHandle.standardError.write(Data("mac-icon-body: cannot write \(arguments[2])\n".utf8))
    exit(1)
}
CGImageDestinationAddImage(out, drawn, nil)
guard CGImageDestinationFinalize(out) else {
    FileHandle.standardError.write(Data("mac-icon-body: cannot write \(arguments[2])\n".utf8))
    exit(1)
}
