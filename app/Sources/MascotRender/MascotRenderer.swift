//
//  MascotRenderer.swift — วาดแมว 3D ด้วย Metal จากข้อมูลใน Rust core
//
//  แสงและวัสดุเลียนหน้าเว็บ three.js (viewer.html โหมด mascot): ไฟหลัก + ไฟขอบ (directional), ไฟซีกฟ้า
//  (hemisphere), แสงรอบตัวจากห้อง (environment, ค่าประมาณ), ผ้าใช้ sheen แบบ Charlie, ตาใช้ clearcoat,
//  แล้ว tone map แบบ Khronos PBR Neutral เหมือน NeutralToneMapping ของ three
//  shader คอมไพล์ตอนรัน (makeLibrary(source:)) → ไม่ต้องมีเครื่องมือ metal ตอน build
//

import Foundation
import Metal
import simd

public final class MascotRenderer {

    struct Uniforms {
        var model = matrix_identity_float4x4
        var viewProj = matrix_identity_float4x4
        var normalMat = matrix_identity_float4x4
        var camPos = SIMD4<Float>(0, 0, 0, 1)
        var color = SIMD4<Float>(1, 1, 1, 1)
        /// x ชนิด (0 ผ้า, 1 ผิวธรรมดา, 2 ไม่รับแสง, 3 เงาวาวแบบตา), y ใช้สีต่อจุด, z ความหยาบ, w clearcoat
        var params = SIMD4<Float>(0, 0, 0.5, 0)
        /// rgb สี sheen, w ความหยาบของ sheen (0 = ไม่มี)
        var sheen = SIMD4<Float>(0, 0, 0, 0)
        var keyDir = SIMD4<Float>(0, 1, 0, 0)
        var keyCol = SIMD4<Float>(0, 0, 0, 0)
        var rimDir = SIMD4<Float>(0, 1, 0, 0)
        var rimCol = SIMD4<Float>(0, 0, 0, 0)
        var hemiSky = SIMD4<Float>(0, 0, 0, 0)
        var hemiGround = SIMD4<Float>(0, 0, 0, 0)
        /// x ความแรง environment, y แสงกระจายรอบตัว, z แสงสะท้อนรอบตัว, w sheen รอบตัว
        var env = SIMD4<Float>(0, 0, 0, 0)
    }

    struct Mesh {
        let pos: MTLBuffer
        let nor: MTLBuffer
        let col: MTLBuffer?
        let idx: MTLBuffer
        let count: Int
    }

    /// ค่าแสงรอบตัวที่จูนให้ภาพเข้ากับหน้าเว็บ (MascotRenderCheck เทียบภาพ)
    public static var ambientDiffuse: Float = 0.6
    public static var ambientSpecular: Float = 0.5
    public static var ambientSheen: Float = 0.5

    private let core: MascotCore
    private let pipeline: MTLRenderPipelineState
    private let depth: MTLDepthStencilState
    private let body: Mesh
    private let whisker: Mesh?
    private var eyes: [(frame: simd_float4x4, eye: Mesh, glow: Mesh?, shine: Mesh, glowColor: SIMD3<Float>, line: Mesh?)] = []
    private var base = Uniforms()
    private let colors: [String: SIMD3<Float>]

