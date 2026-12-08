# mascot-core

The 3D cat on the Claude Usage card. Rust (standard library only) runs the motion: the squash spring and hops,
the ear, whisker and tail springs, blinking, random twitches, taps and drag-to-turn (locked where you let go).
The app draws it with Metal (`app/Sources/MascotRender`) and loads this library with `dlopen`.

It is a port of the plush-toy-3d web page's mascot mode (`assets/viewer.html`, `#mascot`). The page's setup
(ear and whisker bindings, eye frames, tail chain) is exported once and replayed here, and every frame is checked
against frames recorded from the page.

## Make or update the cat

```sh
python3 ../mascot/make_mascot.py <toy page from `toy.py web`>      # mascot/mascot.html (the web fallback)
python3 tools/record.py ../mascot/mascot.html cases/cat              # rig.json + golden frames from the page
python3 tools/pack.py cases/cat/rig.json ../mascot/mascot.bin        # the data the Rust core reads
cp ../mascot/mascot.bin cases/cat/mascot.bin
cargo test --release -- --nocapture                                  # must print "matched 1/1"
cargo build --release                                                # build-app.sh also runs this when cargo is installed
bash ../app/scripts/install-app.sh
```

`cases/` holds the recordings and stays out of git.

## Checks

- `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings`, `cargo test --release`
- golden: 300 steps (squeeze, blinks, hops, ear flicks, whisker boing, drop), full vertex arrays every 5th step.
  Worst difference: state 4e-15, vertices 1.2e-7 (one float32 step). `MASCOT_NUDGE=1.01` changes the first
  squeeze by 1 % and must fail.
- `swift run --package-path ../app MascotRenderCheck ../mascot out.png [poke | turn=yaw,pitch]` (after `cargo build --release`) draws a frame
  to PNG and times step + upload + draw.

## Measured (Mac mini M4, card visible, 60 s)

| | CPU (% of one core) |
|---|---|
| web page in WKWebView, 30 fps all the time | 26.8 % |
| web page, drawing only while something moves | 5.5 % |
| Rust + Metal, drawing only while something moves | 1.6–2.3 % |

One frame (Rust step + copy to the GPU + Metal draw + wait) takes about 0.9 ms.
