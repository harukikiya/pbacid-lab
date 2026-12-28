//! 始動の大電流（200Aを3秒）を、気温を変えて測ったデータとの突き合わせ。
//!
//! 使うのは、始動用の12V 15Ahに200Aを3秒流し、5分休む、を繰り返した測定。気温は
//! 25、15、5、−5、−15℃の5つ。出典と間引き方は `data/README.md`。
//!
//! ## 分かったこと
//!
//! **寒さで抵抗が増える強さは、本体の式の4割ほど。** 本体の式は、25℃から−15℃まで冷えると
//! オーム抵抗が3.9倍になる。測った下がり幅から求めると1.7倍だった。
//!
//! | 3秒後の電圧（2〜11回目の平均） | 25℃ | 15℃ | 5℃ | −5℃ | −15℃ |
//! |---|---|---|---|---|---|
//! | 実測 | 10.38V | 10.36V | 10.10V | 9.72V | 8.80V |
//! | [`sli_15ah_crank`] | 10.41V | 10.15V | 9.85V | 9.45V | 9.04V |
//! | 同じ抵抗で、気温の効きだけ本体の式 | 10.41V | 9.73V | 8.78V | 7.41V | 5.55V |
//!
//! 15℃と−5℃は、係数を決めるのに使っていない。この表の値はテスト `table_in_the_docs` で
//! 確かめている。
//!
//! 別の論文の測定も、同じ向きの結果だった。始動用50Ahと92Ahの、1kHzで測った抵抗は、25℃から
//! −30℃で約1.4倍と約1.7倍（図9を目で読んだ値）。本体の式では6.5倍になる。
//! Bauknecht ほか, Batteries 2023, 9(3), 176 <https://doi.org/10.3390/batteries9030176>
//!
//! ## 下がり幅で比べる理由
//!
//! 電圧をそのまま比べると、残量とOCVの関係のずれと、抵抗のずれが混ざる。そこで、流す直前の
//! 電圧（5分休んだ後）は測った値を使い、**そこからどれだけ下がるか**だけを計算と比べる。
//! 始動で知りたいのも「どこまで下がるか」なので、目的にも合う。
//!
//! ## 残るずれ
//!
//! 係数を動かしても消えないので、式の形から来ていると考えられる。
//!
//! - **寒さの効きは一定の割合ではない。** 実測は25℃から5℃までほとんど変わらず、−5℃より
//!   下で急に増える。本体の式は同じ割合で増え続けるので、中ほどの気温では下げすぎ、
//!   −15℃では下げ足りない（最大0.3V）。
//! - **使った量に対する悪くなり方が、寒いほど速い。** 本体の式では、残量による増え方が
//!   気温によらない。12回目より後は、その分だけ下げ足りない（平均0.2V前後）。
//! - **止めた直後の戻りが小さい。** 止めて5秒後に残っている分は、実測が25℃で0.29V、
//!   −15℃で0.45V、計算はどちらも0.14V。実物は、流し始めの速さと止めたあとの速さが違う。
//! - 満充電の直後の1回目は、表面電荷の分だけ電圧が高く、下がり方の形も違う。係数を決める
//!   のには使わない。
//!
//! ## 決まらないこと
//!
//! - 電流を変えた測定がないので、200Aより小さい始動で分極がどれだけになるかは分からない。
//!   `measured` の表では、小さい電流ほど抵抗が大きく見える。
//! - 測ったのは1個の電池。気温の値は試験の条件で、液の温度の記録はない。
//!
//! ## 読む順番
//!
//! [`Pulse`]（1回分のデータ）→ [`sag_v`]（計算の下がり幅）→ [`fit_shape`]（分極）→
//! [`fit_temperature`]（気温の効き）→ [`sli_15ah_crank`]（係数の組）。

use super::{fit_ocv, fit_ohmic, line, table};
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

