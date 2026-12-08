//
//  MascotNativeView.swift — แมว 3D แบบ native: Rust core (การเคลื่อนไหว) + Metal (การวาด)
//
//  แทน MascotView (WKWebView) ที่กิน CPU ราว 5–6% ของหนึ่งคอร์แม้แมวนั่งนิ่ง
//  • วาด 30 fps เฉพาะตอนมีอะไรขยับ (Rust บอกผ่าน step); นิ่งแล้วหยุดวาดสนิท ตั้งเวลาปลุกตามคิว
//    กระพริบตา/กระดิกหูครั้งถัดไปที่ Rust บอก แล้วบอก Rust ว่าหลับไปกี่วินาที (นาฬิกาเดินต่อถูก)
//  • คลิกถึงแมวเฉพาะจุดที่โดนตัว (Rust ยิง ray) — ที่เหลือปล่อยผ่านไปที่การ์ด
//  • ไฟล์: Resources/mascot/libmascot_core.dylib + mascot.bin (ตอน dev: mascot/mascot.bin + mascot-core/target/release)
//

import SwiftUI
import AppKit
import MetalKit
import QuartzCore
import MascotRender

enum MascotNative {
    /// โฟลเดอร์ที่มี mascot.bin และหา dylib เจอ (ใน .app: ข้างกัน; ตอน dev: mascot-core/target/release)
    static let folder: URL? = {
        func ok(_ u: URL) -> Bool {
            FileManager.default.fileExists(atPath: u.appendingPathComponent("mascot.bin").path) && MascotCore.library(near: u) != nil
        }
        if let r = Bundle.main.resourceURL?.appendingPathComponent("mascot"), ok(r) { return r }
        let start = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments.first ?? ".")
        var dir = start.deletingLastPathComponent().standardizedFileURL
        for _ in 0..<8 {
            let c = dir.appendingPathComponent("mascot")
            if ok(c) { return c }
            let parent = dir.deletingLastPathComponent().standardizedFileURL
            if parent == dir { break }
            dir = parent
        }
        return nil
    }()

    /// โหลดครั้งเดียวทั้งแอป (สถานะแมวอยู่ต่อแม้การ์ดถูกย่อแล้วขยาย)
    static let shared: (core: MascotCore, renderer: MascotRenderer, device: MTLDevice)? = {
        guard let folder, let device = MTLCreateSystemDefaultDevice(), let core = MascotCore(folder: folder),
              let renderer = MascotRenderer(core: core, device: device, colorFormat: .bgra8Unorm_srgb,
                                            depthFormat: .depth32Float, sampleCount: 4) else { return nil }
        // มุมที่ผู้ใช้หมุนค้างไว้ครั้งก่อน
        let d = UserDefaults.standard
        core.setTurn(yaw: d.double(forKey: MascotMetalView.yawKey), pitch: d.double(forKey: MascotMetalView.pitchKey))
        return (core, renderer, device)
    }()

    static var available: Bool { shared != nil }
}

final class MascotMetalView: MTKView, MTKViewDelegate {
    private let core: MascotCore
    private let renderer: MascotRenderer
    private let queue: MTLCommandQueue?
    private var frameTimer: Timer?
    private var wakeTimer: Timer?
    private var last: CFTimeInterval = 0
    private var sleptAt: CFTimeInterval?

    /// false = การ์ดถูกซ่อน/ย่อ → หยุดทุกอย่าง
    var running = false {
        didSet {
            guard running != oldValue else { return }
            if running { wake() } else { stopTimers() }
        }
    }

    init(core: MascotCore, renderer: MascotRenderer, device: MTLDevice) {
        self.core = core
        self.renderer = renderer
        queue = device.makeCommandQueue()
        super.init(frame: NSRect(x: 0, y: 0, width: Metrics.capyWidth, height: Metrics.capyHeight), device: device)
        colorPixelFormat = .bgra8Unorm_srgb
        depthStencilPixelFormat = .depth32Float
        sampleCount = 4
        clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        framebufferOnly = true
        isPaused = true                    // เราเป็นคนสั่งวาดเอง
        enableSetNeedsDisplay = false
        layer?.isOpaque = false            // พื้นใส: เห็นการ์ดและ desktop ด้านหลัง
        delegate = self
    }

    required init(coder: NSCoder) { fatalError("ไม่ได้ใช้ storyboard") }

    deinit { stopTimers() }

    // ── จังหวะการวาด ──────────────────────────────────────────────────
    private func stopTimers() {
        frameTimer?.invalidate(); frameTimer = nil
        wakeTimer?.invalidate(); wakeTimer = nil
    }

    /// เริ่มวาด 30 fps (ถ้ากำลังหลับ: บอก Rust ว่าหลับไปนานเท่าไร)
    private func wake() {
        guard running, window != nil else { return }
        wakeTimer?.invalidate(); wakeTimer = nil
        let now = CACurrentMediaTime()
        if let s = sleptAt { core.slept(now - s); sleptAt = nil }
        guard frameTimer == nil else { return }
        last = now
        let t = Timer(timeInterval: 1.0 / 30.0, repeats: true) { [weak self] _ in self?.tick() }
        RunLoop.main.add(t, forMode: .common)
        frameTimer = t
        tick()
    }

