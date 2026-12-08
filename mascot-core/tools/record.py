"""Record the JavaScript mascot as golden cases for the Rust core.
python3 tools/record.py <mascot.html> <out dir>
Writes <out>/rig.json (everything the page's setup worked out) and <out>/golden/: events.json, state.json (every
step) and body_<n>.f32 / nor_<n>.f32 / whisker_<n>.f32 (every 5th step). Needs Playwright with Chromium."""
import asyncio, base64, json, os, sys, functools, http.server, threading
from playwright.async_api import async_playwright

page, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
os.makedirs(os.path.join(out, "golden"), exist_ok=True)
CLOCK = """(() => { let now = 0; const q = []; performance.now = () => now;
 window.requestAnimationFrame = cb => { q.push(cb); return q.length; };
 window.__step = dt => { now += dt; const c = q.splice(0); for (const f of c) f(now); return q.length; }; })();"""
STEPS, EVERY = 300, 5
EVENTS = {10: [["kick", 2.6]], 15: [["blink", 0.45]], 40: [["hop", 0.06]], 80: [["flick", 0, 9]], 120: [["boing", 1.1]],
          150: [["flick", 1, 6]], 170: [["hop", 0.48]], 230: [["blink", 0]], 260: [["kick", 1.0]]}
JS = {"kick": "__toy.kick(%s)", "blink": "__toy.blink(%s)", "hop": "__toy.hop(%s)", "flick": "__toy.flick(%s, %s)", "boing": "__toy.boing(%s)"}

# serve the page's folder: module scripts do not load from file://
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=os.path.dirname(page))
handler.log_message = lambda *a: None
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
threading.Thread(target=srv.serve_forever, daemon=True).start()
url = f"http://127.0.0.1:{srv.server_address[1]}/{os.path.basename(page)}#mascot&debug"

async def main():
    async with async_playwright() as p:
        b = await p.chromium.launch(args=["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        ctx = await b.new_context(viewport={"width": 144, "height": 156}, device_scale_factor=2)
        pg = await ctx.new_page(); errs = []
        pg.on("pageerror", lambda e: errs.append(str(e)))
        await pg.add_init_script(CLOCK); await pg.goto(url)
        for _ in range(300):
            await pg.wait_for_timeout(100)
            if not await pg.evaluate("!!document.getElementById('load')"): break
        await pg.evaluate("__toy.script(); __toy.nosleep()")
        open(os.path.join(out, "rig.json"), "w").write(await pg.evaluate("__toy.exportRig()"))
        states = []
        for n in range(STEPS):
            for ev in EVENTS.get(n, []):
                await pg.evaluate(JS[ev[0]] % tuple(ev[1:]))
            await pg.evaluate("__step(33.3333)")
            f = await pg.evaluate("__toy.frame()")
            if n % EVERY == 0 or n == STEPS - 1:
                for k, name in (("body", "body"), ("bnor", "nor"), ("whisker", "whisker")):
                    if f[k]: open(os.path.join(out, "golden", f"{name}_{n:03d}.f32"), "wb").write(base64.b64decode(f[k]))
            for k in ("body", "bnor", "whisker"): f.pop(k)
            states.append(f)
        json.dump(states, open(os.path.join(out, "golden", "state.json"), "w"))
        json.dump({str(k): v for k, v in EVENTS.items()}, open(os.path.join(out, "golden", "events.json"), "w"))
        print("steps", STEPS, "errors", errs)
        await b.close()
asyncio.run(main())
srv.shutdown()
