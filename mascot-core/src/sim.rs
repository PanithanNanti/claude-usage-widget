//! The mascot's motion, frame by frame: the squash spring and hops, the tail chain, ear springs, whisker springs,
//! blinking, the random twitches, and what a tap hits. A port of the plush-toy-3d page's mascot mode (viewer.html:
//! tick, tailStep/Apply, earsStep/Apply, whiskersStep/Apply, eyesStep, moving, faceTap); tests/golden.rs replays
//! frames recorded from that page.

use crate::math::{M4, Q, V3};
use crate::pack::Pack;

pub struct Ear {
    pub tip: V3,
    pub base: V3,
    pub len: f64,
    e1: V3,
    e2: V3,
    k: f64,
    c: f64,
    gain: f64,
    max: f64,
    idx: Vec<u32>,
    w: Vec<f32>,
    pub th: [f64; 2],
    pub om: [f64; 2],
    hist: Vec<V3>,
    next: f64,
}

pub struct Whisker {
    pub root: V3,
    ax: V3,
    pub len: f64,
    k: f64,
    c: f64,
    gain: f64,
    idx: Vec<u32>,
    shape: Vec<f32>,
    pub d: V3,
    pub v: V3,
    hist: Vec<V3>,
}

pub struct Tail {
    p0: Vec<V3>,
    seg_len: Vec<f64>,
    dir0: Vec<V3>,
    s: Vec<f64>,
    stiff: Vec<f64>,
    amp: f64,
    per: f64,
    damp: f64,
    bind: Vec<f32>,
    pub p: Vec<V3>,
    pub v: Vec<V3>,
    root_w: Vec<V3>,
    pub wag: bool,
    wag_t: f64,
}

pub struct Eyes {
    pub count: usize,
    blink_t: Option<f64>,
    hold: f64,
    double: bool,
    next: f64,
    every: f64,
    pub open: f64,
}

pub struct Mascot {
    pub pack: Pack,
    body_p0: Vec<f32>,
    body_n0: Vec<f32>,
    wh_p0: Vec<f32>,
    pub body_pos: Vec<f32>,
    pub body_nor: Vec<f32>,
    pub wh_pos: Vec<f32>,
    rest_inner: M4,
    pub model: M4,
    k: f64,
    d: f64,
    g: f64,
    soft: f64,
    bottom_y: f64,
    pub y: f64,
    pub vy: f64,
    pub air: bool,
    pub s: f64,
    pub vs: f64,
    rest: f64,
    pub t: f64,
    pub size: f64,
    pub ears: Vec<Ear>,
    pub whiskers: Vec<Whisker>,
    pub tail: Option<Tail>,
    pub eyes: Eyes,
    /// tests: no random blinks or twitches, flicks always the same way
    pub scripted: bool,
    rng: u64,
    pub body_dirty: bool,
    pub whisker_dirty: bool,
    /// turned by dragging: yaw about the toy's own vertical, pitch about the screen's horizontal (X) axis
    pub yaw: f64,
    pub pitch: f64,
    pub dragging: bool,
    centre: V3,
}

fn n_items(p: &Pack, name: &str) -> usize {
    p.f64(&format!("{name}.n")).map(|v| v as usize).unwrap_or(0)
}

fn v3s(a: &[f64]) -> Vec<V3> {
    a.as_chunks::<3>()
        .0
        .iter()
        .map(|c| V3::new(c[0], c[1], c[2]))
        .collect()
}

