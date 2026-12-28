//! 推定4: 拡張カルマンフィルター（EKF）。どれだけ直すかを、自信の度合いから決める。
//!
//! 考え方はオブザーバ（[`super::observer`]）と同じで、電圧の予想と実際の差を使って直す。
//! 違うのは、直す強さを毎回計算すること。自分の残量に自信がなければ電圧を強く信じ、
//! 自信があれば少ししか動かさない。
//!
//! ## 状態と、その「あやしさ」
//!
//! 当てたいのは2つ、残量 `soc` と遅い分極 `slow_v`。それぞれのあやしさ（分散。外れ幅の
//! 2乗の平均）と、2つの外れかたのつながり（共分散）を、2行2列の表 `P` で持つ。
//!
//! ```text
//!        soc    slow_v
//!   P = [ p00    p01 ]  soc
//!       [ p01    p11 ]  slow_v     左下は右上と同じなので、3つだけ覚える
//! ```
//!
//! ## 1刻みにすること
//!
//! 1. **予測**: 電流で残量と分極を進める。数えるだけ自信が減るので、`p00` を増やす。
//! 2. **差**: 予想の電圧と実際の差 `gap` を求める。
//! 3. **重み**: 差のうち、どれだけが残量のせいかを、あやしさの比で決める（`k0`、`k1`）。
//! 4. **更新**: 重みをつけて直す。電圧を見た分だけ自信が増えるので、`P` を減らす。
//!
//! 「拡張」は、曲がった式でも、いまの場所での傾きを使えば同じ計算ができる、という意味。
//! ここで曲がっているのは、残量で変わる内部抵抗の所。OCVは直線なので傾きは変わらない。
//!
//! ## Joseph形
//!
//! `P` の更新は、紙の上では `P ← (1 − K·H)·P` で済む。32ビットの小数でこれを続けると、
//! 引き算の丸めでPがわずかに負になり、自信の計算が壊れることがある。同じ値を
//! 「2乗の形の足し算」で求めるJoseph形なら、負になりにくい。GPUの小数は32ビットなので、
//! 少し長くてもこちらを使う。
//!
//! - **強い所**: 最初の思い込みを、最初に静かな電圧を見たときに一気に直す。
//! - **弱い所**: 「外れは毎回ばらばらで、平均すれば0」という前提で重みを決めている。
//!   電圧計のずれや表面電荷のように同じ向きに続く外れは、自信満々のまま信じてしまう。

use super::belief::{Belief, Seen};
use super::Tuning;

/// 覚えておくもの。`kalman.wgsl` の `Kalman` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Kalman {
    /// 残量（0〜1）。
    pub soc: f32,
    /// 遅い分極 (V)。
    pub slow_v: f32,
    /// 残量のあやしさ。
    pub p00: f32,
    /// 残量と分極の外れかたのつながり (V)。
    pub p01: f32,
    /// 分極のあやしさ (V²)。
    pub p11: f32,
}

impl Kalman {
    /// 残量 `soc` だと思い込んで始める。ただし、あまり自信はない。
    pub fn new(t: &Tuning, soc: f32) -> Self {
        Self {
            soc,
            slow_v: 0.0,
            p00: t.kalman_start * t.kalman_start,
            p01: 0.0,
            p11: t.kalman_slow_v * t.kalman_slow_v,
        }
    }
}

/// 1刻み進める。
pub fn step(b: &Belief, t: &Tuning, s: Kalman, seen: &Seen) -> Kalman {
    // 1. 予測。残量のあやしさは、時間に比例して増える
    let soc = b.count(s.soc, seen);
    let slow_v = b.next_slow(s.slow_v, seen);
    let keep = seen.keep_slow;
    let p00 = s.p00 + t.kalman_drift * t.kalman_drift * seen.dt_s;
    let p01 = s.p01 * keep;
    // 分極のあやしさは、放っておくと kalman_slow_v の2乗に落ち着く
    let p11 = s.p11 * keep * keep + (1.0 - keep * keep) * t.kalman_slow_v * t.kalman_slow_v;
    if !b.voltage_tells(seen) { return Kalman { soc, slow_v, p00, p01, p11 }; }

    // 2. 差。h0 と h1 は、残量と分極が1増えたときに、予想の電圧がいくつ増えるか。
    //    h0 の後ろの項は、残量が増えると内部抵抗が下がる分（ここが「拡張」の所）
    let gap_v = seen.voltage_v - b.expected_v(soc, slow_v, seen.current_a);
    let h0 = b.ocv_span_v + 2.0 * seen.current_a * b.ohm_low * (1.0 - soc);
    let h1 = -1.0;

    // 3. 重み。spread は、差がふつうどれくらいばらつくか（残量のせい＋分極のせい＋ノイズ）
    let noise = t.kalman_noise_v * t.kalman_noise_v;
    let c0 = p00 * h0 + p01 * h1;
    let c1 = p01 * h0 + p11 * h1;
    let spread = h0 * c0 + h1 * c1 + noise;
    let k0 = c0 / spread;
    let k1 = c1 / spread;

    // 4. 更新。Joseph形: P ← A·P·Aᵀ ＋ K·noise·Kᵀ、A = 1 − K·H
    let a00 = 1.0 - k0 * h0;
    let a01 = -k0 * h1;
    let a10 = -k1 * h0;
    let a11 = 1.0 - k1 * h1;
    // まず A·P を求め、それに Aᵀ を掛ける
    let b00 = a00 * p00 + a01 * p01;
    let b01 = a00 * p01 + a01 * p11;
    let b10 = a10 * p00 + a11 * p01;
    let b11 = a10 * p01 + a11 * p11;
    Kalman {
        soc: (soc + k0 * gap_v).clamp(0.0, 1.0),
        slow_v: slow_v + k1 * gap_v,
        p00: b00 * a00 + b01 * a01 + k0 * k0 * noise,
        p01: b00 * a10 + b01 * a11 + k0 * k1 * noise,
        p11: b10 * a10 + b11 * a11 + k1 * k1 * noise,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estimate::truth::Real;
    use crate::estimate::usage::Usage;

    #[test]
    fn corrects_a_wrong_start_at_once() {
        let (b, t) = (Belief::new(&Real::new()), Tuning::chosen());
        let voltage_v = b.expected_v(0.65, 0.0, 0.0);
        let seen = Seen { current_a: 0.0, voltage_v, dt_s: 60.0, keep_slow: 0.9355 };
        let s = step(&b, &t, Kalman::new(&t, 0.35), &seen);
        assert!((s.soc - 0.65).abs() < 0.05, "1回でほとんど直る: {}", s.soc);
        assert!(s.p00 < Kalman::new(&t, 0.35).p00, "見た分だけ自信が増える");
    }

    #[test]
    fn confidence_stays_valid_for_two_weeks() {
        // 分散は負にならず、2つのつながりは分散の範囲に収まる（行列が壊れていない印）
        let (b, t) = (Belief::new(&Real::new()), Tuning::chosen());
        let mut s = Kalman::new(&t, 0.7);
        for m in &Usage::Delivery.diary().moments {
            let current_a = if m.engine > 0.0 { -8.0 } else { m.load_a };
            let voltage_v = b.expected_v(0.7, 0.0, current_a) + m.noise_v;
            s = step(&b, &t, s, &Seen { current_a, voltage_v, dt_s: m.dt_s, keep_slow: m.keep_slow });
            assert!(s.p00 > 0.0 && s.p11 > 0.0 && s.p01 * s.p01 <= s.p00 * s.p11, "{s:?}");
        }
    }
}