/// 係数を決めるのに使う気温 (℃)。残りの15℃と−5℃は、確かめに取っておく。
pub const FIT_TEMPS_C: [f64; 3] = [25.0, 5.0, -15.0];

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

/// 係数を決めるのに使う回。3つの気温の、2〜11回目。
pub fn pulses_for_fitting() -> Vec<Pulse> {
    let mut all = pulses();
    all.retain(|p| FIT_TEMPS_C.contains(&p.temperature_c) && p.is_near_full());
    all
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

// ---------------------------------------------------------------- 係数の求め方

/// 200Aを `t` 秒流したとき、抵抗1Ω・時定数 `tau` の分極がどこまで育つか (V)。
fn grown(t: f64, tau: f64) -> f64 { CURRENT_A * (1.0 - (-t / tau).exp()) }

/// 200Aを `t` 秒流したとき、残量が減ってOCVそのものが下がる分 (V)。
///
/// 3秒でも0.02Vほどある。引いておかないと、3秒間ずっと下がり続ける遅い分極に混ざり、
/// 抵抗が1割ほど大きく出る（テスト `fit_recovers_known_values_from_made_up_data` で気づいた）。
fn ocv_fall_v(t: f64) -> f64 {
    let (full, empty) = fit_crank_ocv();
    6.0 * (full - empty) * CURRENT_A * t / 3600.0 / CAPACITY_AH
}

/// 遅い分極の時定数 (秒) を、止めて5秒後から5分後までの戻りから求める。
///
/// 休んでいる間は残量が変わらないので、戻る電圧は分極が消えていく分だけになる。最初の5秒は
/// 速い分極が混ざるので見ない。時定数を1つ仮に決めれば、抵抗は「実測に何倍すれば合うか」の
/// 計算1回で出るので、時定数だけを5%刻みで試す（`fit_polarization` と同じ考え方）。
///
/// ここで出る抵抗は使わない。流している間の形と合わないため（[`fit_shape`]）。
pub fn fit_slow_tau(pulses: &[Pulse]) -> f64 {
    let left = |tau: f64| {
        // x: 抵抗が1Ωだったら残っている分極、y: 5分後の電圧まであといくら戻るか
        let rows: Vec<(f64, f64)> = pulses
            .iter()
            .flat_map(|p| {
                let u = AFTER_TIMES_S.map(|t| grown(LOAD_S, tau) * (-t / tau).exp());
                (2..8).map(move |i| (u[i] - u[8], p.after_v[8] - p.after_v[i]))
            })
            .collect();
        let ohm = rows.iter().map(|(x, y)| x * y).sum::<f64>()
            / rows.iter().map(|(x, _)| x * x).sum::<f64>();
        rows.iter().map(|(x, y)| (ohm * x - y).powi(2)).sum::<f64>()
    };
    smallest((0..80).map(|i| 5.0 * 1.05_f64.powi(i)), left)
}

/// 2つの分極の抵抗と、速いほうの時定数。
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    /// 速い分極の抵抗 (Ω)。
    pub fast_ohm: f64,
    /// 速い分極の時定数 (秒)。
    pub fast_tau_s: f64,
    /// 遅い分極の抵抗 (Ω)。
    pub slow_ohm: f64,
    /// 遅い分極の時定数 (秒)。[`fit_slow_tau`] の値。
    pub slow_tau_s: f64,
}

