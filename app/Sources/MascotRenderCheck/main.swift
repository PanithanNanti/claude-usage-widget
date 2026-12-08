//
//  MascotRenderCheck — วาดแมวด้วย Rust core + Metal ลง PNG เพื่อเทียบกับหน้าเว็บ และวัดเวลาต่อเฟรม
//
//  swift run MascotRenderCheck <โฟลเดอร์ mascot> <out.png> [diffuse specular sheen] [poke]
//    โฟลเดอร์ต้องมี libmascot_core.dylib และ mascot.bin
//    ตัวเลข 3 ตัว = ค่าแสงรอบตัว (ใช้จูนให้เข้ากับหน้าเว็บ); "poke" = บีบตัวแล้ววาดกลางท่าหลับตายิ้ม
//

import Foundation
import Metal
import ImageIO
import UniformTypeIdentifiers
import MascotRender

let args = CommandLine.arguments
guard args.count >= 3 else {
    print("usage: MascotRenderCheck <mascot dir> <out.png> [diffuse specular sheen] [poke]")
    exit(2)
}
if args.count >= 6, let d = Float(args[3]), let s = Float(args[4]), let sh = Float(args[5]) {
    MascotRenderer.ambientDiffuse = d
    MascotRenderer.ambientSpecular = s
    MascotRenderer.ambientSheen = sh
}
let W = 288, H = 312
guard let device = MTLCreateSystemDefaultDevice(),
      let core = MascotCore(folder: URL(fileURLWithPath: args[1]), seed: 1) else {
    print("cannot load the mascot from \(args[1])")
    exit(1)
}
guard let renderer = MascotRenderer(core: core, device: device, colorFormat: .bgra8Unorm_srgb, depthFormat: .depth32Float, sampleCount: 4),
      let queue = device.makeCommandQueue() else {
    print("cannot build the Metal renderer")
    exit(1)
}
func tex(_ f: MTLPixelFormat, samples: Int, usage: MTLTextureUsage) -> MTLTexture {
    let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: f, width: W, height: H, mipmapped: false)
    d.textureType = samples > 1 ? .type2DMultisample : .type2D
    d.sampleCount = samples
    d.usage = usage
    d.storageMode = samples > 1 ? .private : .shared
    return device.makeTexture(descriptor: d)!
}
let msaa = tex(.bgra8Unorm_srgb, samples: 4, usage: .renderTarget)
let resolve = tex(.bgra8Unorm_srgb, samples: 1, usage: [.renderTarget, .shaderRead])
let depth = tex(.depth32Float, samples: 4, usage: .renderTarget)

func frame() {
    let rp = MTLRenderPassDescriptor()
    rp.colorAttachments[0].texture = msaa
    rp.colorAttachments[0].resolveTexture = resolve
    rp.colorAttachments[0].loadAction = .clear
    rp.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
    rp.colorAttachments[0].storeAction = .multisampleResolve
    rp.depthAttachment.texture = depth
    rp.depthAttachment.clearDepth = 1
    rp.depthAttachment.loadAction = .clear
    rp.depthAttachment.storeAction = .dontCare
    let cb = queue.makeCommandBuffer()!
    let enc = cb.makeRenderCommandEncoder(descriptor: rp)!
    renderer.encode(enc, aspect: Double(W) / Double(H))
    enc.endEncoding()
    cb.commit()
    cb.waitUntilCompleted()
}

if args.contains("poke") { core.tap(x: 0, y: -0.2, aspect: Double(W) / Double(H)) }
// "turn=<yaw>,<pitch>" (radians): the picture while being dragged round
if let t = args.first(where: { $0.hasPrefix("turn=") }) {
    let v = t.dropFirst(5).split(separator: ",").compactMap { Double($0) }
    core.dragStart()
    core.drag(yaw: v.first ?? 0, pitch: v.count > 1 ? v[1] : 0)
    for _ in 0..<3 { let r = core.step(0.033); renderer.upload(body: r.bodyChanged, whiskers: r.whiskersChanged) }
    frame()
    var bytes = [UInt8](repeating: 0, count: W * H * 4)
    resolve.getBytes(&bytes, bytesPerRow: W * 4, from: MTLRegionMake2D(0, 0, W, H), mipmapLevel: 0)
    let ctx = CGContext(data: &bytes, width: W, height: H, bitsPerComponent: 8, bytesPerRow: W * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                        bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)!
    let dst = CGImageDestinationCreateWithURL(URL(fileURLWithPath: args[2]) as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dst, ctx.makeImage()!, nil)
    CGImageDestinationFinalize(dst)
    print("wrote \(args[2])")
    exit(0)
}
// timing: 300 frames of step + upload + draw, after a poke so every part moves
let t0 = Date()
var steps = 0
if args.contains("poke") {
    for _ in 0..<4 { let r = core.step(0.033); renderer.upload(body: r.bodyChanged, whiskers: r.whiskersChanged); steps += 1 }
    frame()
} else {
    core.tap(x: 0, y: -0.2, aspect: Double(W) / Double(H))
    for _ in 0..<300 {
        let r = core.step(0.033)
        renderer.upload(body: r.bodyChanged, whiskers: r.whiskersChanged)
        frame()
        steps += 1
    }
    let ms = Date().timeIntervalSince(t0) * 1000 / Double(steps)
    print(String(format: "%.2f ms a frame (step + upload + draw + wait), %d frames", ms, steps))
    for _ in 0..<200 { let r = core.step(0.033); renderer.upload(body: r.bodyChanged, whiskers: r.whiskersChanged) }   // settle for the still picture
    frame()
}

// write the resolved picture
var bytes = [UInt8](repeating: 0, count: W * H * 4)
resolve.getBytes(&bytes, bytesPerRow: W * 4, from: MTLRegionMake2D(0, 0, W, H), mipmapLevel: 0)
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: &bytes, width: W, height: H, bitsPerComponent: 8, bytesPerRow: W * 4, space: cs,
                    bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)!
let img = ctx.makeImage()!
let dst = CGImageDestinationCreateWithURL(URL(fileURLWithPath: args[2]) as CFURL, UTType.png.identifier as CFString, 1, nil)!
CGImageDestinationAddImage(dst, img, nil)
CGImageDestinationFinalize(dst)
print("wrote \(args[2])")
