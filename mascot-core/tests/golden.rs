//! Replays the frames recorded from the JavaScript mascot (tools/record.py): the same events at the same steps,
//! then compares every value. `cargo test --release -- --nocapture`; cases from ./cases or $MASCOT_CASES.

use mascot_core::Mascot;
use std::{fs, path::Path};

fn f32s(p: &Path) -> Vec<f32> {
    fs::read(p)
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

/// The few JSON shapes state.json and events.json use: numbers, bools, arrays, objects.
#[derive(Debug)]
enum J {
    N(f64),
    B(bool),
    A(Vec<J>),
    O(Vec<(String, J)>),
    Null,
}

fn parse(s: &str) -> J {
    fn val(b: &[u8], i: &mut usize) -> J {
        while b[*i].is_ascii_whitespace() {
            *i += 1;
        }
        match b[*i] {
            b'[' => {
                *i += 1;
                let mut v = Vec::new();
                loop {
                    while b[*i].is_ascii_whitespace() || b[*i] == b',' {
                        *i += 1;
                    }
                    if b[*i] == b']' {
                        *i += 1;
                        return J::A(v);
                    }
                    v.push(val(b, i));
                }
            }
            b'{' => {
                *i += 1;
                let mut v = Vec::new();
                loop {
                    while b[*i].is_ascii_whitespace() || b[*i] == b',' {
                        *i += 1;
                    }
                    if b[*i] == b'}' {
                        *i += 1;
                        return J::O(v);
                    }
                    *i += 1; // opening quote of the key
                    let st = *i;
                    while b[*i] != b'"' {
                        *i += 1;
                    }
                    let key = std::str::from_utf8(&b[st..*i]).unwrap().to_string();
                    *i += 1;
                    while b[*i] != b':' {
                        *i += 1;
                    }
                    *i += 1;
                    v.push((key, val(b, i)));
                }
            }
            b'"' => {
                *i += 1;
                while b[*i] != b'"' {
                    *i += 1;
                }
                *i += 1;
                J::Null
            }
            b't' => {
                *i += 4;
                J::B(true)
            }
            b'f' => {
                *i += 5;
                J::B(false)
            }
            b'n' => {
                *i += 4;
                J::Null
            }
            _ => {
                let st = *i;
                while matches!(b[*i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
                    *i += 1;
                }
                J::N(std::str::from_utf8(&b[st..*i]).unwrap().parse().unwrap())
            }
        }
    }
    val(s.as_bytes(), &mut 0)
}

impl J {
    fn get(&self, k: &str) -> &J {
        match self {
            J::O(v) => &v.iter().find(|(a, _)| a == k).unwrap().1,
            _ => panic!("not an object"),
        }
    }
    fn n(&self) -> f64 {
        match self {
            J::N(x) => *x,
            J::B(b) => *b as u8 as f64,
            _ => panic!("not a number: {self:?}"),
        }
    }
    fn arr(&self) -> &[J] {
        match self {
            J::A(v) => v,
            _ => panic!("not an array"),
        }
    }
}

fn worst(a: &[f32], b: &[f32]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (*x as f64 - *y as f64).abs())
        .fold(0.0, f64::max)
}

#[test]
fn golden() {
    let root = std::env::var("MASCOT_CASES").unwrap_or_else(|_| "cases".into());
    let Ok(dir) = fs::read_dir(&root) else {
        println!(
            "no golden cases in {root}: record them with tools/record.py (see README) — skipped"
        );
        return;
    };
    let mut cases: Vec<_> = dir.flatten().map(|e| e.path()).collect();
    cases.sort();
    let tol = 1e-5;
    let mut bad = 0;
    for dir in &cases {
        let mut m = Mascot::load(&fs::read(dir.join("mascot.bin")).unwrap(), 1).unwrap();
        m.scripted = true;
        let g = dir.join("golden");
        let states = parse(&fs::read_to_string(g.join("state.json")).unwrap());
        let (mut w_state, mut w_body, mut w_nor, mut w_wh, mut checked) =
            (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0);
        // events.json holds names as strings, which this tiny parser drops: read them by hand instead
        let ev_text = fs::read_to_string(g.join("events.json")).unwrap();
        let mut todo: Vec<(usize, String, Vec<f64>)> = Vec::new();
        for part in ev_text.trim_matches(|c| c == '{' || c == '}').split("]], ") {
            let (k, rest) = part.split_once(':').unwrap();
            let step: usize = k.trim().trim_matches('"').parse().unwrap();
            for item in rest.split("], [") {
                let item = item.replace(['[', ']'], "");
                let mut it = item
                    .split(',')
                    .map(|s| s.trim().trim_matches('"').to_string());
                let name = it.next().unwrap();
                let args = it.map(|s| s.parse().unwrap()).collect();
                todo.push((step, name, args));
            }
        }
        for (n, st) in states.arr().iter().enumerate() {
            for (_, name, a) in todo.iter().filter(|(s, _, _)| *s == n) {
                match name.as_str() {
                    "kick" => m.kick(
                        a[0] * std::env::var("MASCOT_NUDGE")
                            .map(|v| v.parse::<f64>().unwrap())
                            .unwrap_or(1.0),
                    ),
                    "blink" => m.blink(a[0]),
                    "hop" => m.hop(a[0]),
                    "flick" => m.flick(a[0] as usize, a[1]),
                    "boing" => m.boing(a[0]),
                    other => panic!("unknown event {other}"),
                }
            }
            m.step(0.033);
            let mut d = 0.0f64;
            for (k, v) in [
                ("s", m.s),
                ("vs", m.vs),
                ("y", m.y),
                ("vy", m.vy),
                ("t", m.t),
            ] {
                d = d.max((st.get(k).n() - v).abs());
            }
            d = d.max((st.get("air").n() - m.air as u8 as f64).abs());
            for (e, js) in m.ears.iter().zip(st.get("ears").arr()) {
                let js = js.arr();
                for (k, v) in [e.th[0], e.th[1], e.om[0], e.om[1]].iter().enumerate() {
                    d = d.max((js[k].n() - v).abs());
                }
            }
            for js in st.get("lids").arr() {
                d = d.max((js.n() - m.lid()).abs());
            }
            for js in st.get("lines").arr() {
                d = d.max((js.n() - (m.eyes.open < 0.3) as u8 as f64).abs());
            }
            for (k, js) in st.get("model").arr().iter().enumerate() {
                d = d.max((js.n() - m.model.0[k]).abs());
            }
            w_state = w_state.max(d);
            let tag = format!("{n:03}");
            let bp = g.join(format!("body_{tag}.f32"));
            if bp.exists() {
                w_body = w_body.max(worst(&f32s(&bp), &m.body_pos));
                w_nor = w_nor.max(worst(&f32s(&g.join(format!("nor_{tag}.f32"))), &m.body_nor));
                let wp = g.join(format!("whisker_{tag}.f32"));
                if wp.exists() {
                    w_wh = w_wh.max(worst(&f32s(&wp), &m.wh_pos));
                }
                checked += 1;
            }
        }
        let ok = w_state < tol && w_body < tol && w_nor < tol && w_wh < tol;
        bad += !ok as usize;
        println!("{}: {} steps, {checked} full frames | worst state {w_state:.2e}, body {w_body:.2e}, normals {w_nor:.2e}, whiskers {w_wh:.2e} | {}",
                 dir.display(), states.arr().len(), if ok { "match" } else { "DIFFERENT" });
    }
    println!("matched {}/{}", cases.len() - bad, cases.len());
    assert_eq!(bad, 0);
}
