//! mascot-core: the 3D cat on the Claude Usage card. Rust runs the motion (springs, hops, blinks, taps); the Swift
//! app draws the meshes with Metal. Standard library only. The C functions below are what the app calls
//! (through dlopen); `Mascot` is the same thing for Rust tests.

pub mod math;
pub mod pack;
pub mod sim;

pub use sim::Mascot;
use std::ffi::{c_char, CStr};

/// Load mascot.bin. Null when the file is missing or broken.
///
/// # Safety
/// `path` is a NUL-terminated path.
#[no_mangle]
pub unsafe extern "C" fn mascot_new(path: *const c_char, seed: u64) -> *mut Mascot {
    if path.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(path) = CStr::from_ptr(path).to_str() else {
        return std::ptr::null_mut();
    };
    match std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|b| Mascot::load(&b, seed))
    {
        Ok(m) => Box::into_raw(Box::new(m)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `m` came from `mascot_new` and is not used again.
#[no_mangle]
pub unsafe extern "C" fn mascot_free(m: *mut Mascot) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// A static array of the rig by name (body.idx, body.col, eyes.0.eye.pos, ...): its address and length. kind: 0 f32,
/// 1 u32, 2 f64. Null when there is no such array of that kind.
///
/// # Safety
/// `m` is live, `name` is NUL-terminated, `len` is writable. The array lives as long as `m`.
#[no_mangle]
pub unsafe extern "C" fn mascot_array(
    m: *const Mascot,
    name: *const c_char,
    kind: u32,
    len: *mut usize,
) -> *const u8 {
    let (m, Ok(name)) = (&*m, CStr::from_ptr(name).to_str()) else {
        return std::ptr::null();
    };
    use pack::Data;
    let (p, n) = match (m.pack.get(name), kind) {
        (Some(Data::F32(v)), 0) => (v.as_ptr() as *const u8, v.len()),
        (Some(Data::U32(v)), 1) => (v.as_ptr() as *const u8, v.len()),
        (Some(Data::F64(v)), 2) => (v.as_ptr() as *const u8, v.len()),
        _ => return std::ptr::null(),
    };
    *len = n;
    p
}

/// One frame of `dt` seconds. Returns bit 0: still moving, bit 1: body vertices changed, bit 2: whiskers changed.
///
/// # Safety
/// `m` is live.
#[no_mangle]
pub unsafe extern "C" fn mascot_step(m: *mut Mascot, dt: f64) -> u32 {
    let m = &mut *m;
    m.body_dirty = false;
    m.whisker_dirty = false;
    m.step(dt);
    (m.moving() as u32) | (m.body_dirty as u32) << 1 | (m.whisker_dirty as u32) << 2
}

/// Current vertex arrays (3 floats a vertex): 0 body positions, 1 body normals, 2 whisker positions.
///
/// # Safety
/// `m` is live, `len` is writable.
#[no_mangle]
pub unsafe extern "C" fn mascot_vertices(
    m: *const Mascot,
    which: u32,
    len: *mut usize,
) -> *const f32 {
    let m = &*m;
    let v = match which {
        0 => &m.body_pos,
        1 => &m.body_nor,
        _ => &m.wh_pos,
    };
    *len = v.len();
    v.as_ptr()
}

/// The pose to draw: out[0..16] the model matrix (column-major), out[16] lid height (0.001..1),
/// out[17] 1 when the closed-eye line shows, out[18..20] the drag turn (yaw, pitch) to save.
///
/// # Safety
/// `m` is live, `out` has room for 20 floats.
#[no_mangle]
pub unsafe extern "C" fn mascot_pose(m: *const Mascot, out: *mut f32) {
    let m = &*m;
    let o = std::slice::from_raw_parts_mut(out, 20);
    for (k, v) in m.model.0.iter().enumerate() {
        o[k] = *v as f32;
    }
    o[16] = m.lid() as f32;
    o[17] = (m.eyes.open < 0.3) as u32 as f32;
    o[18] = m.yaw as f32;
    o[19] = m.pitch as f32;
}

/// Camera for a view of this aspect (width / height): out[0..16] view, out[16..32] projection (Metal clip space,
/// depth 0..1), out[32..35] camera position, all column-major floats.
///
/// # Safety
/// `m` is live, `out` has room for 35 floats.
#[no_mangle]
pub unsafe extern "C" fn mascot_camera(m: *const Mascot, aspect: f64, out: *mut f32) {
    let m = &*m;
    let (pos, tgt, up, fov) = m.camera();
    let (near, far) = (
        m.pack.f64("camera.near").unwrap_or(0.05),
        m.pack.f64("camera.far").unwrap_or(100.0),
    );
    let f = (tgt - pos).normalize();
    let r = f.cross(up).normalize();
    let u = r.cross(f);
    let view = [
        r.x,
        u.x,
        -f.x,
        0.0,
        r.y,
        u.y,
        -f.y,
        0.0,
        r.z,
        u.z,
        -f.z,
        0.0,
        -r.dot(pos),
        -u.dot(pos),
        f.dot(pos),
        1.0,
    ];
    let ys = 1.0 / (fov.to_radians() / 2.0).tan();
    let xs = ys / aspect;
    let zr = far / (near - far);
    let proj = [
        xs,
        0.0,
        0.0,
        0.0,
        0.0,
        ys,
        0.0,
        0.0,
        0.0,
        0.0,
        zr,
        -1.0,
        0.0,
        0.0,
        zr * near,
        0.0,
    ];
    let o = std::slice::from_raw_parts_mut(out, 35);
    for k in 0..16 {
        o[k] = view[k] as f32;
        o[16 + k] = proj[k] as f32;
    }
    o[32] = pos.x as f32;
    o[33] = pos.y as f32;
    o[34] = pos.z as f32;
}

/// A tap at (x, y) in -1..1 (y up) of a view of this aspect. 0 missed, 1 ear, 2 whiskers, 3 tail, 4 squeeze.
///
/// # Safety
/// `m` is live.
#[no_mangle]
pub unsafe extern "C" fn mascot_tap(m: *mut Mascot, x: f64, y: f64, aspect: f64) -> u32 {
    (*m).tap(x, y, aspect)
}

/// Is the toy under (x, y)? For routing clicks: 1 yes.
///
/// # Safety
/// `m` is live.
#[no_mangle]
pub unsafe extern "C" fn mascot_hit(m: *const Mascot, x: f64, y: f64, aspect: f64) -> u32 {
    let m = &*m;
    let (o, d) = m.ray(x, y, aspect);
    m.pick(o, d).is_some() as u32
}

/// Seconds until the next random blink or ear twitch: sleep that long when `mascot_step` says nothing moves.
///
/// # Safety
/// `m` is live.
#[no_mangle]
pub unsafe extern "C" fn mascot_next_event(m: *const Mascot) -> f64 {
    (*m).next_event()
}

/// The app slept this many seconds: move the clock on.
///
/// # Safety
/// `m` is live.
#[no_mangle]
pub unsafe extern "C" fn mascot_slept(m: *mut Mascot, secs: f64) {
    (*m).slept(secs)
}

/// Dragging turns the toy. phase 0: start; 1: turned by (a, b) radians (yaw, pitch); 2: let go (it stays
/// turned); 3: set the turn to (a, b) (restoring a saved angle).
///
/// # Safety
/// `m` is live.
#[no_mangle]
pub unsafe extern "C" fn mascot_drag(m: *mut Mascot, phase: u32, a: f64, b: f64) {
    let m = &mut *m;
    match phase {
        0 => m.drag_start(),
        1 => m.drag_by(a, b),
        2 => m.drag_end(),
        _ => m.set_turn(a, b),
    }
}
