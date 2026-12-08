//
//  ScriptLocator.swift — หา claude-usage.sh ให้เจอ
//
//  ลำดับการค้นหา (ตาม app/PLAN.md):
//    0) env `CLAUDE_USAGE_SCRIPT` ตั้งไว้ (ไม่ว่าง) = **คำสั่ง** — ใช้ path นั้นตัวเดียว
//       ไม่มีไฟล์ก็ error ที่ path นั้น ห้ามแอบตกไปใช้ตัวใน bundle (ไม่งั้นเทสต์/ดีบักหลอกตัวเอง)
//    1) `Bundle.main` → Contents/Resources/claude-usage.sh  (ตอนรันเป็น .app จริง)
//    2) โฟลเดอร์ของไบนารีและโฟลเดอร์แม่ขึ้นไปไม่เกิน 6 ชั้น (ตอน dev: `swift run` จาก app/.build/debug
//       → เจอ claude-usage.sh ที่ราก repo)
//  ไม่เจอเลย → throw `UsageError.scriptNotFound` (ข้อความสั้น; รายการ path เต็มอยู่ใน diagnosticDescription)
//
//  ตั้งแต่ 30 พ.ย. 2026: ถ้าใน bundle มีไบนารี `claude-usage` (ตัว Rust จาก ~/dev/rust/claude-usage-rs
//  ที่ build-app.sh copy มาให้) `find` จะคืนตัวนั้นก่อนสคริปต์ — ผล `--json` เหมือนกัน ใช้ไฟล์ใน ~/.claude
//  ชุดเดียวกัน · ไม่มีไบนารี (ตอน dev หรือ build โดยไม่มีตัว Rust) = ใช้ claude-usage.sh ตามเดิม
//  env `CLAUDE_USAGE_SCRIPT` ยังชนะทุกอย่าง
//

import Foundation

public enum ScriptLocator {
    public static let scriptName = "claude-usage.sh"
    /// ไบนารี Rust ที่ทำงานแทนสคริปต์ (อยู่ใน Contents/Resources ของ .app เท่านั้น)
    public static let binaryName = "claude-usage"

    /// ไบนารีใน bundle ที่รันได้ — nil = ไม่มี (ใช้สคริปต์)
    public static func bundledBinary(bundle: Bundle = .main) -> URL? {
        let url = bundle.bundleURL.appendingPathComponent("Contents/Resources/\(binaryName)")
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), !isDir.boolValue,
              FileManager.default.isExecutableFile(atPath: url.path) else { return nil }
        return url.standardizedFileURL
    }

    /// path ที่ env บังคับไว้ — nil = ไม่ได้ตั้ง (หรือตั้งเป็นค่าว่าง)
    public static func envOverride(_ env: [String: String] = ProcessInfo.processInfo.environment) -> URL? {
        guard let raw = env["CLAUDE_USAGE_SCRIPT"], !raw.isEmpty else { return nil }
        return URL(fileURLWithPath: (raw as NSString).expandingTildeInPath)
    }

    public static func candidates(bundle: Bundle = .main,
                                  env: [String: String] = ProcessInfo.processInfo.environment) -> [URL] {
        if let override = envOverride(env) { return [override] }
        var urls: [URL] = []
        if let inBundle = bundle.url(forResource: "claude-usage", withExtension: "sh") {
            urls.append(inBundle)
        }
        urls.append(bundle.bundleURL.appendingPathComponent("Contents/Resources/\(scriptName)"))

        // ไล่ขึ้นจากโฟลเดอร์ของไบนารี (ครอบทั้ง .app/Contents/MacOS และ .build/debug ตอน dev)
        if let exeDir = bundle.executableURL?.deletingLastPathComponent() {
            var dir = exeDir.standardizedFileURL
            for _ in 0..<6 {
                urls.append(dir.appendingPathComponent(scriptName))
                urls.append(dir.appendingPathComponent("Resources/\(scriptName)"))
                let parent = dir.deletingLastPathComponent().standardizedFileURL
                if parent == dir { break }
                dir = parent
            }
        }
        return urls
    }

    public static func find(bundle: Bundle = .main,
                            env: [String: String] = ProcessInfo.processInfo.environment) throws -> URL {
        if envOverride(env) == nil, let binary = bundledBinary(bundle: bundle) { return binary }
        let tried = candidates(bundle: bundle, env: env)
        for url in tried where FileManager.default.fileExists(atPath: url.path) {
            return url.standardizedFileURL
        }
        throw UsageError.scriptNotFound(tried: tried.map(\.path))
    }
}