/// 流している間の下がり方の形から、2つの分極を求める。
///
/// 0.1秒の電圧を基準にして、そこからさらに下がった分だけを見る。オーム損は電流が同じなら
/// 変わらないので、引き算で消える。OCVが下がった分も引く（`ocv_fall_v`）。残るのは、すぐ落ち着く分（速い分極）と、3秒間ずっと
/// 下がり続ける分（遅い分極）の足し算になる。
///
/// 速いほうの時定数を仮に決めると、2つの抵抗は連立方程式1つで出る。
///
/// ```text
/// [Σff  Σfs] [速い抵抗]   [Σfy]      f, s: 抵抗が1Ωのときの、速い・遅い分極の育ち
/// [Σfs  Σss] [遅い抵抗] = [Σsy]      y   : 測った、0.1秒からの下がり幅（OCVの分を除く）
/// ```
pub fn fit_shape(pulses: &[Pulse]) -> Shape {
    let slow_tau_s = fit_slow_tau(pulses);
    let fall = LOAD_TIMES_S.map(ocv_fall_v);
    let solve = |tau: f64| {
        let from_first = |t: f64, tau: f64| grown(t, tau) - grown(LOAD_TIMES_S[0], tau);
        let rows: Vec<(f64, f64, f64)> = pulses
            .iter()
            .flat_map(|p| {
                (1..10).map(move |i| {
                    let t = LOAD_TIMES_S[i];
                    let deeper = (p.load_v[0] - p.load_v[i]) - (fall[i] - fall[0]);
                    (from_first(t, tau), from_first(t, slow_tau_s), deeper)
                })
            })
            .collect();
        let sum = |g: fn(&(f64, f64, f64)) -> f64| rows.iter().map(g).sum::<f64>();
        let (ff, fs, ss) = (sum(|r| r.0 * r.0), sum(|r| r.0 * r.1), sum(|r| r.1 * r.1));
        let (fy, sy) = (sum(|r| r.0 * r.2), sum(|r| r.1 * r.2));
        let det = ff * ss - fs * fs;
        let (fast, slow) = ((fy * ss - sy * fs) / det, (sy * ff - fy * fs) / det);
        let left: f64 = rows.iter().map(|r| (fast * r.0 + slow * r.1 - r.2).powi(2)).sum();
        (fast, slow, left)
    };
    let fast_tau_s = smallest((0..70).map(|i| 0.05 * 1.05_f64.powi(i)), |tau| solve(tau).2);
    let (fast_ohm, slow_ohm, _) = solve(fast_tau_s);
    Shape { fast_ohm, fast_tau_s, slow_ohm, slow_tau_s }
}

/// 1つの気温の、オーム抵抗の土台 (Ω)。下がり幅から、分極とOCVの分を引いた残り。
///
/// 残量による増え方は本体の式のまま使う（`fit_ohmic`）。
pub fn ohmic_at(pulses: &[Pulse], shape: &Shape, temperature_c: f64) -> f64 {
    let fall = LOAD_TIMES_S.map(ocv_fall_v);
    fit_ohmic(pulses.iter().filter(|p| p.temperature_c == temperature_c).flat_map(|p| {
        (0..10).map(move |i| {
            let t = LOAD_TIMES_S[i];
            let polarization = shape.fast_ohm * grown(t, shape.fast_tau_s)
                + shape.slow_ohm * grown(t, shape.slow_tau_s);
            let soc = p.soc() - CURRENT_A * t / 3600.0 / CAPACITY_AH;
            (soc, (p.rest_v - p.load_v[i] - fall[i] - polarization) / CURRENT_A)
        })
    }))
}

/// オーム抵抗と気温の関係 `R(T) = R25 × exp(傾き × (25 − T))` を求める。
/// 返すのは `(R25 (Ω), 傾き (1/℃))`。
///
/// 両辺の対数をとると `ln R = ln R25 + 傾き × (25 − T)` で、直線になる。あとは、OCVのときと
/// 同じ直線の当てはめでよい。
pub fn fit_temperature(pulses: &[Pulse], shape: &Shape) -> (f64, f64) {
    let points =
        FIT_TEMPS_C.map(|t| (25.0 - t, ohmic_at(pulses, shape, t).ln()));
    let (slope, at_25) = line(&points);
    (at_25.exp(), slope)
}

/// 候補の中から、`cost` がいちばん小さいものを返す。
fn smallest(candidates: impl Iterator<Item = f64>, cost: impl Fn(f64) -> f64) -> f64 {
    candidates.min_by(|a, b| cost(*a).total_cmp(&cost(*b))).expect("候補が1つはある")
}

