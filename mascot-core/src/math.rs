//! The few pieces of three.js maths the mascot uses, written the same way (same order of operations), so the Rust
//! core gives the page's numbers.

use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl V3 {
    pub const ZERO: V3 = V3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub fn new(x: f64, y: f64, z: f64) -> V3 {
        V3 { x, y, z }
    }
    pub fn at(a: &[f32], i: usize) -> V3 {
        V3::new(a[i] as f64, a[i + 1] as f64, a[i + 2] as f64)
    }
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        V3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn len_sq(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    pub fn len(self) -> f64 {
        self.len_sq().sqrt()
    }
    /// three: divideScalar(length() || 1)
    pub fn normalize(self) -> V3 {
        let l = self.len();
        self.over(if l == 0.0 { 1.0 } else { l })
    }
    pub fn over(self, s: f64) -> V3 {
        self * (1.0 / s)
    }
    pub fn set_len(self, l: f64) -> V3 {
        self.normalize() * l
    }
    /// three: addScaledVector
    pub fn add_scaled(self, v: V3, s: f64) -> V3 {
        V3::new(self.x + v.x * s, self.y + v.y * s, self.z + v.z * s)
    }
    /// three: projectOnPlane(n) = this - n * (n·this / |n|²)
    pub fn project_on_plane(self, n: V3) -> V3 {
        let d = n.len_sq();
        let p = if d == 0.0 {
            V3::ZERO
        } else {
            n * (n.dot(self) / d)
        };
        self - p
    }
    pub fn dist(self, o: V3) -> f64 {
        (self - o).len()
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, s: f64) -> V3 {
        V3::new(self.x * s, self.y * s, self.z * s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Q {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Q {
    pub const ID: Q = Q {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub fn axis_angle(axis: V3, angle: f64) -> Q {
        let h = angle / 2.0;
        let s = h.sin();
        Q {
            x: axis.x * s,
            y: axis.y * s,
            z: axis.z * s,
            w: h.cos(),
        }
    }

    pub fn normalize(self) -> Q {
        let l = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if l == 0.0 {
            return Q::ID;
        }
        let l = 1.0 / l;
        Q {
            x: self.x * l,
            y: self.y * l,
            z: self.z * l,
            w: self.w * l,
        }
    }

    /// three: setFromUnitVectors
    pub fn from_unit_vectors(f: V3, t: V3) -> Q {
        let r = f.dot(t) + 1.0;
        let q = if r < f64::EPSILON {
            if f.x.abs() > f.z.abs() {
                Q {
                    x: -f.y,
                    y: f.x,
                    z: 0.0,
                    w: 0.0,
                }
            } else {
                Q {
                    x: 0.0,
                    y: -f.z,
                    z: f.y,
                    w: 0.0,
                }
            }
        } else {
            Q {
                x: f.y * t.z - f.z * t.y,
                y: f.z * t.x - f.x * t.z,
                z: f.x * t.y - f.y * t.x,
                w: r,
            }
        };
        q.normalize()
    }

    /// three: Vector3.applyQuaternion
    pub fn rotate(self, v: V3) -> V3 {
        let (qx, qy, qz, qw) = (self.x, self.y, self.z, self.w);
        let tx = 2.0 * (qy * v.z - qz * v.y);
        let ty = 2.0 * (qz * v.x - qx * v.z);
        let tz = 2.0 * (qx * v.y - qy * v.x);
        V3::new(
            v.x + qw * tx + qy * tz - qz * ty,
            v.y + qw * ty + qz * tx - qx * tz,
            v.z + qw * tz + qx * ty - qy * tx,
        )
    }

    /// three: Quaternion.slerpQuaternions(a, b, t) = copy(a).slerp(b, t)
    pub fn slerp(a: Q, b: Q, t: f64) -> Q {
        if t == 0.0 {
            return a;
        }
        if t == 1.0 {
            return b;
        }
        let (x, y, z, w) = (a.x, a.y, a.z, a.w);
        let mut cos = w * b.w + x * b.x + y * b.y + z * b.z;
        let mut o = if cos < 0.0 {
            cos = -cos;
            Q {
                x: -b.x,
                y: -b.y,
                z: -b.z,
                w: -b.w,
            }
        } else {
            b
        };
        if cos >= 1.0 {
            return a;
        }
        let sq = 1.0 - cos * cos;
        if sq <= f64::EPSILON {
            let s = 1.0 - t;
            o = Q {
                x: s * x + t * o.x,
                y: s * y + t * o.y,
                z: s * z + t * o.z,
                w: s * w + t * o.w,
            };
            return o.normalize();
        }
        let sin = sq.sqrt();
        let half = sin.atan2(cos);
        let ra = ((1.0 - t) * half).sin() / sin;
        let rb = (t * half).sin() / sin;
        Q {
            x: x * ra + o.x * rb,
            y: y * ra + o.y * rb,
            z: z * ra + o.z * rb,
            w: w * ra + o.w * rb,
        }
    }
}

/// A column-major 4x4 matrix, as three stores it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [f64; 16]);

impl M4 {
    pub fn from(a: &[f64]) -> M4 {
        let mut m = [0.0; 16];
        m.copy_from_slice(&a[..16]);
        M4(m)
    }
    pub fn identity() -> M4 {
        let mut m = [0.0; 16];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[15] = 1.0;
        M4(m)
    }
    pub fn mul(&self, b: &M4) -> M4 {
        let (a, b) = (&self.0, &b.0);
        let mut o = [0.0; 16];
        for c in 0..4 {
            for r in 0..4 {
                o[c * 4 + r] = a[r] * b[c * 4]
                    + a[4 + r] * b[c * 4 + 1]
                    + a[8 + r] * b[c * 4 + 2]
                    + a[12 + r] * b[c * 4 + 3];
            }
        }
        M4(o)
    }
    /// three: Vector3.applyMatrix4 (with the perspective divide)
    pub fn point(&self, v: V3) -> V3 {
        let e = &self.0;
        let w = 1.0 / (e[3] * v.x + e[7] * v.y + e[11] * v.z + e[15]);
        V3::new(
            (e[0] * v.x + e[4] * v.y + e[8] * v.z + e[12]) * w,
            (e[1] * v.x + e[5] * v.y + e[9] * v.z + e[13]) * w,
            (e[2] * v.x + e[6] * v.y + e[10] * v.z + e[14]) * w,
        )
    }
    /// the 3x3 part times v, no normalising
    pub fn dir(&self, v: V3) -> V3 {
        let e = &self.0;
        V3::new(
            e[0] * v.x + e[4] * v.y + e[8] * v.z,
            e[1] * v.x + e[5] * v.y + e[9] * v.z,
            e[2] * v.x + e[6] * v.y + e[10] * v.z,
        )
    }
    /// three: Matrix4.invert (general 4x4)
    pub fn invert(&self) -> M4 {
        let te = &self.0;
        let (n11, n21, n31, n41) = (te[0], te[1], te[2], te[3]);
        let (n12, n22, n32, n42) = (te[4], te[5], te[6], te[7]);
        let (n13, n23, n33, n43) = (te[8], te[9], te[10], te[11]);
        let (n14, n24, n34, n44) = (te[12], te[13], te[14], te[15]);
        let t11 =
            n23 * n34 * n42 - n24 * n33 * n42 + n24 * n32 * n43 - n22 * n34 * n43 - n23 * n32 * n44
                + n22 * n33 * n44;
        let t12 =
            n14 * n33 * n42 - n13 * n34 * n42 - n14 * n32 * n43 + n12 * n34 * n43 + n13 * n32 * n44
                - n12 * n33 * n44;
        let t13 =
            n13 * n24 * n42 - n14 * n23 * n42 + n14 * n22 * n43 - n12 * n24 * n43 - n13 * n22 * n44
                + n12 * n23 * n44;
        let t14 =
            n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34
                - n12 * n23 * n34;
        let det = n11 * t11 + n21 * t12 + n31 * t13 + n41 * t14;
        if det == 0.0 {
            return M4([0.0; 16]);
        }
        let d = 1.0 / det;
        let mut o = [0.0; 16];
        o[0] = t11 * d;
        o[1] = (n24 * n33 * n41 - n23 * n34 * n41 - n24 * n31 * n43
            + n21 * n34 * n43
            + n23 * n31 * n44
            - n21 * n33 * n44)
            * d;
        o[2] = (n22 * n34 * n41 - n24 * n32 * n41 + n24 * n31 * n42
            - n21 * n34 * n42
            - n22 * n31 * n44
            + n21 * n32 * n44)
            * d;
        o[3] = (n23 * n32 * n41 - n22 * n33 * n41 - n23 * n31 * n42
            + n21 * n33 * n42
            + n22 * n31 * n43
            - n21 * n32 * n43)
            * d;
        o[4] = t12 * d;
        o[5] = (n13 * n34 * n41 - n14 * n33 * n41 + n14 * n31 * n43
            - n11 * n34 * n43
            - n13 * n31 * n44
            + n11 * n33 * n44)
            * d;
        o[6] = (n14 * n32 * n41 - n12 * n34 * n41 - n14 * n31 * n42
            + n11 * n34 * n42
            + n12 * n31 * n44
            - n11 * n32 * n44)
            * d;
        o[7] = (n12 * n33 * n41 - n13 * n32 * n41 + n13 * n31 * n42
            - n11 * n33 * n42
            - n12 * n31 * n43
            + n11 * n32 * n43)
            * d;
        o[8] = t13 * d;
        o[9] = (n14 * n23 * n41 - n13 * n24 * n41 - n14 * n21 * n43
            + n11 * n24 * n43
            + n13 * n21 * n44
            - n11 * n23 * n44)
            * d;
        o[10] = (n12 * n24 * n41 - n14 * n22 * n41 + n14 * n21 * n42
            - n11 * n24 * n42
            - n12 * n21 * n44
            + n11 * n22 * n44)
            * d;
        o[11] = (n13 * n22 * n41 - n12 * n23 * n41 - n13 * n21 * n42
            + n11 * n23 * n42
            + n12 * n21 * n43
            - n11 * n22 * n43)
            * d;
        o[12] = t14 * d;
        o[13] = (n13 * n24 * n31 - n14 * n23 * n31 + n14 * n21 * n33
            - n11 * n24 * n33
            - n13 * n21 * n34
            + n11 * n23 * n34)
            * d;
        o[14] = (n14 * n22 * n31 - n12 * n24 * n31 - n14 * n21 * n32
            + n11 * n24 * n32
            + n12 * n21 * n34
            - n11 * n22 * n34)
            * d;
        o[15] = (n12 * n23 * n31 - n13 * n22 * n31 + n13 * n21 * n32
            - n11 * n23 * n32
            - n12 * n21 * n33
            + n11 * n22 * n33)
            * d;
        M4(o)
    }
    pub fn translate(x: f64, y: f64, z: f64) -> M4 {
        let mut m = M4::identity();
        m.0[12] = x;
        m.0[13] = y;
        m.0[14] = z;
        m
    }
    pub fn scale(x: f64, y: f64, z: f64) -> M4 {
        let mut m = M4::identity();
        m.0[0] = x;
        m.0[5] = y;
        m.0[10] = z;
        m
    }
}
