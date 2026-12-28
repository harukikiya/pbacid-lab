//! 推定3: オブザーバ。電圧の予想と実際の差を、いつも少しずつ残量に戻す。
//!
//! 電流を数えながら、信じている電池で電圧も予想する。予想より実際の電圧が高ければ、
//! 残量を少なく見すぎているはずなので、少し増やす。サーモスタットが温度の差を見て
//! 暖房を強めるのと同じ、比例制御の考え方。
//!
//! ```text
//!   差   = 電圧計の値 − 予想の電圧
//!   残量 ← 数えた残量 ＋ P × 差 × 時間 ＋ I × (差の合計) × 時間
//! ```
//!
//! ## I項は0にしてある
//!
//! 前に作った `pbacid_lab.html` はPIオブザーバだった。I項は差を足し続け、いつも同じ向きに
//! かかるずれを打ち消す役目で、ここなら電流計のずれが相手になる。ところが試すと、
//! I項は強くするほど外れが大きくなった（`examples/tune_estimators.rs`）。
//!
//! - 電流計のずれは、P項だけでも小さく抑えられる。押し戻す力が、差に比例して働くため。
//! - 走ったあとは表面電荷で電圧が何時間も高く、そのあいだI項に「残量が足りない」という
//!   まちがった合計がたまる。表面電荷が消えても、たまった分だけ残量を上げ続けてしまう。
//!
//! 式には残してあるので、画面のつまみで足して、何が起きるかを見られる。
//!
//! 電圧計のずれは、I項でも消せない。どちらの項も「電圧計の値に予想を合わせる」働きなので、
//! 電圧計がずれていれば、残量のほうをずらして合わせてしまう。
//!
//! - **強い所**: 計算がとても軽い。休みが短くても、少しずつ直っていく。
//! - **弱い所**: 最初の思い込みを直すのに1日ほどかかる。速く直す設定にすると、
//!   表面電荷や内部抵抗の違いも速く信じてしまう。

use super::belief::{Belief, Seen};
use super::Tuning;

/// 覚えておくもの。`observer.wgsl` の `Observer` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Observer {
    /// 残量（0〜1）。
    pub soc: f32,
    /// 遅い分極の予想 (V)。
    pub slow_v: f32,
    /// 差の合計 (V·秒)。I項で使う。
    pub sum_vs: f32,
}

impl Observer {
    /// 残量 `soc` だと思い込んで始める。
    pub fn new(soc: f32) -> Self { Self { soc, slow_v: 0.0, sum_vs: 0.0 } }
}

/// 1刻み進める。
pub fn step(b: &Belief, t: &Tuning, s: Observer, seen: &Seen) -> Observer {
    let counted = b.count(s.soc, seen);
    let slow_v = b.next_slow(s.slow_v, seen);
    // 電圧が手がかりにならないあいだは差を0とみなし、数えるだけにする
    let gap_v = if b.voltage_tells(seen) {
        seen.voltage_v - b.expected_v(counted, slow_v, seen.current_a)
    } else {
        0.0
    };
    let sum_vs = s.sum_vs + gap_v * seen.dt_s;
    // 1回で戻す量に上限を付ける。刻みが長いときに戻しすぎると、行ったり来たりして
    // 止まらなくなる。差1Vは残量の約1（100ポイント）にあたるので、0.5で「差の半分」になる
    let p = (t.observer_p * seen.dt_s).min(0.5);
    let soc = (counted + p * gap_v + t.observer_i * sum_vs * seen.dt_s).clamp(0.0, 1.0);
    Observer { soc, slow_v, sum_vs }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estimate::truth::Real;

    /// 残量65%で静かに休んでいる電池を `hours` 時間見続ける。
    fn watch(hours: u32, voltage_offset_v: f32) -> f32 {
        let (b, t) = (Belief::new(&Real::new()), Tuning::chosen());
        let voltage_v = b.expected_v(0.65, 0.0, 0.0) + voltage_offset_v;
        let seen = Seen { current_a: 0.0, voltage_v, dt_s: 600.0, keep_slow: 0.5 };
        (0..hours * 6).fold(Observer::new(0.35), |s, _| step(&b, &t, s, &seen)).soc
    }

    #[test]
    fn pulls_the_estimate_in_slowly() {
        let (six, day, week) = (watch(6, 0.0), watch(24, 0.0), watch(168, 0.0));
        assert!((0.35..0.60).contains(&six) && six < day && day < week);
        assert!((week - 0.65).abs() < 1e-3);
    }

    #[test]
    fn voltage_offset_stays_as_an_error() {
        // 20mV高い電圧計は、約2ポイント多い残量に見える
        assert!((watch(168, 0.02) - 0.65 - 0.02).abs() < 2e-3);
    }
}
