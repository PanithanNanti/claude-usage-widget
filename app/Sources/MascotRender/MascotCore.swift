//
//  MascotCore.swift — สะพานไป Rust core (mascot-core) ผ่าน dlopen
//
//  Rust ทำการเคลื่อนไหวทั้งหมด (สปริงหู/หนวด/หาง, การยุบตัว, กระโดด, กระพริบตา, การแตะ) และเก็บข้อมูลโมเดล;
//  ฝั่ง Swift แค่ดึงอาร์เรย์มาวาด. ใช้ dlopen แทนการลิงก์ตอน build เพราะ SwiftPM บนเครื่องที่มีแค่ CLT
//  ลิงก์ไลบรารีภายนอกได้ยุ่งยาก และถ้าไลบรารีหาย แอปยังเปิดได้ (กลับไปใช้หน้าเว็บ/คาปิบาร่า)
//

import Foundation

public final class MascotCore {
    private typealias New = @convention(c) (UnsafePointer<CChar>, UInt64) -> OpaquePointer?
    private typealias Free = @convention(c) (OpaquePointer) -> Void
    private typealias ArrayFn = @convention(c) (OpaquePointer, UnsafePointer<CChar>, UInt32, UnsafeMutablePointer<Int>) -> UnsafeRawPointer?
    private typealias Step = @convention(c) (OpaquePointer, Double) -> UInt32
    private typealias Vertices = @convention(c) (OpaquePointer, UInt32, UnsafeMutablePointer<Int>) -> UnsafePointer<Float>?
    private typealias Pose = @convention(c) (OpaquePointer, UnsafeMutablePointer<Float>) -> Void
    private typealias Camera = @convention(c) (OpaquePointer, Double, UnsafeMutablePointer<Float>) -> Void
    private typealias Tap = @convention(c) (OpaquePointer, Double, Double, Double) -> UInt32
    private typealias Next = @convention(c) (OpaquePointer) -> Double
    private typealias Slept = @convention(c) (OpaquePointer, Double) -> Void
    private typealias Drag = @convention(c) (OpaquePointer, UInt32, Double, Double) -> Void

    private let lib: UnsafeMutableRawPointer
    private let m: OpaquePointer
    private let free_: Free
    private let array_: ArrayFn
    private let step_: Step
    private let vertices_: Vertices
    private let pose_: Pose
    private let camera_: Camera
    private let tap_: Tap
    private let hit_: Tap
    private let next_: Next
    private let slept_: Slept
    private let drag_: Drag

    /// หา libmascot_core.dylib: ข้าง mascot.bin (ใน .app) หรือที่ cargo build ไว้ (mascot-core/target/release, ตอน dev)
    public static func library(near folder: URL) -> URL? {
        let fm = FileManager.default
        let candidates = [folder.appendingPathComponent("libmascot_core.dylib"),
                          folder.deletingLastPathComponent().appendingPathComponent("mascot-core/target/release/libmascot_core.dylib")]
        return candidates.first { fm.fileExists(atPath: $0.path) }
    }

    /// folder: มี mascot.bin (และ dylib ตาม library(near:)). nil = ใช้ไม่ได้ (ไฟล์หาย/เสีย) → ผู้เรียกไปใช้ทางสำรอง
    public init?(folder: URL, seed: UInt64 = UInt64(Date().timeIntervalSince1970 * 1000)) {
        guard let libURL = Self.library(near: folder) else { return nil }
        let dylib = libURL.path
        let bin = folder.appendingPathComponent("mascot.bin").path
        guard let h = dlopen(dylib, RTLD_NOW | RTLD_LOCAL) else { return nil }
        func sym<T>(_ name: String, _: T.Type) -> T? {
            guard let p = dlsym(h, name) else { return nil }
            return unsafeBitCast(p, to: T.self)
        }
        guard let new = sym("mascot_new", New.self), let free = sym("mascot_free", Free.self),
              let array = sym("mascot_array", ArrayFn.self), let step = sym("mascot_step", Step.self),
              let vertices = sym("mascot_vertices", Vertices.self), let pose = sym("mascot_pose", Pose.self),
              let camera = sym("mascot_camera", Camera.self), let tap = sym("mascot_tap", Tap.self),
              let hit = sym("mascot_hit", Tap.self), let next = sym("mascot_next_event", Next.self),
              let slept = sym("mascot_slept", Slept.self), let drag = sym("mascot_drag", Drag.self),
              let m = bin.withCString({ new($0, seed) }) else {
            dlclose(h)
            return nil
        }
        lib = h; self.m = m; free_ = free; array_ = array; step_ = step; vertices_ = vertices; pose_ = pose
        camera_ = camera; tap_ = tap; hit_ = hit; next_ = next; slept_ = slept; drag_ = drag
    }

