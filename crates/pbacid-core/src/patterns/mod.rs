//! 見たい現象を1つに絞ったシミュレーション（`web/patterns.html` の参照実装）。
//!
//! 本体の [`crate::cell::Battery`] は「電流を流して電圧を見る」汎用のモデル。
//! ここでは条件を決めると最後まで計算し、経過を並べて返す。画面側は返ってきた
//! 経過を描くだけなので、同じ式をJSに写しても数値で突き合わせられる。
//!
//! ## ここで足した仮定
//!
//! 本体の式と係数はそのまま使い、足りないものだけを足している。
//!
//! - [`exhaustion_drop_v`] は、使うほど電圧が下がり、残量が尽きる直前に急に落ち込む分。
//!   Shepherdの式の `K·I·(1−s)/s` の形を借りた。係数は本体の分極抵抗と同じ桁に置いた仮定。
//!   寒いと硫酸の抵抗率の2乗で増える（[`used_up_drop_v`]）。
//! - [`crank_pass_v`] は、始動の合否の目安。DENSOの整備資料にある負荷試験の表。
//!   試験は「CCAの半分の電流を15秒」なので、ここでの150A×3秒とは条件が違う。

use crate::acid::resistivity_ratio;
use crate::cell::{Battery, BatteryParams};

pub mod cold_crank;
pub mod parked;
pub mod short_trips;
pub mod stratification;
pub mod sulfation;
pub mod weak_cell;

/// 残量が尽きる直前の落ち込みの係数 (Ω、バッテリー全体、25℃)。仮定値。
///
/// 始動用15Ahの測定では3.4mΩ（[`crate::measured::crank::USED_UP_OHM`]）。容量に反比例する
/// として45Ahに直すと1.1mΩなので、ここの2mΩは厳しめ（早く落ち込む側）にあたる。
pub const EXHAUSTION_OHM: f64 = 0.002;

/// 残量が尽きる直前の電圧の落ち込み (V)。放電中だけ効く。
///
/// `s` が1のとき0で、0に近づくほど急に大きくなる。本体のOCVはSOC=0でも
/// 約11.7Vあるため、この項がないと空の電池でも始動できることになってしまう。
pub fn exhaustion_drop_v(current_a: f64, soc: f64, temperature_c: f64) -> f64 {
    used_up_drop_v(EXHAUSTION_OHM, current_a, soc, temperature_c)
}

/// 使うほど下がる分 (V)。係数を選べる形で、[`exhaustion_drop_v`] の中身。
///
/// ```text
/// 係数 × I × (ρ(T)/ρ(25℃))² × 使った量／残り
/// ```
///
/// 寒いと、極板の奥まで電気を通す液も、奥へ染みこむ硫酸も、どちらも動きにくくなる。
/// 2つの掛け算なので、抵抗率の倍率の2乗とした。始動用15Ahの測定での確かめは
/// [`crate::measured::crank`]。
pub fn used_up_drop_v(ohm_at_25c: f64, current_a: f64, soc: f64, temperature_c: f64) -> f64 {
    if current_a <= 0.0 { return 0.0; }
    let s = soc.clamp(1e-3, 1.0);
    ohm_at_25c * current_a * resistivity_ratio(temperature_c).powi(2) * (1.0 - s) / s
}

/// 負荷試験の合格電圧の表（温度℃, 電圧V）。DENSOの整備資料より。
/// 元の表は華氏10度刻みで、ここでは摂氏の併記をそのまま使う。
const PASS_TABLE: [(f64, f64); 8] = [
    (-17.8, 8.5), (-12.0, 8.7), (-7.0, 8.9), (-1.0, 9.1),
    (4.0, 9.3), (10.0, 9.4), (16.0, 9.5), (21.0, 9.6),
];

/// 始動の合否の目安にする電圧 (V)。表の間は直線でつなぎ、外は端の値を使う。
pub fn crank_pass_v(temperature_c: f64) -> f64 {
    let first = PASS_TABLE[0];
    if temperature_c <= first.0 { return first.1; }
    for w in PASS_TABLE.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if temperature_c <= t1 {
            return v0 + (v1 - v0) * (temperature_c - t0) / (t1 - t0);
        }
    }
    PASS_TABLE[PASS_TABLE.len() - 1].1
}

/// 指定した残量と温度から始める車載バッテリー。
pub(crate) fn battery_at(soc: f64, temperature_c: f64) -> Battery {
    Battery::new(BatteryParams { initial_soc: soc, temperature_c, ..BatteryParams::automotive_12v() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhaustion_drop_grows_as_soc_falls() {
        let mut prev = -1.0;
        for i in (1..=10).rev() {
            let v = exhaustion_drop_v(10.0, i as f64 / 10.0, 25.0);
            assert!(v > prev);
            prev = v;
        }
        assert_eq!(exhaustion_drop_v(10.0, 1.0, 25.0), 0.0);
        assert_eq!(exhaustion_drop_v(-10.0, 0.1, 25.0), 0.0, "充電中は効かない");
        // 寒いほど、同じ残量でも落ち込みが大きい
        assert!(exhaustion_drop_v(10.0, 0.5, -15.0) > 5.0 * exhaustion_drop_v(10.0, 0.5, 25.0));
    }

    #[test]
    fn pass_voltage_follows_table() {
        assert!((crank_pass_v(21.0) - 9.6).abs() < 1e-12);
        assert!((crank_pass_v(-1.0) - 9.1).abs() < 1e-12);
        assert_eq!(crank_pass_v(40.0), 9.6);
        assert_eq!(crank_pass_v(-30.0), 8.5);
        let mid = crank_pass_v(7.0);
        assert!(mid > 9.3 && mid < 9.4);
    }
}
