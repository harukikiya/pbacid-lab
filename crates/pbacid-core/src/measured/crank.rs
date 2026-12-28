//! 始動の大電流（200Aを3秒）を、気温を変えて測ったデータとの突き合わせ。
//!
//! 使うのは、始動用の12V 15Ahに200Aを3秒流し、5分休む、を繰り返した測定。気温は
//! 25、15、5、−5、−15℃の5つ。出典と間引き方は `data/README.md`。
//!
//! ## 下がり幅で比べる理由
//!
//! 電圧をそのまま比べると、残量とOCVの関係のずれと、抵抗のずれが混ざる。そこで、流す直前の
//! 電圧（5分休んだ後）は測った値を使い、**そこからどれだけ下がるか**だけを計算と比べる。
//! 始動で知りたいのも「どこまで下がるか」なので、目的にも合う。

use super::table;
use crate::cell::{Battery, BatteryParams};

/// パルス放電の表の本文。1行が、200Aを3秒流した1回分。
pub const PULSES: &str = include_str!("../../data/cvut-15ah/pulses.csv");

/// 流した電流 (A)。測定の記録では200.0〜200.1A。
pub const CURRENT_A: f64 = 200.0;
/// 流した時間 (秒)。
pub const LOAD_S: f64 = 3.0;
/// 定格の容量 (Ah)。出典の表題にある値で、測った容量ではない。
pub const CAPACITY_AH: f64 = 15.0;

/// 流し始めてから、電圧を読んだ時刻 (秒)。
///
/// 0秒の記録もあるが使わない。電流が立ち上がる途中で、値が1回ごとに1V近くばらつくため。
pub const LOAD_TIMES_S: [f64; 10] = [0.1, 0.2, 0.3, 0.5, 0.7, 1.0, 1.5, 2.0, 2.5, 3.0];
/// 止めてから、電圧を読んだ時刻 (秒)。最後の300秒が、次の1回の直前にあたる。
pub const AFTER_TIMES_S: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 300.0];

// ---------------------------------------------------------------- データの形

/// 200Aを3秒流した1回分。
#[derive(Debug, Clone, Copy)]
pub struct Pulse {
    /// 気温 (℃)。
    pub temperature_c: f64,
    /// その気温で何回目か（1から）。
    pub count: u32,
    /// この回より前に出た電気の量 (Ah)。
    pub before_ah: f64,
    /// 流す直前の電圧 (V)。5分休んだ後の値。
    pub rest_v: f64,
    /// [`LOAD_TIMES_S`] の時刻の電圧 (V)。
    pub load_v: [f64; 10],
    /// [`AFTER_TIMES_S`] の時刻の電圧 (V)。
    pub after_v: [f64; 9],
}

impl Pulse {
    /// 流す直前の残量（0〜1）。満充電から始め、出た量を定格の容量で割って引く。
    pub fn soc(&self) -> f64 { 1.0 - self.before_ah / CAPACITY_AH }

    /// 満充電に近い2〜11回目か。どの気温にもそろっているので、気温どうしを同じ残量で比べられる。
    pub fn is_near_full(&self) -> bool { (2..=11).contains(&self.count) }
}

/// 表を読む。途中で8.4Vを下回って3秒流せなかった回は、もともと入れていない。
pub fn pulses() -> Vec<Pulse> {
    table(PULSES)
        .iter()
        .map(|r| Pulse {
            temperature_c: r[0],
            count: r[1] as u32,
            before_ah: r[2],
            rest_v: r[3],
            load_v: r[4..14].try_into().expect("流している間の10点"),
            after_v: r[14..23].try_into().expect("止めたあとの9点"),
        })
        .collect()
}

// ---------------------------------------------------------------- 突き合わせ

/// 係数の組 `params` で、[`LOAD_TIMES_S`] の時刻までに電圧がどれだけ下がるか (V)。
///
/// 本体の [`Battery`] を、休みきった状態（分極が0）から動かす。
pub fn sag_v(params: &BatteryParams, soc: f64) -> [f64; 10] {
    let mut b = Battery::new(BatteryParams { initial_soc: soc, ..params.clone() });
    let before = b.terminal_voltage_v(0.0);
    let mut t = 0.0;
    LOAD_TIMES_S.map(|until| {
        b.step(CURRENT_A, until - t);
        t = until;
        before - b.terminal_voltage_v(CURRENT_A)
    })
}

/// 流している間の電圧の予測 (V)。測った直前の電圧から、計算の下がり幅を引く。
pub fn predict_v(params: &BatteryParams, pulse: &Pulse) -> [f64; 10] {
    sag_v(params, pulse.soc()).map(|sag| pulse.rest_v - sag)
}

/// 3秒後の電圧の、予測と実測の差の平均 (V)。プラスなら、計算のほうが高い（楽観的）。
///
/// `params` には、気温から係数の組を作る関数を渡す。
pub fn end_error_v(params: impl Fn(f64) -> BatteryParams, pulses: &[Pulse]) -> f64 {
    let sum: f64 = pulses
        .iter()
        .map(|p| predict_v(&params(p.temperature_c), p)[9] - p.load_v[9])
        .sum();
    sum / pulses.len() as f64
}

/// 流している間のずれ (V)。10点の差を二乗して平均し、平方根をとる（RMS）。
pub fn load_error_v(params: impl Fn(f64) -> BatteryParams, pulses: &[Pulse]) -> f64 {
    let sum: f64 = pulses
        .iter()
        .map(|p| {
            let v = predict_v(&params(p.temperature_c), p);
            (0..10).map(|i| (v[i] - p.load_v[i]).powi(2)).sum::<f64>() / 10.0
        })
        .sum();
    (sum / pulses.len() as f64).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near_full(temperature_c: f64) -> Vec<Pulse> {
        let mut all = pulses();
        all.retain(|p| p.temperature_c == temperature_c && p.is_near_full());
        all
    }

    #[test]
    fn data_is_complete() {
        let all = pulses();
        assert_eq!(all.len(), 155);
        for t in [25.0, 15.0, 5.0, -5.0, -15.0] { assert_eq!(near_full(t).len(), 10); }
        for p in &all {
            // 流している間は直前より低く、止めたあとは上がり続ける
            assert!(p.load_v.iter().all(|v| *v < p.rest_v), "{p:?}");
            assert!(p.after_v.windows(2).all(|w| w[1] >= w[0]), "{p:?}");
        }
        // 1回で出る量は、200A×3秒
        let step = all[2].before_ah - all[1].before_ah;
        assert!((step - CURRENT_A * LOAD_S / 3600.0).abs() < 1e-3);
    }

    #[test]
    fn sag_is_zero_without_resistance_and_grows_with_it() {
        // 抵抗を2倍にすると、オーム損の分だけ下がり幅が2倍になる
        let p = BatteryParams {
            polarization_fast_resistance_ohm: 0.0,
            polarization_resistance_ohm: 0.0,
            peukert_k: 1.0,
            ..BatteryParams::automotive_12v()
        };
        let sag = |ohm: f64| sag_v(&BatteryParams { resistance_base_ohm: ohm, ..p.clone() }, 1.0)[9];
        // 抵抗が0なら、残るのは3秒で使った分のOCVの下がりだけ
        assert!((0.0..0.01).contains(&sag(0.0)), "{}", sag(0.0));
        assert!(((sag(0.02) - sag(0.0)) / (sag(0.01) - sag(0.0)) - 2.0).abs() < 1e-9);
    }
}