    deinit {
        free_(m)
        dlclose(lib)
    }

    // ── ข้อมูลคงที่ของโมเดล ─────────────────────────────────────────────
    public func floats(_ name: String) -> UnsafeBufferPointer<Float>? {
        var n = 0
        guard let p = name.withCString({ array_(m, $0, 0, &n) }) else { return nil }
        return UnsafeBufferPointer(start: p.assumingMemoryBound(to: Float.self), count: n)
    }

    public func indices(_ name: String) -> UnsafeBufferPointer<UInt32>? {
        var n = 0
        guard let p = name.withCString({ array_(m, $0, 1, &n) }) else { return nil }
        return UnsafeBufferPointer(start: p.assumingMemoryBound(to: UInt32.self), count: n)
    }

    public func numbers(_ name: String) -> [Double]? {
        var n = 0
        guard let p = name.withCString({ array_(m, $0, 2, &n) }) else { return nil }
        return Array(UnsafeBufferPointer(start: p.assumingMemoryBound(to: Double.self), count: n))
    }

    // ── ต่อเฟรม ────────────────────────────────────────────────────────
    public struct StepResult {
        public let moving: Bool
        public let bodyChanged: Bool
        public let whiskersChanged: Bool
    }

    public func step(_ dt: Double) -> StepResult {
        let f = step_(m, dt)
        return StepResult(moving: f & 1 != 0, bodyChanged: f & 2 != 0, whiskersChanged: f & 4 != 0)
    }

    /// 0 ตำแหน่งตัว, 1 normal ตัว, 2 ตำแหน่งหนวด
    public func vertices(_ which: UInt32) -> UnsafeBufferPointer<Float> {
        var n = 0
        let p = vertices_(m, which, &n)
        return UnsafeBufferPointer(start: p, count: p == nil ? 0 : n)
    }

    /// model matrix 16 ค่า + ความสูงเปลือกตา + เส้นหลับตาโชว์ไหม + มุมที่หมุนค้างไว้ (เรเดียน)
    public func pose() -> (model: [Float], lid: Float, lineShown: Bool, yaw: Float, pitch: Float) {
        var o = [Float](repeating: 0, count: 20)
        pose_(m, &o)
        return (Array(o[0..<16]), o[16], o[17] > 0.5, o[18], o[19])
    }

    /// view 16 + projection 16 (Metal, depth 0..1) + ตำแหน่งกล้อง 3
    public func camera(aspect: Double) -> [Float] {
        var o = [Float](repeating: 0, count: 35)
        camera_(m, aspect, &o)
        return o
    }

    /// x, y ใน -1…1 (y ชี้ขึ้น): 0 พลาด 1 หู 2 หนวด 3 หาง 4 บีบตัว
    @discardableResult public func tap(x: Double, y: Double, aspect: Double) -> UInt32 { tap_(m, x, y, aspect) }
    public func hit(x: Double, y: Double, aspect: Double) -> Bool { hit_(m, x, y, aspect) != 0 }
    public func secondsToNextEvent() -> Double { next_(m) }
    public func slept(_ seconds: Double) { slept_(m, seconds) }

    /// ลากหมุน: yaw = หมุนรอบตัว (ลากซ้าย-ขวา), pitch = เอียงรอบแกน X ของจอ (ลากขึ้น-ลง) หน่วยเรเดียน
    public func dragStart() { drag_(m, 0, 0, 0) }
    public func drag(yaw: Double, pitch: Double) { drag_(m, 1, yaw, pitch) }
    /// ปล่อยมือ: แมวหยุดค้างที่มุมนั้น (ล็อก) จนกว่าจะลากใหม่
    public func dragEnd() { drag_(m, 2, 0, 0) }
    /// ตั้งมุมตรงๆ (คืนค่ามุมที่บันทึกไว้ตอนเปิดแอป)
    public func setTurn(yaw: Double, pitch: Double) { drag_(m, 3, yaw, pitch) }
}