    public init?(core: MascotCore, device: MTLDevice, colorFormat: MTLPixelFormat, depthFormat: MTLPixelFormat, sampleCount: Int) {
        self.core = core
        func buf<T>(_ p: UnsafeBufferPointer<T>?) -> MTLBuffer? {
            guard let p, let a = p.baseAddress, p.count > 0 else { return nil }
            return device.makeBuffer(bytes: a, length: p.count * MemoryLayout<T>.stride, options: .storageModeShared)
        }
        func mesh(_ prefix: String, color: String? = nil) -> Mesh? {
            guard let pos = buf(core.floats("\(prefix).pos")), let nor = buf(core.floats("\(prefix).nor")),
                  let ix = core.indices("\(prefix).idx"), let idx = buf(ix) else { return nil }
            return Mesh(pos: pos, nor: nor, col: color.flatMap { buf(core.floats($0)) }, idx: idx, count: ix.count)
        }
        guard let b = mesh("body", color: "body.col") else { return nil }
        body = b
        whisker = mesh("whisker")
        let nEyes = Int(core.numbers("eyes.n")?.first ?? 0)
        for k in 0..<nEyes {
            guard let f = core.numbers("eyes.\(k).frame"), f.count == 16,
                  let eye = mesh("eyes.\(k).eye"), let shine = mesh("eyes.\(k).shine") else { continue }
            let g = core.numbers("eyes.\(k).glow_color") ?? [0.4, 0.2, 0.1]
            eyes.append((Self.matrix(f), eye, mesh("eyes.\(k).glow"), shine, SIMD3(Float(g[0]), Float(g[1]), Float(g[2])), mesh("eyes.\(k).line")))
        }
        func c3(_ n: String, _ d: SIMD3<Float>) -> SIMD3<Float> {
            guard let v = core.numbers(n), v.count >= 3 else { return d }
            return SIMD3(Float(v[0]), Float(v[1]), Float(v[2]))
        }
        colors = ["eye": c3("colors.eye", [0.01, 0.01, 0.01]), "line": c3("colors.line", [0.05, 0.03, 0.02]),
                  "whisker": c3("colors.whisker", [1, 0.95, 0.9]), "sheen": c3("colors.sheen", [1, 0.9, 0.8])]
        // ไฟ: ทิศจากเป้า (จุดกำเนิด) ไปหาไฟ, สี × ความแรง (สีของ three อยู่ใน linear แล้ว)
        func light(_ n: String) -> (SIMD4<Float>, SIMD4<Float>) {
            let v = core.numbers(n) ?? [0, 1, 0, 0, 0, 0, 0]
            let d = simd_normalize(SIMD3(Float(v[0]), Float(v[1]), Float(v[2])))
            let i = Float(v[3])
            return (SIMD4(d, 0), SIMD4(Float(v[4]) * i, Float(v[5]) * i, Float(v[6]) * i, 0))
        }
        (base.keyDir, base.keyCol) = light("lights.key")
        (base.rimDir, base.rimCol) = light("lights.rim")
        let h = (core.numbers("lights.hemi") ?? [1, 1, 1, 0.7, 0.7, 0.7, 0.8]).map { Float($0) }
        let hi: Float = h[6]
        base.hemiSky = SIMD4<Float>(h[0] * hi, h[1] * hi, h[2] * hi, 0)
        base.hemiGround = SIMD4<Float>(h[3] * hi, h[4] * hi, h[5] * hi, 0)
        base.env.x = Float(core.numbers("lights.env")?.first ?? 0.55)

        guard let lib = try? device.makeLibrary(source: Self.shader, options: nil) else { return nil }
        let d = MTLRenderPipelineDescriptor()
        d.vertexFunction = lib.makeFunction(name: "vmain")
        d.fragmentFunction = lib.makeFunction(name: "fmain")
        d.colorAttachments[0].pixelFormat = colorFormat
        d.depthAttachmentPixelFormat = depthFormat
        d.rasterSampleCount = sampleCount
        guard let p = try? device.makeRenderPipelineState(descriptor: d) else { return nil }
        pipeline = p
        let ds = MTLDepthStencilDescriptor()
        ds.depthCompareFunction = .less
        ds.isDepthWriteEnabled = true
        guard let dss = device.makeDepthStencilState(descriptor: ds) else { return nil }
        depth = dss
    }

    static func matrix(_ a: [Double]) -> simd_float4x4 {
        simd_float4x4(columns: (SIMD4(Float(a[0]), Float(a[1]), Float(a[2]), Float(a[3])),
                                SIMD4(Float(a[4]), Float(a[5]), Float(a[6]), Float(a[7])),
                                SIMD4(Float(a[8]), Float(a[9]), Float(a[10]), Float(a[11])),
                                SIMD4(Float(a[12]), Float(a[13]), Float(a[14]), Float(a[15]))))
    }

    static func matrix(_ a: ArraySlice<Float>) -> simd_float4x4 {
        let s = Array(a)
        return simd_float4x4(columns: (SIMD4(s[0], s[1], s[2], s[3]), SIMD4(s[4], s[5], s[6], s[7]),
                                       SIMD4(s[8], s[9], s[10], s[11]), SIMD4(s[12], s[13], s[14], s[15])))
    }

    /// คัดลอกจุดที่ Rust เพิ่งขยับเข้าบัฟเฟอร์ของ GPU (ทั้งก้อน ~1 MB — ถูกกว่าการไล่เฉพาะจุด)
    public func upload(body changed: Bool, whiskers wChanged: Bool) {
        if changed {
            let p = core.vertices(0), n = core.vertices(1)
            if let a = p.baseAddress { body.pos.contents().copyMemory(from: a, byteCount: min(p.count * 4, body.pos.length)) }
            if let a = n.baseAddress { body.nor.contents().copyMemory(from: a, byteCount: min(n.count * 4, body.nor.length)) }
        }
        if wChanged, let w = whisker {
            let p = core.vertices(2)
            if let a = p.baseAddress { w.pos.contents().copyMemory(from: a, byteCount: min(p.count * 4, w.pos.length)) }
        }
    }

