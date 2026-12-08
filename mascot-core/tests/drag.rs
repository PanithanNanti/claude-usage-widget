//! Dragging turns the toy, the ears swing from the turn, and after letting go it stays turned (locked) and comes
//! to rest.

use mascot_core::Mascot;

#[test]
fn drag_turns_and_stays() {
    let bin = std::fs::read("../mascot/mascot.bin")
        .expect("../mascot/mascot.bin (the cat the app ships)");
    let mut m = Mascot::load(&bin, 7).unwrap();
    m.scripted = true;
    let rest = m.model;
    m.drag_start();
    for _ in 0..10 {
        m.drag_by(0.12, 0.03);
        m.step(0.033);
    }
    assert!(
        (m.yaw - 1.2).abs() < 1e-9 && (m.pitch - 0.3).abs() < 1e-9,
        "yaw {} pitch {}",
        m.yaw,
        m.pitch
    );
    assert!(m.model != rest, "the model did not turn");
    m.drag_end();
    let turned = m.model;
    let mut ear_peak: f64 = 0.0;
    let mut frames = 0;
    while m.moving() && frames < 30 * 20 {
        m.step(0.033);
        ear_peak = ear_peak.max(
            m.ears
                .iter()
                .map(|e| e.th[0].abs() + e.th[1].abs())
                .fold(0.0, f64::max),
        );
        frames += 1;
    }
    println!(
        "came to rest after {:.1} s, ear swing peak after letting go {:.1} deg",
        frames as f64 * 0.033,
        ear_peak.to_degrees()
    );
    assert!(!m.moving(), "still moving after 20 s");
    assert!(
        (m.yaw - 1.2).abs() < 1e-9 && (m.pitch - 0.3).abs() < 1e-9,
        "the turn did not stay: yaw {} pitch {}",
        m.yaw,
        m.pitch
    );
    for (a, b) in m.model.0.iter().zip(turned.0.iter()) {
        assert!((a - b).abs() < 1e-3, "the toy moved after letting go");
    }
    m.set_turn(7.0, 2.0);
    assert!(
        m.yaw.abs() <= std::f64::consts::PI && m.pitch == 0.52,
        "set_turn keeps the angle in range"
    );
}