    private func tick() {
        let now = CACurrentMediaTime()
        let dt = min(0.033, now - last)
        last = now
        let r = core.step(dt)
        renderer.upload(body: r.bodyChanged, whiskers: r.whiskersChanged)
        draw()
        if !r.moving { sleep() }
    }

    /// ไม่มีอะไรขยับ: หยุดวาด ตั้งปลุกตอนคิวกระพริบ/กระดิกหูครั้งถัดไป
    private func sleep() {
        frameTimer?.invalidate(); frameTimer = nil
        sleptAt = CACurrentMediaTime()
        let t = Timer(timeInterval: core.secondsToNextEvent(), repeats: false) { [weak self] _ in self?.wake() }
        RunLoop.main.add(t, forMode: .common)
        wakeTimer = t
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil, running { wake() } else if window == nil { stopTimers() }
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        draw()   // จอเปลี่ยน scale: วาดใหม่หนึ่งภาพแม้กำลังหลับ
    }

    // ── วาด ────────────────────────────────────────────────────────────
    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    func draw(in view: MTKView) {
        guard let rp = currentRenderPassDescriptor, let drawable = currentDrawable,
              let cb = queue?.makeCommandBuffer(), let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return }
        let W = Float(max(1, bounds.width)), H = Float(max(1, bounds.height))
        let r = catBox
        renderer.encode(enc, aspect: Double(r.width / r.height),
                        ndcScale: SIMD2(Float(r.width) / W, Float(r.height) / H),
                        ndcOffset: SIMD2(Float(r.midX) / W * 2 - 1, Float(r.midY) / H * 2 - 1))
        enc.endEncoding()
        cb.present(drawable)
        cb.commit()
    }

    /// กรอบของแมว (ขนาดกรอบคาปิบาร่าเดิม) ภายใน view ที่ใหญ่กว่า — พิกัด y ชี้ขึ้น
    private var catBox: NSRect {
        NSRect(x: Metrics.mascotPad.left, y: Metrics.mascotPad.bottom, width: Metrics.capyWidth, height: Metrics.capyHeight)
    }

    // ── คลิก ───────────────────────────────────────────────────────────
    /// จุดใน view → NDC ของกรอบแมว (อาจเกิน -1…1 ได้ เมื่ออยู่ในที่เผื่อ)
    private func ndc(_ p: NSPoint) -> (Double, Double, Double) {
        let r = catBox
        let y = isFlipped ? Double(bounds.height) - Double(p.y) : Double(p.y)
        return ((Double(p.x) - r.minX) / r.width * 2 - 1, (y - r.minY) / r.height * 2 - 1, r.width / r.height)
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        let p = convert(point, from: superview)
        guard bounds.contains(p) else { return nil }
        let (x, y, a) = ndc(p)
        return core.hit(x: x, y: y, aspect: a) ? self : nil
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // แตะ = บีบ/ดีดหู/ดีดหนวด; ลาก = หมุน (ซ้าย-ขวา หมุนรอบตัว, ขึ้น-ลง เอียงรอบแกน X) แล้วล็อกไว้ที่มุมนั้น
    private var downAt: NSPoint?
    private var dragging = false
    private var lastDrag: (p: NSPoint, t: CFTimeInterval)?
    static let yawKey = "mascotYaw", pitchKey = "mascotPitch"

    override func mouseDown(with event: NSEvent) {
        downAt = convert(event.locationInWindow, from: nil)
        dragging = false
    }

    override func mouseDragged(with event: NSEvent) {
        guard let start = downAt else { return }
        let p = convert(event.locationInWindow, from: nil)
        let now = CACurrentMediaTime()
        if !dragging {
            guard hypot(p.x - start.x, p.y - start.y) > 3 else { return }
            dragging = true
            core.dragStart()
            lastDrag = (start, now)
        }
        guard let l = lastDrag else { return }
        // ลากเท่าความกว้างของแมว = หมุนครึ่งรอบ
        let dyaw = Double(p.x - l.p.x) / Double(catBox.width) * .pi
        let dpitch = -Double(p.y - l.p.y) / Double(catBox.height) * .pi / 2
        core.drag(yaw: dyaw, pitch: dpitch)
        lastDrag = (p, now)
        if frameTimer == nil { wake() }
    }

    override func mouseUp(with event: NSEvent) {
        defer { downAt = nil; dragging = false; lastDrag = nil }
        if dragging {
            core.dragEnd()   // ล็อกที่มุมนี้ แล้วจำไว้ใช้ตอนเปิดแอปครั้งหน้า
            let p = core.pose()
            UserDefaults.standard.set(Double(p.yaw), forKey: Self.yawKey)
            UserDefaults.standard.set(Double(p.pitch), forKey: Self.pitchKey)
        } else {
            let (x, y, a) = ndc(convert(event.locationInWindow, from: nil))
            core.tap(x: x, y: y, aspect: a)
        }
        if frameTimer == nil { wake() }
    }
}

struct MascotNativeView: NSViewRepresentable {
    var animating: Bool

    func makeNSView(context: Context) -> MascotMetalView {
        let s = MascotNative.shared!
        let v = MascotMetalView(core: s.core, renderer: s.renderer, device: s.device)
        v.running = animating
        return v
    }

    func updateNSView(_ view: MascotMetalView, context: Context) {
        view.running = animating
    }
}