    /// aspect: ของกรอบแมว; ndcScale/ndcOffset: ถ้ากรอบที่วาดจริงใหญ่กว่ากรอบแมว (เผื่อที่ตอนหมุน) — กรอบแมวคือ
    /// ส่วนหนึ่งของภาพ: ขนาด (w/W, h/H) และศูนย์กลางที่ ndcOffset ใน NDC ของภาพเต็ม แมวจึงไม่ย่อลง
    public func encode(_ enc: MTLRenderCommandEncoder, aspect: Double, ndcScale: SIMD2<Float> = SIMD2(1, 1),
                       ndcOffset: SIMD2<Float> = SIMD2(0, 0)) {
        let cam = core.camera(aspect: aspect)
        let view = Self.matrix(cam[0..<16])
        var sub = matrix_identity_float4x4
        sub.columns.0.x = ndcScale.x
        sub.columns.1.y = ndcScale.y
        sub.columns.3 = SIMD4(ndcOffset.x, ndcOffset.y, 0, 1)
        let proj = sub * Self.matrix(cam[16..<32])
        let pose = core.pose()
        let model = Self.matrix(pose.model[0..<16])
        var u = base
        u.viewProj = proj * view
        u.camPos = SIMD4(cam[32], cam[33], cam[34], 1)
        u.env.y = Self.ambientDiffuse
        u.env.z = Self.ambientSpecular
        u.env.w = Self.ambientSheen
        enc.setRenderPipelineState(pipeline)
        enc.setDepthStencilState(depth)
        enc.setCullMode(.none)

        func draw(_ m: Mesh, _ mat: simd_float4x4, kind: Float, color: SIMD3<Float>, rough: Float, coat: Float = 0,
                  sheen: SIMD4<Float> = .zero) {
            var x = u
            x.model = mat
            let n3 = simd_float3x3(SIMD3(mat.columns.0.x, mat.columns.0.y, mat.columns.0.z),
                                   SIMD3(mat.columns.1.x, mat.columns.1.y, mat.columns.1.z),
                                   SIMD3(mat.columns.2.x, mat.columns.2.y, mat.columns.2.z)).inverse.transpose
            x.normalMat = simd_float4x4(columns: (SIMD4(n3.columns.0, 0), SIMD4(n3.columns.1, 0), SIMD4(n3.columns.2, 0), SIMD4(0, 0, 0, 1)))
            x.color = SIMD4(color, 1)
            x.params = SIMD4(kind, m.col == nil ? 0 : 1, rough, coat)
            x.sheen = sheen
            enc.setVertexBuffer(m.pos, offset: 0, index: 0)
            enc.setVertexBuffer(m.nor, offset: 0, index: 1)
            enc.setVertexBuffer(m.col ?? m.nor, offset: 0, index: 2)
            enc.setVertexBytes(&x, length: MemoryLayout<Uniforms>.stride, index: 3)
            enc.setFragmentBytes(&x, length: MemoryLayout<Uniforms>.stride, index: 3)
            enc.drawIndexedPrimitives(type: .triangle, indexCount: m.count, indexType: .uint32, indexBuffer: m.idx, indexBufferOffset: 0)
        }

        draw(body, model, kind: 0, color: .one, rough: 0.88, sheen: SIMD4(colors["sheen"]!, 0.35))
        if let w = whisker { draw(w, model, kind: 1, color: colors["whisker"]!, rough: 0.5) }
        for e in eyes {
            if pose.lid > 0.04 {
                var lid = matrix_identity_float4x4
                lid.columns.1.y = pose.lid
                let m = model * e.frame * lid
                draw(e.eye, m, kind: 3, color: colors["eye"]!, rough: 0.12, coat: 1)
                if let g = e.glow { draw(g, m, kind: 3, color: e.glowColor, rough: 0.2, coat: 1) }
                draw(e.shine, m, kind: 2, color: .one, rough: 1)
            }
            if pose.lineShown, let l = e.line { draw(l, model, kind: 1, color: colors["line"]!, rough: 0.9) }
        }
    }

