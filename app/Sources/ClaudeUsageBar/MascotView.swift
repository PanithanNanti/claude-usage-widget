//
//  MascotView.swift — แมว 3D นั่งบนขอบการ์ด (แทนคาปิบาร่า 2D)
//
//  ตัวแมวคือหน้าเว็บ three.js จาก skill plush-toy-3d (`toy.py web` โหมด #mascot): โมเดล 3D จริง
//  โยกตัว กระพริบตา หูและหนวดเด้งด้วยฟิสิกส์สปริง แตะแล้วหลับตายิ้ม — เปิดใน WKWebView พื้นใส
//
//  • ไฟล์อยู่ใน bundle ที่ Contents/Resources/mascot/ (mascot.html + three.js ในเครื่อง) ไม่ต้องใช้เน็ต
//  • เสิร์ฟผ่าน scheme ของเราเอง `mascot://app/…` ไม่ใช่ file:// เพราะ WebKit ไม่ยอมโหลด ES module
//    จาก file:// (origin เป็น null → import three.js ไม่ได้)
//  • หน้าเว็บวาดเองที่ 30 fps และหยุดสนิทเมื่อการ์ดถูกซ่อน (`__mascot.pause(true)`)
//  • ไม่มีโฟลเดอร์ mascot (หรือโหลดไม่ขึ้น) → CardRoot กลับไปใช้ CapybaraView เดิม
//

import SwiftUI
import AppKit
import WebKit

enum MascotPage {

    /// โฟลเดอร์ที่มี mascot.html: ใน .app → Resources/mascot, ตอน dev → ไล่หาโฟลเดอร์ mascot/ ที่รากของ repo
    static let folder: URL? = {
        if let inBundle = Bundle.main.resourceURL?.appendingPathComponent("mascot"),
           FileManager.default.fileExists(atPath: inBundle.appendingPathComponent("mascot.html").path) {
            return inBundle
        }
        let start = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments.first ?? ".")
        var dir = start.deletingLastPathComponent().standardizedFileURL
        for _ in 0..<8 {
            let candidate = dir.appendingPathComponent("mascot")
            if FileManager.default.fileExists(atPath: candidate.appendingPathComponent("mascot.html").path) { return candidate }
            let parent = dir.deletingLastPathComponent().standardizedFileURL
            if parent == dir { break }
            dir = parent
        }
        return nil
    }()

    static var available: Bool { folder != nil }
}

/// เสิร์ฟไฟล์ในโฟลเดอร์ mascot ให้ WebKit ที่ `mascot://app/<path>` (อ่านได้เฉพาะในโฟลเดอร์นี้)
final class MascotSchemeHandler: NSObject, WKURLSchemeHandler {
    private let root: URL

    init(root: URL) { self.root = root.standardizedFileURL }

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url else { return task.didFailWithError(URLError(.badURL)) }
        let file = root.appendingPathComponent(String(url.path.drop(while: { $0 == "/" }))).standardizedFileURL
        guard file.path.hasPrefix(root.path + "/"), let data = try? Data(contentsOf: file) else {
            return task.didFailWithError(URLError(.fileDoesNotExist))
        }
        let mime: String
        switch file.pathExtension.lowercased() {
        case "html": mime = "text/html"
        case "js", "mjs": mime = "text/javascript"
        case "json": mime = "application/json"
        default: mime = "application/octet-stream"
        }
        let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                                       headerFields: ["Content-Type": "\(mime); charset=utf-8",
                                                      "Content-Length": String(data.count)])!
        task.didReceive(response)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

/// WKWebView พื้นใส — รับคลิกเฉพาะในกรอบของตัวแมว ที่เหลือปล่อยผ่านไปที่การ์ด
final class MascotWebView: WKWebView {
    /// กรอบตัวแมวบนจอ (พิกัด CSS: ซ้ายบน = 0,0) ที่หน้าเว็บส่งมา; ยังไม่มี = ไม่รับคลิก
    var toyBox: CGRect = .zero

    override func hitTest(_ point: NSPoint) -> NSView? {
        let p = convert(point, from: superview)
        let css = CGPoint(x: p.x, y: isFlipped ? p.y : bounds.height - p.y)
        return toyBox.contains(css) ? super.hitTest(point) : nil
    }

    /// การ์ดอยู่ระดับ desktop: คลิกแรกต้องถึงแมวเลย ไม่ใช่แค่ทำให้หน้าต่าง active
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

struct MascotView: NSViewRepresentable {
    /// false = การ์ดถูกซ่อน/ย่อ → หยุดวาด
    var animating: Bool

    final class Coordinator: NSObject, WKScriptMessageHandler {
        weak var webView: MascotWebView?

        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            guard message.name == "mascotBox", let b = message.body as? [Double], b.count == 4 else { return }
            webView?.toyBox = CGRect(x: b[0], y: b[1], width: b[2] - b[0], height: b[3] - b[1])
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> MascotWebView {
        let config = WKWebViewConfiguration()
        if let folder = MascotPage.folder {
            config.setURLSchemeHandler(MascotSchemeHandler(root: folder), forURLScheme: "mascot")
        }
        config.userContentController.add(context.coordinator, name: "mascotBox")   // หน้าเว็บส่งกรอบตัวแมวมาเอง

        let view = MascotWebView(frame: NSRect(x: 0, y: 0, width: Metrics.capyWidth, height: Metrics.capyHeight),
                                 configuration: config)
        view.setValue(false, forKey: "drawsBackground")      // พื้นใส: เห็นการ์ดและ desktop ด้านหลัง
        view.underPageBackgroundColor = .clear
        context.coordinator.webView = view
        if let url = URL(string: "mascot://app/mascot.html#mascot") {
            view.load(URLRequest(url: url))
        }
        return view
    }

    func updateNSView(_ view: MascotWebView, context: Context) {
        view.evaluateJavaScript("window.__mascot && __mascot.pause(\(!animating))", completionHandler: nil)
    }

    static func dismantleNSView(_ view: MascotWebView, coordinator: Coordinator) {
        view.configuration.userContentController.removeScriptMessageHandler(forName: "mascotBox")
    }
}
