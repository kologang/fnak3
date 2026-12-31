//! The PS1's fixed point trigonometry: 4096 is a full turn, and also "1.0".

use std::f64::consts::TAU;

pub fn isin(a: i32) -> i32 {
    ((a as f64 * TAU / 4096.0).sin() * 4096.0).round() as i32
}

pub fn icos(a: i32) -> i32 {
    ((a as f64 * TAU / 4096.0).cos() * 4096.0).round() as i32
}

pub fn isqrt(v: i32) -> i32 {
    (v as f64).sqrt() as i32
}

/// How far "t" is through the stretch from "start" to "end", eased, 0-256
pub fn ramp(t: i32, start: i32, end: i32) -> i32 {
    if t <= start {
        return 0;
    }
    if t >= end {
        return 256;
    }
    let a = (t - start) * 256 / (end - start);
    (a * a * (768 - 2 * a)) >> 16
}