    static let shader = """
    #include <metal_stdlib>
    using namespace metal;
    struct U { float4x4 model; float4x4 viewProj; float4x4 normalMat; float4 camPos; float4 color; float4 params; float4 sheen;
               float4 keyDir; float4 keyCol; float4 rimDir; float4 rimCol; float4 hemiSky; float4 hemiGround; float4 env; };
    struct VOut { float4 pos [[position]]; float3 wpos; float3 n; float3 col; };
    constant float PI = 3.14159265;

    vertex VOut vmain(uint vid [[vertex_id]], const device packed_float3* P [[buffer(0)]], const device packed_float3* N [[buffer(1)]],
                      const device packed_float3* C [[buffer(2)]], constant U& u [[buffer(3)]]) {
        VOut o;
        float4 w = u.model * float4(float3(P[vid]), 1.0);
        o.wpos = w.xyz;
        o.pos = u.viewProj * w;
        o.n = (u.normalMat * float4(float3(N[vid]), 0.0)).xyz;
        o.col = u.params.y > 0.5 ? float3(C[vid]) : u.color.rgb;
        return o;
    }

    float D_GGX(float a, float NH) { float a2 = a * a; float d = NH * NH * (a2 - 1.0) + 1.0; return a2 / (PI * d * d); }
    float V_GGX(float a, float NL, float NV) {
        float a2 = a * a;
        float gv = NL * sqrt(a2 + (1.0 - a2) * NV * NV), gl = NV * sqrt(a2 + (1.0 - a2) * NL * NL);
        return 0.5 / max(gv + gl, 1e-6);
    }
    float F_Schlick(float f0, float VH) { return f0 + (1.0 - f0) * pow(1.0 - VH, 5.0); }
    float D_Charlie(float r, float NH) { float a = r * r, inv = 1.0 / a, s2 = max(1.0 - NH * NH, 1e-4); return (2.0 + inv) * pow(s2, inv * 0.5) / (2.0 * PI); }
    float V_Neubelt(float NV, float NL) { return saturate(1.0 / (4.0 * (NL + NV - NL * NV))); }

    float3 direct(float3 N, float3 V, float3 L, float3 lc, float3 albedo, float rough, float coat, float4 sheen) {
        float NL = saturate(dot(N, L));
        if (NL <= 0.0) return float3(0.0);
        float3 H = normalize(L + V);
        float NH = saturate(dot(N, H)), NV = saturate(abs(dot(N, V)) + 1e-4), VH = saturate(dot(V, H));
        float a = max(rough * rough, 0.0016);
        float3 c = lc * NL * (albedo / PI + F_Schlick(0.04, VH) * V_GGX(a, NL, NV) * D_GGX(a, NH));
        if (sheen.w > 0.0) c += lc * NL * sheen.rgb * D_Charlie(sheen.w, NH) * V_Neubelt(NV, NL);
        if (coat > 0.0) { float ac = 0.0009; c += lc * NL * coat * F_Schlick(0.04, VH) * V_GGX(ac, NL, NV) * D_GGX(ac, NH); }
        return c;
    }

    // a bright room around the toy (RoomEnvironment): light from above and the sides, darker floor
    float3 room(float3 R) { float t = R.y * 0.5 + 0.5; return mix(float3(0.35), float3(1.0), smoothstep(0.0, 1.0, t)); }

    float3 neutral(float3 c) {   // Khronos PBR Neutral (three: NeutralToneMapping)
        const float start = 0.76, desat = 0.15;
        float x = min(c.r, min(c.g, c.b));
        float off = x < 0.08 ? x - 6.25 * x * x : 0.04;
        c -= off;
        float peak = max(c.r, max(c.g, c.b));
        if (peak < start) return c;
        float d = 1.0 - start;
        float np = 1.0 - d * d / (peak + d - start);
        c *= np / peak;
        float g = 1.0 - 1.0 / (desat * (peak - np) + 1.0);
        return mix(c, float3(np), g);
    }

    fragment float4 fmain(VOut in [[stage_in]], constant U& u [[buffer(3)]]) {
        int kind = int(u.params.x + 0.5);
        float3 albedo = in.col;
        if (kind == 2) return float4(neutral(albedo), 1.0);
        float3 N = normalize(in.n), V = normalize(u.camPos.xyz - in.wpos);
        float rough = u.params.z, coat = u.params.w;
        float3 c = direct(N, V, u.keyDir.xyz, u.keyCol.rgb, albedo, rough, coat, u.sheen)
                 + direct(N, V, u.rimDir.xyz, u.rimCol.rgb, albedo, rough, coat, u.sheen);
        float3 hemi = mix(u.hemiGround.rgb, u.hemiSky.rgb, dot(N, float3(0.0, 1.0, 0.0)) * 0.5 + 0.5);
        c += albedo * hemi / PI;
        c += albedo * u.env.x * u.env.y;
        float NV = saturate(dot(N, V));
        float3 R = reflect(-V, N);
        float fres = 0.04 + 0.96 * pow(1.0 - NV, 5.0);
        c += room(R) * u.env.x * u.env.z * fres * (1.0 - rough) * (1.0 - rough);
        if (coat > 0.0) c += room(R) * u.env.x * u.env.z * coat * fres;
        if (u.sheen.w > 0.0) c += u.sheen.rgb * u.env.x * u.env.w * pow(1.0 - NV, 2.0);
        return float4(neutral(c), 1.0);
    }
    """
}