impl Mascot {
    pub fn load(bytes: &[u8], seed: u64) -> Result<Mascot, String> {
        let p = Pack::parse(bytes)?;
        let body_p0 = p.f32s("body.pos")?.to_vec();
        let body_n0 = p.f32s("body.nor")?.to_vec();
        let wh_p0 = if p.has("whisker.pos") {
            p.f32s("whisker.pos")?.to_vec()
        } else {
            Vec::new()
        };
        let model_rest = M4::from(p.f64s("model")?);
        let y0 = p.f64("pivot_y")?;
        let mut rng = seed | 1;
        let mut rand = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut ears = Vec::new();
        for i in 0..n_items(&p, "ears") {
            let e = |k: &str| format!("ears.{i}.{k}");
            ears.push(Ear {
                tip: p.v3(&e("tip"))?,
                base: p.v3(&e("base"))?,
                len: p.f64(&e("len"))?,
                e1: p.v3(&e("e1"))?,
                e2: p.v3(&e("e2"))?,
                k: p.f64(&e("k"))?,
                c: p.f64(&e("c"))?,
                gain: p.f64(&e("gain"))?,
                max: p.f64(&e("max"))?,
                idx: p.u32s(&e("idx"))?.to_vec(),
                w: p.f32s(&e("w"))?.to_vec(),
                th: [0.0; 2],
                om: [0.0; 2],
                hist: Vec::new(),
                next: 2.0 + rand() * 5.0,
            });
        }
        let mut whiskers = Vec::new();
        for i in 0..n_items(&p, "whiskers") {
            let e = |k: &str| format!("whiskers.{i}.{k}");
            whiskers.push(Whisker {
                root: p.v3(&e("root"))?,
                ax: p.v3(&e("ax"))?,
                len: p.f64(&e("len"))?,
                k: p.f64(&e("k"))?,
                c: p.f64(&e("c"))?,
                gain: p.f64(&e("gain"))?,
                idx: p.u32s(&e("idx"))?.to_vec(),
                shape: p.f32s(&e("shape"))?.to_vec(),
                d: V3::ZERO,
                v: V3::ZERO,
                hist: Vec::new(),
            });
        }
        let tail = if p.has("tail.P0") {
            let p0 = v3s(p.f64s("tail.P0")?);
            Some(Tail {
                p: p0.clone(),
                v: vec![V3::ZERO; p0.len()],
                seg_len: p.f64s("tail.segLen")?.to_vec(),
                dir0: v3s(p.f64s("tail.dir0")?),
                s: p.f64s("tail.s")?.to_vec(),
                stiff: p.f64s("tail.stiff")?.to_vec(),
                amp: p.f64("tail.amp")?,
                per: p.f64("tail.per")?,
                damp: p.f64("tail.damp")?,
                bind: p.f32s("tail.bind")?.to_vec(),
                p0,
                root_w: Vec::new(),
                wag: false,
                wag_t: 0.0,
            })
        } else {
            None
        };
        let eyes = Eyes {
            count: n_items(&p, "eyes"),
            blink_t: None,
            hold: 0.0,
            double: false,
            next: 1.5 + rand() * 2.0,
            every: p.f64("blink.every").unwrap_or(3.2),
            open: 1.0,
        };
        let seed2 = (rand() * 9.0e15) as u64;
        // the toy's middle, where dragging turns it
        let (mut lo, mut hi) = (
            V3::new(f64::MAX, f64::MAX, f64::MAX),
            V3::new(f64::MIN, f64::MIN, f64::MIN),
        );
        for c in body_p0.as_chunks::<3>().0 {
            let v = V3::new(c[0] as f64, c[1] as f64, c[2] as f64);
            lo = V3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z));
            hi = V3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z));
        }
        let centre = M4::translate(0.0, -y0, 0.0)
            .mul(&model_rest)
            .point((lo + hi) * 0.5);
        Ok(Mascot {
            body_pos: body_p0.clone(),
            body_nor: body_n0.clone(),
            wh_pos: wh_p0.clone(),
            body_p0,
            body_n0,
            wh_p0,
            rest_inner: M4::translate(0.0, -y0, 0.0).mul(&model_rest),
            model: model_rest,
            k: p.f64("squash.K")?,
            d: p.f64("squash.D")?,
            g: p.f64("squash.G")?,
            soft: p.f64("squash.soft")?,
            bottom_y: p.f64("squash.bottomY")?,
            y: p.f64("squash.y")?,
            vy: 0.0,
            air: false,
            s: 0.0,
            vs: 0.0,
            rest: 0.0,
            t: 0.0,
            size: p.f64("size")?,
            ears,
            whiskers,
            tail,
            eyes,
            scripted: false,
            rng: seed2 | 1,
            body_dirty: true,
            whisker_dirty: true,
            yaw: 0.0,
            pitch: 0.0,
            dragging: false,
            centre,
            pack: p,
        })
    }

    fn rand(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    // ---- events

    pub fn kick(&mut self, v: f64) {
        self.vs += v;
    }

    pub fn hop(&mut self, h: f64) {
        self.vy = (2.0 * self.g * h).sqrt();
        self.air = true;
    }

    pub fn blink(&mut self, hold: f64) {
        if self.eyes.count == 0 {
            return;
        }
        self.eyes.blink_t = Some(0.0);
        self.eyes.hold = hold;
    }

    pub fn flick(&mut self, ear: usize, s: f64) {
        let (sign, side) = if self.scripted {
            (1.0, 0.0)
        } else {
            (
                if self.rand() < 0.5 { 1.0 } else { -1.0 },
                s * 0.6 * (self.rand() - 0.5),
            )
        };
        if let Some(e) = self.ears.get_mut(ear) {
            e.om[0] += s * sign;
            e.om[1] += side;
        }
    }

    pub fn boing(&mut self, s: f64) {
        for i in 0..self.whiskers.len() {
            let ax = self.whiskers[i].ax;
            let raw = if self.scripted {
                V3::new(0.0, 1.0, 0.0).cross(ax)
            } else {
                V3::new(self.rand() - 0.5, self.rand() - 0.5, self.rand() - 0.5)
            };
            let len = s * if self.scripted {
                1.0
            } else {
                0.7 + 0.6 * self.rand()
            };
            let w = &mut self.whiskers[i];
            w.v = w.v + raw.project_on_plane(ax).set_len(len);
        }
    }

    pub fn tail_flick(&mut self, strength: f64) {
        if let Some(t) = self.tail.as_mut() {
            let n = t.p0.len();
            let side = t.dir0[n - 2].cross(V3::new(0.0, 1.0, 0.0)).normalize();
            for j in 1..n {
                t.v[j] = t.v[j].add_scaled(side, strength * t.s[j]);
            }
        }
    }

    /// The squeeze (tap on the body): squash, a little hop, a happy squint.
    pub fn poke(&mut self) {
        self.vs += 2.2 + 2.0 * self.soft;
        if !self.air {
            self.hop(0.06);
        }
        self.blink(0.45);
    }

    // ---- dragging to turn the toy

    pub fn drag_start(&mut self) {
        self.dragging = true;
    }

    /// turn by this much (radians) while the pointer moves
    pub fn drag_by(&mut self, dyaw: f64, dpitch: f64) {
        let pi = std::f64::consts::PI;
        self.yaw = (self.yaw + dyaw + pi).rem_euclid(2.0 * pi) - pi;
        self.pitch = (self.pitch + dpitch).clamp(-0.52, 0.52);
    }

    /// let go: the toy stays turned where it is (locked), until the next drag
    pub fn drag_end(&mut self) {
        self.dragging = false;
    }

    /// set the turn directly (the app restores the angle it saved)
    pub fn set_turn(&mut self, yaw: f64, pitch: f64) {
        let pi = std::f64::consts::PI;
        self.yaw = (yaw + pi).rem_euclid(2.0 * pi) - pi;
        self.pitch = pitch.clamp(-0.52, 0.52);
    }

    /// the drag turn about the toy's middle; exactly the identity at rest (the golden frames stay exact)
    fn turn(&self) -> M4 {
        if self.yaw == 0.0 && self.pitch == 0.0 {
            return M4::identity();
        }
        let (pos, tgt, up, _) = self.camera();
        let f = tgt - pos;
        let right = V3::new(f.x, 0.0, f.z).cross(up).normalize();
        let q = |axis: V3, a: f64| {
            let r = Q::axis_angle(axis, a);
            let (x, y, z, w) = (r.x, r.y, r.z, r.w);
            M4([
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + z * w),
                2.0 * (x * z - y * w),
                0.0,
                2.0 * (x * y - z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + x * w),
                0.0,
                2.0 * (x * z + y * w),
                2.0 * (y * z - x * w),
                1.0 - 2.0 * (x * x + y * y),
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
            ])
        };
        let c = self.centre;
        M4::translate(c.x, c.y, c.z)
            .mul(&q(right, self.pitch))
            .mul(&q(V3::new(0.0, 1.0, 0.0), self.yaw))
            .mul(&M4::translate(-c.x, -c.y, -c.z))
    }

    // ---- one frame

    pub fn step(&mut self, dt: f64) {
        self.t += dt;
        if self.air {
            self.vy -= self.g * dt;
            self.y += self.vy * dt;
            if self.y <= 0.0 && self.vy < 0.0 {
                self.y = 0.0;
                self.vs += -self.vy * (0.9 + self.soft);
                self.vy = -self.vy * 0.32;
                if self.vy < 0.5 {
                    self.vy = 0.0;
                    self.air = false;
                    self.rest = 0.0;
                }
            }
        } else if self.y < self.bottom_y {
            self.rest += dt;
            if self.rest > 1.4 {
                self.y = self.bottom_y.min(self.y + dt * 0.35);
            }
        }
        self.vs += (-self.k * self.s - self.d * self.vs) * dt;
        self.s += self.vs * dt;
        self.s = self.s.clamp(-0.35, 0.45);
        let sy = 1.0 - self.s;
        let sx = 1.0 / sy.max(0.3).sqrt();
        let turn = self.turn();
        self.model = M4::translate(0.0, self.y, 0.0)
            .mul(&M4::scale(sx, sy, sx))
            .mul(&turn)
            .mul(&self.rest_inner);
        if self.tail.is_some() {
            self.tail_step(dt);
            self.tail_apply();
        }
        if !self.ears.is_empty() {
            self.ears_step(dt);
            self.ears_apply();
        }
        if !self.whiskers.is_empty() {
            self.whiskers_step(dt);
            self.whiskers_apply();
        }
        if self.eyes.count > 0 {
            self.eyes_step(dt);
        }
    }

    /// acceleration of a rest point in the world, in the mesh's own frame (three: rootAcc)
    fn root_acc(hist: &mut Vec<V3>, model: &M4, inv: &M4, p0: V3, dt: f64, cap: f64) -> V3 {
        hist.push(model.point(p0));
        if hist.len() > 3 {
            hist.remove(0);
        }
        if hist.len() < 3 || dt <= 0.0 {
            return V3::ZERO;
        }
        let a = hist[2].add_scaled(hist[1], -2.0) + hist[0];
        let a = a.over(dt * dt);
        let m = a.len().min(cap);
        inv.dir(a).normalize() * m
    }

    fn ears_step(&mut self, dt: f64) {
        let inv = self.model.invert();
        for i in 0..self.ears.len() {
            let model = self.model;
            let e = &mut self.ears[i];
            let a = Mascot::root_acc(&mut e.hist, &model, &inv, e.tip, dt, 60.0) * -e.gain;
            let al = (e.tip - e.base).cross(a).over(e.len * e.len);
            let f = [al.dot(e.e1), al.dot(e.e2)];
            if !self.scripted && self.t > self.ears[i].next {
                let s = 5.0 + 3.0 * self.rand();
                self.flick(i, s);
                let r = self.rand();
                self.ears[i].next = self.t + 8.0 + r * 12.0;
            }
            let e = &mut self.ears[i];
            let h = dt / 4.0;
            for _ in 0..4 {
                for k in 0..2 {
                    e.om[k] += (f[k] - e.k * e.th[k] - e.c * e.om[k]) * h;
                    e.th[k] = (e.th[k] + e.om[k] * h).clamp(-e.max, e.max);
                }
            }
        }
    }

    fn ears_apply(&mut self) {
        for e in &self.ears {
            let mut rv = e.e1 * e.th[0] + e.e2 * e.th[1];
            let ang = rv.len();
            if ang > 1e-6 {
                rv = rv.over(ang);
            }
            for (&vi, &w) in e.idx.iter().zip(&e.w) {
                let i = vi as usize * 3;
                let q = Q::axis_angle(rv, ang * w as f64);
                let v = q.rotate(V3::at(&self.body_p0, i) - e.base) + e.base;
                let n = q.rotate(V3::at(&self.body_n0, i));
                self.body_pos[i..i + 3].copy_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
                self.body_nor[i..i + 3].copy_from_slice(&[n.x as f32, n.y as f32, n.z as f32]);
            }
        }
        self.body_dirty = true;
    }

    fn whiskers_step(&mut self, dt: f64) {
        let (model, inv) = (self.model, self.model.invert());
        for w in &mut self.whiskers {
            let acc = (Mascot::root_acc(&mut w.hist, &model, &inv, w.root, dt, 60.0) * -w.gain)
                .project_on_plane(w.ax);
            let h = dt / 6.0;
            for _ in 0..6 {
                let f = acc.add_scaled(w.d, -w.k).add_scaled(w.v, -w.c);
                w.v = w.v.add_scaled(f, h);
                w.d = w.d.add_scaled(w.v, h);
                if w.d.len() > 0.35 * w.len {
                    w.d = w.d.set_len(0.35 * w.len);
                    w.v = w.v * 0.5;
                }
            }
        }
    }

    fn whiskers_apply(&mut self) {
        for w in &self.whiskers {
            for (&vi, &sh) in w.idx.iter().zip(&w.shape) {
                let i = vi as usize * 3;
                let b = V3::at(&self.wh_p0, i);
                let sh = sh as f64;
                self.wh_pos[i..i + 3].copy_from_slice(&[
                    (b.x + w.d.x * sh) as f32,
                    (b.y + w.d.y * sh) as f32,
                    (b.z + w.d.z * sh) as f32,
                ]);
            }
        }
        self.whisker_dirty = true;
    }

    fn tail_step(&mut self, dt: f64) {
        let model = self.model;
        let inv = model.invert();
        let t = self.tail.as_mut().unwrap();
        t.root_w.push(model.point(t.p0[0]));
        if t.root_w.len() > 3 {
            t.root_w.remove(0);
        }
        let mut acc = V3::ZERO;
        if t.root_w.len() == 3 && dt > 0.0 {
            let a = (t.root_w[2].add_scaled(t.root_w[1], -2.0) + t.root_w[0]).over(dt * dt);
            let dir = inv.dir(a).normalize();
            let dir = dir * if dir.len() != 0.0 { 1.0 } else { 0.0 };
            let mag = (t.root_w[2].add_scaled(t.root_w[1], -2.0) + t.root_w[0])
                .over(dt * dt)
                .len();
            acc = dir.set_len(mag.min(60.0));
        }
        if t.wag {
            t.wag_t += dt;
        }
        let th = if t.wag {
            t.amp * (2.0 * std::f64::consts::PI * t.wag_t / t.per).sin()
        } else {
            0.0
        };
        let up = V3::new(0.0, 1.0, 0.0);
        let n = t.p0.len();
        let h = dt / 4.0;
        for _ in 0..4 {
            for j in 1..n {
                let q = Q::axis_angle(up, th * t.s[j]);
                let tgt = q.rotate(t.p0[j] - t.p0[0]) + t.p0[0];
                let f = ((tgt - t.p[j]) * t.stiff[j])
                    .add_scaled(t.v[j], -t.damp)
                    .add_scaled(acc, -1.0);
                t.v[j] = t.v[j].add_scaled(f, h);
            }
            for j in 1..n {
                t.p[j] = t.p[j].add_scaled(t.v[j], h);
            }
            for _ in 0..3 {
                for j in 1..n {
                    let d = t.p[j] - t.p[j - 1];
                    let l = d.len();
                    let l = if l == 0.0 { 1e-6 } else { l };
                    t.p[j] = t.p[j - 1].add_scaled(d, t.seg_len[j - 1] / l);
                }
            }
        }
    }

    fn tail_apply(&mut self) {
        let t = self.tail.as_ref().unwrap();
        let n = t.p0.len();
        let mut qs: Vec<Q> = (0..n - 1)
            .map(|j| Q::from_unit_vectors(t.dir0[j], (t.p[j + 1] - t.p[j]).normalize()))
            .collect();
        qs.push(qs[qs.len() - 1]);
        for b in t.bind.as_chunks::<4>().0 {
            let (i, j, tt, w) = (b[0] as usize, b[1] as usize, b[2] as f64, b[3] as f64);
            let q = Q::slerp(qs[j], qs[j + 1], tt);
            let p0 = V3::at(&self.body_p0, i);
            let v = q.rotate(p0 - t.p0[j]) + t.p[j];
            let n0 = V3::at(&self.body_n0, i);
            let nn = q.rotate(n0);
            self.body_pos[i..i + 3].copy_from_slice(&[
                (p0.x + (v.x - p0.x) * w) as f32,
                (p0.y + (v.y - p0.y) * w) as f32,
                (p0.z + (v.z - p0.z) * w) as f32,
            ]);
            self.body_nor[i..i + 3].copy_from_slice(&[
                (n0.x + (nn.x - n0.x) * w) as f32,
                (n0.y + (nn.y - n0.y) * w) as f32,
                (n0.z + (nn.z - n0.z) * w) as f32,
            ]);
        }
        self.body_dirty = true;
    }

    fn eyes_step(&mut self, dt: f64) {
        if !self.scripted && self.eyes.blink_t.is_none() && self.t > self.eyes.next {
            self.blink(0.0);
            self.eyes.double = self.rand() < 0.2;
        }
        let mut open = 1.0;
        if let Some(bt) = self.eyes.blink_t {
            let u = bt + dt;
            self.eyes.blink_t = Some(u);
            let (shut, hold, back) = (0.07, self.eyes.hold, 0.11);
            open = if u < shut {
                1.0 - u / shut
            } else if u < shut + hold {
                0.0
            } else if u < shut + hold + back {
                (u - shut - hold) / back
            } else {
                1.0
            };
            if u >= shut + hold + back {
                self.eyes.blink_t = None;
                if self.eyes.double {
                    self.eyes.double = false;
                    self.eyes.next = self.t + 0.12;
                } else {
                    let r = self.rand();
                    self.eyes.next = self.t + self.eyes.every * (0.6 + 0.9 * r);
                }
            }
        }
        self.eyes.open = open * open * (3.0 - 2.0 * open);
    }

    /// lid height (0.001..1), as the page sets lid.scale.y
    pub fn lid(&self) -> f64 {
        self.eyes.open.max(0.001)
    }

    /// is anything moving by a visible amount (~1/1000 of the toy)? false = the app may stop drawing
    pub fn moving(&self) -> bool {
        let eps = 0.001 * self.size;
        if self.air || self.s.abs() > 2e-3 || self.vs.abs() > 2e-2 || self.y < self.bottom_y - 1e-4
        {
            return true;
        }
        if self.eyes.blink_t.is_some() || self.dragging {
            return true;
        }
        for e in &self.ears {
            if (e.th[0].abs() + e.th[1].abs()) * e.len > eps
                || (e.om[0].abs() + e.om[1].abs()) * e.len > 10.0 * eps
            {
                return true;
            }
        }
        for w in &self.whiskers {
            if w.d.len() > eps || w.v.len() > 10.0 * eps {
                return true;
            }
        }
        if let Some(t) = &self.tail {
            if t.wag || t.v.iter().any(|v| v.len() > 10.0 * eps) {
                return true;
            }
        }
        false
    }

    /// seconds until the next random blink or ear twitch (the app sleeps until then)
    pub fn next_event(&self) -> f64 {
        let mut due = self.eyes.next - self.t;
        for e in &self.ears {
            due = due.min(e.next - self.t);
        }
        due.clamp(0.05, 30.0)
    }

    /// the app slept `secs`: move the clock on, as the page does when it wakes
    pub fn slept(&mut self, secs: f64) {
        self.t += secs;
    }

    // ---- camera and taps

    /// camera: position, target, up, vertical field of view (degrees)
    pub fn camera(&self) -> (V3, V3, V3, f64) {
        let p = &self.pack;
        (
            p.v3("camera.pos").unwrap_or_default(),
            p.v3("camera.target").unwrap_or_default(),
            p.v3("camera.up").unwrap_or(V3::new(0.0, 1.0, 0.0)),
            p.f64("camera.fov").unwrap_or(30.0),
        )
    }

    /// the ray through a point of the view (x, y in -1..1, y up)
    pub fn ray(&self, nx: f64, ny: f64, aspect: f64) -> (V3, V3) {
        let (pos, tgt, up, fov) = self.camera();
        let f = (tgt - pos).normalize();
        let r = f.cross(up).normalize();
        let u = r.cross(f);
        let th = (fov.to_radians() / 2.0).tan();
        (
            pos,
            (f + r * (nx * th * aspect) + u * (ny * th)).normalize(),
        )
    }

    /// the nearest body point under a ray, in world space
    pub fn pick(&self, o: V3, d: V3) -> Option<V3> {
        let idx = self.pack.u32s("body.idx").ok()?;
        let pos = &self.body_pos;
        let m = &self.model;
        let mut best = f64::INFINITY;
        for t in idx.as_chunks::<3>().0 {
            let a = m.point(V3::at(pos, t[0] as usize * 3));
            let b = m.point(V3::at(pos, t[1] as usize * 3));
            let c = m.point(V3::at(pos, t[2] as usize * 3));
            let (e1, e2) = (b - a, c - a);
            let p = d.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-12 {
                continue;
            }
            let inv = 1.0 / det;
            let s = o - a;
            let u = s.dot(p) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = d.dot(q) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let dist = e2.dot(q) * inv;
            if dist > 0.0 && dist < best {
                best = dist;
            }
        }
        best.is_finite().then(|| o + d * best)
    }

    /// a tap: 0 missed, 1 an ear flicked, 2 whiskers boing, 3 tail flick, 4 squeezed
    pub fn tap(&mut self, nx: f64, ny: f64, aspect: f64) -> u32 {
        let (o, d) = self.ray(nx, ny, aspect);
        let Some(hit) = self.pick(o, d) else { return 0 };
        let local = self.model.invert().point(hit);
        for i in 0..self.ears.len() {
            if local.dist(self.ears[i].tip) < self.ears[i].len * 0.9 {
                self.flick(i, 9.0);
                self.blink(0.25);
                return 1;
            }
        }
        if self
            .whiskers
            .iter()
            .any(|w| local.dist(w.root) < w.len * 0.9)
        {
            self.boing(1.1);
            self.blink(0.15);
            return 2;
        }
        if let Some(t) = &self.tail {
            let tip = self.model.point(t.p0[t.p0.len() - 1]);
            if hit.dist(tip) < 0.35 * self.size {
                self.tail_flick(4.0);
                return 3;
            }
        }
        self.poke();
        4
    }
}
