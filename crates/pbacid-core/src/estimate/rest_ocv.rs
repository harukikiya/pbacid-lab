//! 推定2: ふだんは電流を数え、休んだときの電圧で直す（OCV法 ＋ Aitkenの外挿）。
//!
//! 長く休んだ電池の電圧はOCVに近づき、OCVからは残量が分かる（`docs/principles.md` の2と3）。
//! ただし、落ち着くまで待つと何時間もかかる。そこで、途中の3点から行き先を先読みする。
//!
//! ## 行き先の先読み（AitkenのΔ²法）
//!
//! 1次遅れの電圧は、同じ間隔で測ると、差が毎回同じ割合で縮む。
//!
//! ```text
//!   電圧  v1 ──d1──> v2 ──d2──> v3 ──d2·q──> … ──> 行き先
//!              q = d2 / d1（縮む割合）
//! ```
//!
//! 残りの差を全部足すと `d2·q/(1−q)` なので、行き先は次の式で求まる。
//!
//! ```text
//!   行き先 = v3 + d2² / (d1 − d2)
//! ```
//!
//! 時定数を知らなくても使えるのがよい所。表面電荷のように、推定器が知らない
//! ゆっくりした戻りも、そのまま先読みできる。
//!
//! ## 使ってよいかの確かめ
//!
//! `d1 − d2` が0に近いと、わずかなノイズが何十倍にもなる。そこで次の順に調べる。
//!
//! 1. 3点がほぼ同じなら、もう落ち着いている。平均をそのまま使う。
//! 2. 同じ向きに、しっかり縮んでいれば、先読みする。
//! 3. どちらでもない、または先読みが遠すぎるときは、直さずに次を待つ。
//!
//! - **強い所**: ゆっくり休める車なら、最初の思い込みも、積もったずれも消せる。
//! - **弱い所**: 4時間半続けて休まないと一度も直せず、ただの積算と同じになる。
//!   電圧計のずれは、そのまま残量のずれになる（10mVで約1ポイント）。

use super::belief::{Belief, Seen};
use super::Tuning;

/// 覚えておくもの。`rest_ocv.wgsl` の `RestOcv` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct RestOcv {
    /// 残量（0〜1）。
    pub soc: f32,
    /// いまの区間の、電圧 × 時間の合計 (V·秒)。平均を出すために足していく。
    pub sum_vs: f32,
    /// いまの区間の長さ (秒)。
    pub span_s: f32,
    /// 終わった区間の数。3で止める。
    pub spans: f32,
    /// 2つ前の区間の平均電圧 (V)。
    pub v1: f32,
    /// 1つ前の区間の平均電圧 (V)。
    pub v2: f32,
}

impl RestOcv {
    /// 残量 `soc` だと思い込んで始める。
    pub fn new(soc: f32) -> Self {
        Self { soc, sum_vs: 0.0, span_s: 0.0, spans: 0.0, v1: 0.0, v2: 0.0 }
    }
}

/// 1刻み進める。
pub fn step(b: &Belief, t: &Tuning, s: RestOcv, seen: &Seen) -> RestOcv {
    let soc = b.count(s.soc, seen);
    // 車が動いたら、測りかけの電圧は捨てて最初からやり直す
    if seen.current_a.abs() > t.rest_a { return RestOcv::new(soc); }

    // 区間の中の電圧は平均する。1回の値を使うと、ノイズが先読みで大きくなってしまう
    let sum_vs = s.sum_vs + seen.voltage_v * seen.dt_s;
    let span_s = s.span_s + seen.dt_s;
    if span_s < t.rest_span_s { return RestOcv { soc, sum_vs, span_s, ..s }; }

    // 区間が1つ終わった。前の2つと合わせて3つそろっていれば、直せるか調べる
    let v3 = sum_vs / span_s;
    let spans = (s.spans + 1.0).min(3.0);
    let next = RestOcv { soc, sum_vs: 0.0, span_s: 0.0, spans, v1: s.v2, v2: v3 };
    if spans < 3.0 { return next; }
    let (d1, d2) = (s.v2 - s.v1, v3 - s.v2);
    if (v3 - s.v1).abs() < t.settled_v {
        return RestOcv { soc: b.soc_at((s.v1 + s.v2 + v3) / 3.0), ..next };
    }
    // d1·d2 > 0 は同じ向き、|d2| < 0.8·|d1| はしっかり縮んでいること
    if d1 * d2 > 0.0 && d2.abs() < t.shrink_max * d1.abs() {
        let ahead_v = d2 * d2 / (d1 - d2);
        if ahead_v.abs() < t.ahead_max_v {
            return RestOcv { soc: b.soc_at(v3 + ahead_v), ..next };
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estimate::truth::Real;

    /// `volt(秒)` の電圧で `hours` 時間休ませる。
    fn rest(hours: u32, volt: impl Fn(f32) -> f32) -> f32 {
        let (b, t) = (Belief::new(&Real::new()), Tuning::chosen());
        let mut s = RestOcv::new(0.2); // でたらめな思い込みから始める
        for i in 0..hours * 6 {
            let seen = Seen { current_a: 0.03, voltage_v: volt(i as f32 * 600.0), dt_s: 600.0, keep_slow: 0.5 };
            s = step(&b, &t, s, &seen);
        }
        s.soc
    }

    #[test]
    fn settled_voltage_gives_the_charge() {
        let b = Belief::new(&Real::new());
        let ocv = b.ocv_empty_v + b.ocv_span_v * 0.65;
        assert!((rest(5, |_| ocv) - 0.65).abs() < 1e-3);
        assert!(rest(4, |_| ocv) < 0.21, "3区間そろうまでは直さない");
    }

    #[test]
    fn looks_ahead_without_knowing_the_time_constant() {
        let b = Belief::new(&Real::new());
        let ocv = b.ocv_empty_v + b.ocv_span_v * 0.65;
        for hours in [1.0, 2.0, 4.0] {
            // 60mV高い所から、時定数 hours 時間で下りてくる。4時間半後にもまだ高い
            let soc = rest(5, |s| ocv + 0.06 * (-s / (hours * 3600.0)).exp());
            assert!((soc - 0.65).abs() < 0.01, "時定数{hours}時間: {soc}");
        }
    }

    #[test]
    fn noise_alone_is_not_extrapolated() {
        let b = Belief::new(&Real::new());
        let ocv = b.ocv_empty_v + b.ocv_span_v * 0.65;
        let soc = rest(24, |s| ocv + if (s / 600.0) as i32 % 2 == 0 { 0.003 } else { -0.003 });
        assert!((soc - 0.65).abs() < 0.005, "{soc}");
    }
}