// ---------------------------------------------------------------- 係数の組

/// 寒さで抵抗が増える傾き (1/℃)。[`fit_temperature`] の結果を丸めた値。
///
/// 本体の式では0.034。同じ形の式なので、この2つはそのまま比べられる。
pub const TEMPERATURE_SLOPE_PER_C: f64 = 0.0134;

/// 25℃のオーム抵抗の土台 (Ω)。
const OHMIC_25C_OHM: f64 = 0.0079;

/// 始動用 12V 15Ah。200Aを3秒流すときの、気温 `temperature_c` での係数。
///
/// 求め方は [`fit_shape`] と [`fit_temperature`]。書いた値と求めた値が食い違わないことは、
/// テスト `written_values_match_the_fit` で確かめている。
///
/// | 係数 | 既定値を容量で換算 | 実測から | 何から決めたか |
/// |---|---|---|---|
/// | 比重 満 / 空 | 1.265 / 1.100 | 1.331 / 1.075 | 25℃の、5分休んだ後の電圧 |
/// | オーム抵抗（25℃） | 18mΩ | 7.9mΩ | 下がり幅から分極を引いた残り |
/// | 気温の傾き | 0.034 | 0.0134 | 25、5、−15℃の抵抗 |
/// | 速い分極 | 6mΩ、5秒 | 4.0mΩ、0.19秒 | 0.1秒から3秒までの下がり方 |
/// | 遅い分極 | 12mΩ、900秒 | 11mΩ、41秒 | 同上と、止めたあとの戻り |
/// | Peukert指数 | 1.20 | 1.0（効果なし） | 使った量と、充電で戻した量 |
///
/// - 「空」の比重は、残量35%までの直線を延ばした値。空の近くは測っていない。
/// - Peukert指数を1.0にしたのは、200Aで出した8.8Ahに対し、充電で戻した量が9.2Ahだったから。
///   1.20なら残量は3倍の速さで減り、戻す量も3倍ほど要るはず。
///
/// ## 気温の傾きの入れ方
///
/// 本体の式は傾きが決まった数（0.034）なので、係数としては渡せない。ここでは本体を変えずに、
/// **その気温で狙いの抵抗になるよう、土台の値のほうを逆算**する。だから、返ってきた組の
/// 気温だけをあとから変えると、傾きは0.034に戻ってしまう。気温ごとに作り直すこと。
pub fn sli_15ah_crank(temperature_c: f64) -> BatteryParams {
    let wanted = OHMIC_25C_OHM * (TEMPERATURE_SLOPE_PER_C * (25.0 - temperature_c)).exp();
    BatteryParams {
        resistance_base_ohm: wanted / built_in_temperature_factor(temperature_c),
        temperature_c,
        ..sli_15ah_crank_with_built_in_temperature(temperature_c)
    }
}

/// [`sli_15ah_crank`] と同じ抵抗と分極で、気温の効きだけ本体の式（0.034）を使う組。
///
/// 気温の式だけを取り出して比べるためのもの。25℃では [`sli_15ah_crank`] と同じになる。
pub fn sli_15ah_crank_with_built_in_temperature(temperature_c: f64) -> BatteryParams {
    BatteryParams {
        capacity_ah: CAPACITY_AH,
        peukert_k: 1.0,
        specific_gravity_full: 1.331,
        specific_gravity_empty: 1.075,
        resistance_base_ohm: OHMIC_25C_OHM,
        polarization_fast_resistance_ohm: 0.0040,
        polarization_fast_tau_s: 0.19,
        polarization_resistance_ohm: 0.0108,
        relaxation_tau_s: 41.0,
        initial_soc: 1.0,
        temperature_c,
        // 充電効率は、このデータから決まらないので既定値のまま
        ..BatteryParams::automotive_12v()
    }
}

