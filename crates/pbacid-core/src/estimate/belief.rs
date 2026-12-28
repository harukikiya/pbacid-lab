//! 推定器が信じている電池と、推定器に見えるもの。
//!
//! 推定器は、設計値のとおりの新品の電池を思い浮かべて計算する。目の前の電池が
//! 古くなっていても、それは知らない。これは実際の車でも同じ。
//!
//! | 事情 | 正解役 | 推定器が信じていること |
//! |---|---|---|
//! | OCVと残量の関係 | 直線 | 同じ直線 |
//! | 容量、内部抵抗、充電で入る割合 | 電池ごとに違う | 設計値のまま |
//! | 速い分極（秒で戻る） | 育つ途中も計算する | すぐ落ち着くとみなす |
//! | 遅い分極（15分で戻る） | 計算する | 同じ式で計算する |
//! | 表面電荷、自己放電 | ある | ないと思っている |
//! | 発電機の電圧 | 14.4V | 充電中の電圧は使わない |
//!
//! ## それでも甘い所
//!
//! OCVの直線と遅い分極は、正解役と同じものを渡している。実際の電池では、OCVの表も
//! 分極の戻りかたも、測って決めた近似になる。だから、ここでの外れは実物より小さめに出る。
//! OCVの表のずれは、電圧計のずれ（[`Case::voltage_offset_v`](super::Case)）に
//! まとめて考える。推定器から見ると、どちらも「電圧が何mVか違う」ことに変わりはない。

use super::truth::{bent_a, Real};
use crate::cell::BatteryParams;

/// 推定器が信じている電池。`belief.wgsl` の `Belief` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Belief {
    /// 容量 (Ah)。
    pub capacity_ah: f32,
    /// 充電で入る割合（0〜1）。
    pub charge_in: f32,
    /// 残量0のOCV (V)。
    pub ocv_empty_v: f32,
    /// 残量0から満充電までのOCVの差 (V)。
    pub ocv_span_v: f32,
    /// 満充電の内部抵抗 (Ω)。
    pub ohm_full: f32,
    /// 残量が減ると足される内部抵抗 (Ω)。`(1 − 残量)²` を掛けて使う。
    pub ohm_low: f32,
    /// 速い分極の抵抗 (Ω)。小さい電流での値。
    pub fast_ohm: f32,
    /// 遅い分極の抵抗 (Ω)。小さい電流での値。
    pub slow_ohm: f32,
    /// 分極の伸びが鈍り始める電流 (A)。
    pub knee_a: f32,
    /// これより大きな電流が電池へ入っていれば充電中とみなす (A)。
    pub charging_a: f32,
    /// これより大きな電流が電池から出ていれば始動中とみなす (A)。
    pub cranking_a: f32,
}

/// 推定器に見えるもの。センサーのずれとノイズが、もう乗っている。
///
/// ほんとうの残量はここに入っていないので、推定器がうっかり使うことはできない。
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    /// 電流計の値 (A)。放電が正。
    pub current_a: f32,
    /// 電圧計の値 (V)。
    pub voltage_v: f32,
    /// 前に測ってからの時間 (秒)。
    pub dt_s: f32,
    /// 遅い分極が、そのあいだに何割残るか（設計値の時定数で計算したもの）。
    pub keep_slow: f32,
}

impl Belief {
    /// 設計値。
    pub fn new(real: &Real) -> Self {
        Self {
            capacity_ah: real.capacity_ah,
            charge_in: BatteryParams::automotive_12v().charge_efficiency as f32,
            ocv_empty_v: real.ocv_empty_v,
            ocv_span_v: real.ocv_span_v,
            ohm_full: real.ohm_full,
            ohm_low: real.ohm_low,
            fast_ohm: real.fast_ohm,
            slow_ohm: real.slow_ohm,
            knee_a: real.knee_a,
            charging_a: 0.5,
            cranking_a: 100.0,
        }
    }

    /// 電流を数えて、次の残量を求める。4つの推定器が全部これを使う。
    pub fn count(&self, soc: f32, seen: &Seen) -> f32 {
        let ah = seen.current_a * seen.dt_s / 3600.0;
        let used_ah = if ah < 0.0 { ah * self.charge_in } else { ah };
        (soc - used_ah / self.capacity_ah).clamp(0.0, 1.0)
    }

    /// 遅い分極の次の値 (V)。
    pub fn next_slow(&self, slow_v: f32, seen: &Seen) -> f32 {
        let goal = bent_a(seen.current_a, self.knee_a) * self.slow_ohm;
        goal + (slow_v - goal) * seen.keep_slow
    }

    /// いまの電圧が、残量の手がかりになるか。
    ///
    /// 充電中は発電機が電圧を決めている。始動中は電流が大きすぎて、内部抵抗の
    /// わずかな違いが電圧を大きく変えてしまう。どちらも残量の話ではないので使わない。
    ///
    /// 前に作った `pbacid_lab.html` のEKFは、予想から大きく外れた電圧を捨てることで
    /// 充電中をしのいでいた。ここでは電流を見て先に除く。試したところ、このほうが外れが
    /// 小さく、先に除いてしまえば、大きく外れた電圧を捨てる処理は足しても変わらなかった。
    pub fn voltage_tells(&self, seen: &Seen) -> bool {
        seen.current_a > -self.charging_a && seen.current_a < self.cranking_a
    }

    /// 残量 `soc`、遅い分極 `slow_v` のときに、電圧計が出すはずの値 (V)。
    pub fn expected_v(&self, soc: f32, slow_v: f32, current_a: f32) -> f32 {
        let used = 1.0 - soc;
        self.ocv_empty_v + self.ocv_span_v * soc
            - current_a * (self.ohm_full + self.ohm_low * used * used)
            - bent_a(current_a, self.knee_a) * self.fast_ohm
            - slow_v
    }

    /// 休んだときの電圧から残量を逆に求める。OCVが直線なので、割り算1つで戻せる。
    pub fn soc_at(&self, ocv_v: f32) -> f32 {
        ((ocv_v - self.ocv_empty_v) / self.ocv_span_v).clamp(0.0, 1.0)
    }
}
