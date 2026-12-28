//! 推定1: 電流の積算（クーロンカウント）。
//!
//! 出た電流と入った電流を数え続ける。貯金の残高を、通帳を見ずに
//! 出し入れの記録だけで計算するのと同じ。
//!
//! ```text
//!   残量 ← 残量 − 電流 × 時間 / 容量
//! ```
//!
//! - **強い所**: 電圧を見ないので、電圧計のずれ、表面電荷、内部抵抗の変化に影響されない。
//!   短い時間なら、いちばん正確に動きを追える。
//! - **弱い所**: まちがいを直すきっかけがない。最初の思い込みは最後まで残り、電流計の
//!   わずかなずれも積もっていく。10mAのずれは、2週間（336時間）で3.4Ah、
//!   45Ahの電池なら約7ポイントになる。
//!
//! 残量が0と1で止まる所だけは、まちがいが打ち切られる。

use super::belief::{Belief, Seen};

/// 1刻み進める。覚えておくのは残量だけ。
pub fn step(b: &Belief, soc: f32, seen: &Seen) -> f32 { b.count(soc, seen) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estimate::truth::Real;

    #[test]
    fn small_current_error_piles_up() {
        let b = Belief::new(&Real::new());
        // ほんとうは何も流れていないのに、電流計が10mAと言い続ける
        let seen = Seen { current_a: 0.01, voltage_v: 12.5, dt_s: 600.0, keep_slow: 0.5 };
        let soc = (0..14 * 144).fold(0.7, |soc, _| step(&b, soc, &seen));
        assert!((0.7 - soc - 0.0747).abs() < 1e-3, "2週間で約7.5ポイント: {soc}");
    }
}