/// 本体の式で、25℃から `temperature_c` へ変えたときに抵抗が何倍になるか。
///
/// 0.034をここに書き写すと、本体が変わったときに気づけない。本体に計算させて割り算する。
fn built_in_temperature_factor(temperature_c: f64) -> f64 {
    let ohm = |t: f64| {
        Battery::new(BatteryParams { temperature_c: t, ..BatteryParams::automotive_12v() })
            .internal_resistance_ohm()
    };
    ohm(temperature_c) / ohm(25.0)
}

/// 満充電と空の比重を、25℃の休んだ後の電圧から求める。1回目は表面電荷が残るので外す。
///
/// 25℃だけにしたのは、寒いほど5分では戻りきらず、電圧が低めに読めるため。
pub fn fit_crank_ocv() -> (f64, f64) {
    let all = pulses();
    fit_ocv(
        all.iter()
            .filter(|p| p.temperature_c == 25.0 && p.count > 2)
            .map(|p| (p.soc(), p.rest_v)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measured::automotive_scaled_to;

    fn near_full(temperature_c: f64) -> Vec<Pulse> {
        let mut all = pulses();
        all.retain(|p| p.temperature_c == temperature_c && p.is_near_full());
        all
    }

    fn close(written: f64, fitted: f64) {
        assert!((written / fitted - 1.0).abs() < 0.03, "書いた値 {written}、求めた値 {fitted}");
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

    #[test]
    fn written_values_match_the_fit() {
        let (p, w) = (pulses_for_fitting(), sli_15ah_crank(25.0));
        let shape = fit_shape(&p);
        let (ohm, slope) = fit_temperature(&p, &shape);
        close(w.resistance_base_ohm, ohm);
        close(TEMPERATURE_SLOPE_PER_C, slope);
        close(w.polarization_fast_resistance_ohm, shape.fast_ohm);
        close(w.polarization_fast_tau_s, shape.fast_tau_s);
        close(w.polarization_resistance_ohm, shape.slow_ohm);
        close(w.relaxation_tau_s, shape.slow_tau_s);
        let (full, empty) = fit_crank_ocv();
        close(w.specific_gravity_full, full);
        close(w.specific_gravity_empty, empty);
    }

    #[test]
    fn fit_recovers_known_values_from_made_up_data() {
        // 答えの分かっている電池で波形を作り、同じ手順で元の値に戻れるか
        let mut made = pulses_for_fitting();
        for p in &mut made {
            let params = BatteryParams { initial_soc: p.soc(), ..sli_15ah_crank(p.temperature_c) };
            let mut b = Battery::new(params);
            p.rest_v = b.terminal_voltage_v(0.0);
            let mut t = 0.0;
            p.load_v = LOAD_TIMES_S.map(|s| {
                b.step(CURRENT_A, s - t);
                t = s;
                b.terminal_voltage_v(CURRENT_A)
            });
            t = 0.0;
            p.after_v = AFTER_TIMES_S.map(|s| {
                b.step(0.0, s - t);
                t = s;
                b.terminal_voltage_v(0.0)
            });
        }
        let shape = fit_shape(&made);
        let (ohm, slope) = fit_temperature(&made, &shape);
        let near = |found: f64, truth: f64| {
            assert!((found / truth - 1.0).abs() < 0.05, "求めた値 {found}、答え {truth}");
        };
        near(ohm, OHMIC_25C_OHM);
        near(slope, TEMPERATURE_SLOPE_PER_C);
        near(shape.fast_ohm, 0.0040);
        near(shape.fast_tau_s, 0.19);
        near(shape.slow_ohm, 0.0108);
        near(shape.slow_tau_s, 41.0);
    }

    #[test]
    fn the_set_gives_the_wanted_resistance_at_each_temperature() {
        // 土台を逆算した組を本体に入れると、狙った傾きの抵抗になる
        for t in [25.0, 0.0, -15.0] {
            let ohm = Battery::new(sli_15ah_crank(t)).internal_resistance_ohm();
            let wanted = OHMIC_25C_OHM * (TEMPERATURE_SLOPE_PER_C * (25.0 - t)).exp();
            assert!((ohm / wanted - 1.0).abs() < 1e-9, "{t}℃: {ohm}");
        }
    }

    #[test]
    fn table_in_the_docs() {
        let mean = |f: &dyn Fn(&Pulse) -> f64, t: f64| {
            let p = near_full(t);
            p.iter().map(f).sum::<f64>() / p.len() as f64
        };
        for (t, measured, fitted, built_in) in [
            (25.0, 10.38, 10.41, 10.41),
            (15.0, 10.36, 10.15, 9.73),
            (5.0, 10.10, 9.85, 8.78),
            (-5.0, 9.72, 9.45, 7.41),
            (-15.0, 8.80, 9.04, 5.55),
        ] {
            let near = |written: f64, v: f64| {
                assert!((written - v).abs() < 0.02, "{t}℃: 書いた値 {written}、計算 {v:.3}");
            };
            near(measured, mean(&|p| p.load_v[9], t));
            near(fitted, mean(&|p| predict_v(&sli_15ah_crank(t), p)[9], t));
            let other = sli_15ah_crank_with_built_in_temperature(t);
            near(built_in, mean(&|p| predict_v(&other, p)[9], t));
        }
    }

    #[test]
    fn closer_than_the_built_in_temperature_on_unused_temperatures() {
        // 15℃と−5℃は、係数を決めるのに使っていない
        for t in [15.0, -5.0] {
            let p = near_full(t);
            let before = end_error_v(sli_15ah_crank_with_built_in_temperature, &p).abs();
            let after = end_error_v(sli_15ah_crank, &p).abs();
            assert!(after < 0.35, "{t}℃: {after}");
            assert!(after < before / 2.0, "{t}℃: {before} → {after}");
        }
    }

    #[test]
    fn cold_hurts_less_than_the_built_in_formula_says() {
        // 係数を使わず、測った下がり幅だけで見る。気温の効きが強すぎることは、合わせ方によらない
        let sag = |t: f64| {
            let p = near_full(t);
            p.iter().map(|p| p.rest_v - p.load_v[9]).sum::<f64>() / p.len() as f64
        };
        let measured = sag(-15.0) / sag(25.0);
        assert!((1.45..1.60).contains(&measured), "{measured}");
        assert!(built_in_temperature_factor(-15.0) > 3.8);
    }

    #[test]
    fn known_gaps_remain() {
        // 合わない所を、合っているかのように直さないための記録
        let mut later = pulses();
        later.retain(|p| p.count >= 12);
        let late = end_error_v(sli_15ah_crank, &later);
        assert!((0.1..0.35).contains(&late), "12回目より後は、計算のほうが高い: {late}");
        let cold = end_error_v(sli_15ah_crank, &near_full(-15.0));
        assert!((0.1..0.35).contains(&cold), "−15℃は、計算のほうが高い: {cold}");

        // 止めて5秒後に残っている分極は、実測の7割に届かない
        let warm = near_full(25.0);
        let left = warm.iter().map(|p| p.rest_v - p.after_v[2]).sum::<f64>() / 10.0;
        let mut b = Battery::new(sli_15ah_crank(25.0));
        b.step(CURRENT_A, LOAD_S);
        b.step(0.0, 5.0);
        assert!(b.polarization_v() < 0.7 * left, "{} {left}", b.polarization_v());
    }

    #[test]
    fn better_than_the_scaled_defaults_everywhere() {
        let scaled = |t: f64| {
            BatteryParams { temperature_c: t, peukert_k: 1.0, ..automotive_scaled_to(CAPACITY_AH) }
        };
        for t in [25.0, 15.0, 5.0, -5.0, -15.0] {
            let p = near_full(t);
            assert!(load_error_v(sli_15ah_crank, &p) < load_error_v(scaled, &p) / 5.0, "{t}℃");
        }
    }
}
