//! 始動の大電流（200Aを3秒）を、気温を変えて測ったデータとの突き合わせ。
//!
//! 使うのは、始動用の12V 15Ahに200Aを3秒流し、5分休む、を繰り返した測定。気温は
//! 25、15、5、−5、−15℃の5つ。出典と間引き方は `data/README.md`。
//!
//! ## 分かったこと
//!
//! **寒さの効きは、液（硫酸）の抵抗率の測定から組み立てると、よく合う。** 3つの式を比べた。
//!
//! | 3秒後の電圧（2〜11回目の平均） | 25℃ | 15℃ | 5℃ | −5℃ | −15℃ |
//! |---|---|---|---|---|---|
//! | 実測 | 10.38V | 10.36V | 10.10V | 9.72V | 8.80V |
//! | [`sli_15ah_crank`]: 硫酸の式 | 10.37V | 10.20V | 9.95V | 9.52V | 8.89V |
//! | [`sli_15ah_same_rate`]: 一定の割合（0.0134） | 10.41V | 10.15V | 9.85V | 9.45V | 9.04V |
//! | [`sli_15ah_before`]: 直す前の本体の式（0.034） | 10.41V | 9.73V | 8.78V | 7.41V | 5.55V |
//!
//! 15℃と−5℃は、係数を決めるのに使っていない。12回目より後も、どの気温でも使っていない。
//! 使っていない測定での、流している間のずれ（RMS）は次のとおり。どちらの表の値も、テスト
//! `table_in_the_docs` で確かめている。
//!
//! | ずれ | 15℃と−5℃（2〜11回目） | 12回目より後（4つの気温） |
//! |---|---|---|
//! | 硫酸の式 | 0.14V | 0.14V |
//! | 一定の割合 | 0.21V | 0.27V |
//! | 直す前 | 1.66V | 0.88V |
//!
//! ## 硫酸の式の組み立て
//!
//! ```text
//! 下がり幅 = I × 鉛の抵抗                          寒さで変わらない
//!          + I × 液の抵抗   × (ρ(T)/ρ(25℃))         液の抵抗率のとおりに増える
//!          + I × 使った分   × (ρ(T)/ρ(25℃))² × 使った量／残り
//!          + 分極                                  気温によらないとした
//! ```
//!
//! 3行目が「使うほど下がる」分。使うと極板の表面から順に反応が済み、続きは奥で起きる。奥まで
//! 行くには、電気は細い液の道を通り（抵抗率 `ρ` に比例）、硫酸も染みこむ必要がある。染みこむ
//! 速さは液のねばりで決まり、抵抗率と同じくらいの割合で遅くなると**仮定**した。2つが重なるので
//! `ρ` の2乗にした。合っているかは、合わせるのに使っていない12回目より後で確かめている。
//!
//! ## 選ぶときに試したほかの式
//!
//! どれも、同じ25、5、−15℃の2〜11回目に合わせた。
//!
//! - 硫酸の抵抗率だけ（3行目なし）: 使っていない気温で0.16V、12回目より後で0.30V。
//! - 3行目を `ρ` の0乗、1乗にする: 12回目より後が0.40V、0.30V。
//! - 3乗にする: 使っていない気温で0.12V、12回目より後で0.13V。2乗とほとんど同じ。この測定では
//!   どちらとも言えないので、理由を説明できる2乗にした。
//! - 一定の割合の式に3行目だけを足す: 0.19Vと0.22V。1行目と2行目を分ける意味はある。
//! - 鉛の抵抗が寒いほど少し下がることも入れる: 0.13Vと0.14V。ほとんど変わらないので省いた。
//!
//! 別の論文の測定も、同じ向きの結果だった。始動用50Ahと92Ahの、1kHzで測った抵抗は、25℃から
//! −30℃で約1.4倍と約1.7倍（図9を目で読んだ値）。直す前の式では6.5倍、硫酸の式では2.5倍になる。
//! Bauknecht ほか, Batteries 2023, 9(3), 176 <https://doi.org/10.3390/batteries9030176>
//!
//! メーカーの公称値36機種とも比べた（[`super::rated`]）。−18℃で出せる電流は27℃の何割か、の
//! 中央値0.70に対し、硫酸の式は0.69、直す前の式は0.41。
//!
//! ## 下がり幅で比べる理由
//!
//! 電圧をそのまま比べると、残量とOCVの関係のずれと、抵抗のずれが混ざる。そこで、流す直前の
//! 電圧（5分休んだ後）は測った値を使い、**そこからどれだけ下がるか**だけを計算と比べる。
//! 始動で知りたいのも「どこまで下がるか」なので、目的にも合う。
//!
//! ## 残るずれ
//!
//! - **15〜−5℃では、まだ下げすぎる。** 実測は25℃から5℃までほとんど変わらず、−5℃から−15℃で
//!   大きく落ちる。硫酸の式はもう少しなだらかで、−5℃の3秒後は0.2Vほど低く出る。残量や液の
//!   温度が分からないせいかどうかは、[`super::spread`] で確かめた。
//! - **−5℃より下の測定は、−15℃の1つだけ。** その下でどれだけ急になるかは、このデータでは
//!   分からない。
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
//! [`Pulse`]（1回分のデータ）→ [`CrankSet`] と [`sag_v`]（計算の下がり幅）→
//! [`fit_shape`]（分極）→ [`fit_cold`]（硫酸の式）→ [`sli_15ah_crank`]（係数の組）。
//! [`fit_temperature`] は、比べる相手の「一定の割合」の式のほう。

use super::{fit_ocv, fit_ohmic, least_squares, line, table};
use crate::acid::resistivity_ratio;
use crate::cell::{Battery, BatteryParams, ColdLaw};
use crate::patterns::used_up_drop_v;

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

/// 始動の係数の組。本体の係数に、使うほど下がる分の係数を足したもの。
#[derive(Debug, Clone)]
pub struct CrankSet {
    /// 本体の係数。
    pub params: BatteryParams,
    /// 使うほど下がる分の係数 (Ω、25℃)。式は [`used_up_drop_v`]。0なら、この分はない。
    pub used_up_ohm: f64,
}

/// 係数の組 `set` で、[`LOAD_TIMES_S`] の時刻までに電圧がどれだけ下がるか (V)。
///
/// 本体の [`Battery`] を、休みきった状態（分極が0）から動かす。
pub fn sag_v(set: &CrankSet, soc: f64) -> [f64; 10] {
    let mut b = Battery::new(BatteryParams { initial_soc: soc, ..set.params.clone() });
    let before = b.terminal_voltage_v(0.0);
    let mut t = 0.0;
    LOAD_TIMES_S.map(|until| {
        b.step(CURRENT_A, until - t);
        t = until;
        before - b.terminal_voltage_v(CURRENT_A)
            + used_up_drop_v(set.used_up_ohm, CURRENT_A, b.soc(), set.params.temperature_c)
    })
}

/// 流している間の電圧の予測 (V)。測った直前の電圧から、計算の下がり幅を引く。
pub fn predict_v(set: &CrankSet, pulse: &Pulse) -> [f64; 10] {
    sag_v(set, pulse.soc()).map(|sag| pulse.rest_v - sag)
}

/// 3秒後の電圧の、予測と実測の差の平均 (V)。プラスなら、計算のほうが高い（楽観的）。
///
/// `set` には、気温から係数の組を作る関数を渡す。
pub fn end_error_v(set: impl Fn(f64) -> CrankSet, pulses: &[Pulse]) -> f64 {
    let sum: f64 = pulses
        .iter()
        .map(|p| predict_v(&set(p.temperature_c), p)[9] - p.load_v[9])
        .sum();
    sum / pulses.len() as f64
}

/// 流している間のずれ (V)。10点の差を二乗して平均し、平方根をとる（RMS）。
pub fn load_error_v(set: impl Fn(f64) -> CrankSet, pulses: &[Pulse]) -> f64 {
    let sum: f64 = pulses
        .iter()
        .map(|p| {
            let v = predict_v(&set(p.temperature_c), p);
            (0..10).map(|i| (v[i] - p.load_v[i]).powi(2)).sum::<f64>() / 10.0
        })
        .sum();
    (sum / pulses.len() as f64).sqrt()
}

// ---------------------------------------------------------------- 係数の求め方

/// 200Aを `t` 秒流したとき、抵抗1Ω・時定数 `tau` の分極がどこまで育つか (V)。
fn grown(t: f64, tau: f64) -> f64 { CURRENT_A * (1.0 - (-t / tau).exp()) }

/// 200Aを流したとき、残量が減ってOCVそのものが下がる分 (V)。[`LOAD_TIMES_S`] の順。
///
/// 3秒でも0.02Vほどある。引いておかないと、3秒間ずっと下がり続ける遅い分極に混ざり、
/// 抵抗が1割ほど大きく出る（テスト `fit_recovers_known_values_from_made_up_data` で気づいた）。
pub(super) fn ocv_falls_v() -> [f64; 10] {
    let (full, empty) = fit_crank_ocv();
    LOAD_TIMES_S.map(|t| 6.0 * (full - empty) * CURRENT_A * t / 3600.0 / CAPACITY_AH)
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
/// 変わらないので、引き算で消える。OCVが下がった分も引く（`ocv_falls_v`）。残るのは、すぐ落ち着く分（速い分極）と、3秒間ずっと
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
    let fall = ocv_falls_v();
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
    let fall = ocv_falls_v();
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

/// 硫酸の式の、3つの抵抗 (Ω)。どれも25℃での値。
#[derive(Debug, Clone, Copy)]
pub struct Cold {
    /// 鉛の部分。寒さで変わらない。
    pub lead_ohm: f64,
    /// 液の部分。抵抗率のとおりに増える。
    pub acid_ohm: f64,
    /// 使うほど下がる分。抵抗率の2乗で増える。
    pub used_up_ohm: f64,
}

impl Cold {
    /// オーム抵抗のうち、液が受け持つ割合。
    pub fn acid_share(&self) -> f64 { self.acid_ohm / (self.lead_ohm + self.acid_ohm) }
}

/// 1回分の10点を、[`fit_cold`] の連立方程式の行 `(3つの倍率, 測った抵抗)` にする。
///
/// 倍率は順に、鉛の部分、液の部分、使うほど下がる分に掛かる。気温と残量だけで決まり、
/// 係数にはよらない。測った抵抗 (Ω) は、下がり幅から分極とOCVの分を引き、電流で割ったもの。
/// `fall` は [`ocv_falls_v`] の値。何度も呼ぶときに毎回求め直さなくて済むよう、外から渡す。
pub(super) fn cold_rows(
    pulse: &Pulse,
    shape: &Shape,
    fall: &[f64; 10],
) -> [([f64; 3], f64); 10] {
    let cold = resistivity_ratio(pulse.temperature_c);
    std::array::from_fn(|i| {
        let t = LOAD_TIMES_S[i];
        let polarization = shape.fast_ohm * grown(t, shape.fast_tau_s)
            + shape.slow_ohm * grown(t, shape.slow_tau_s);
        let soc = pulse.soc() - CURRENT_A * t / 3600.0 / CAPACITY_AH;
        let low = 1.0 + 1.5 * (1.0 - soc).powi(2); // 残量で増える分。本体の式のまま
        let used = (1.0 - soc) / soc;
        let ohm = (pulse.rest_v - pulse.load_v[i] - fall[i] - polarization) / CURRENT_A;
        ([low, low * cold, used * cold * cold], ohm)
    })
}

/// 硫酸の式の3つの抵抗を、下がり幅から求める。
///
/// 下がり幅から分極とOCVの分を引いて電流で割ると、残りは「3つの抵抗 × 決まった倍率」の
/// 足し算になる。倍率は気温と残量だけで決まるので、いちばん合う3つの抵抗は、連立方程式1つで
/// 出る。気温を変えた測定が3つあるから、寒さで変わる分と変わらない分を分けられる。
pub fn fit_cold(pulses: &[Pulse], shape: &Shape) -> Cold {
    let fall = ocv_falls_v();
    let rows: Vec<([f64; 3], f64)> =
        pulses.iter().flat_map(|p| cold_rows(p, shape, &fall)).collect();
    let [lead_ohm, acid_ohm, used_up_ohm] = least_squares(&rows);
    Cold { lead_ohm, acid_ohm, used_up_ohm }
}

/// 候補の中から、`cost` がいちばん小さいものを返す。
fn smallest(candidates: impl Iterator<Item = f64>, cost: impl Fn(f64) -> f64) -> f64 {
    candidates.min_by(|a, b| cost(*a).total_cmp(&cost(*b))).expect("候補が1つはある")
}

// ---------------------------------------------------------------- 係数の組

/// オーム抵抗のうち、25℃で液が受け持つ割合。[`fit_cold`] の結果を丸めた値。
pub const ACID_SHARE: f64 = 0.43;
/// 使うほど下がる分の係数 (Ω、25℃、15Ahの電池)。同上。
pub const USED_UP_OHM: f64 = 0.0034;

/// 始動用 12V 15Ah。200Aを3秒流すときの、気温 `temperature_c` での係数。
///
/// 求め方は [`fit_shape`] と [`fit_cold`]。書いた値と求めた値が食い違わないことは、
/// テスト `written_values_match_the_fit` で確かめている。
///
/// | 係数 | 前の既定値を容量で換算 | 実測から | 何から決めたか |
/// |---|---|---|---|
/// | 比重 満 / 空 | 1.265 / 1.100 | 1.331 / 1.075 | 25℃の、5分休んだ後の電圧 |
/// | オーム抵抗（25℃） | 18mΩ | 7.8mΩ | 下がり幅から、分極と使った分を引いた残り |
/// | そのうち液の割合 | （なし） | 0.43 | 25、5、−15℃の抵抗の違い |
/// | 使うほど下がる分 | 6mΩ（気温によらない） | 3.4mΩ（抵抗率の2乗） | 2〜11回目の下がり方の変化 |
/// | 速い分極 | 6mΩ、5秒 | 4.0mΩ、0.19秒 | 0.1秒から3秒までの下がり方 |
/// | 遅い分極 | 12mΩ、900秒 | 11mΩ、41秒 | 同上と、止めたあとの戻り |
/// | Peukert指数 | 1.20 | 1.0（効果なし） | 使った量と、充電で戻した量 |
///
/// - 「空」の比重は、残量35%までの直線を延ばした値。空の近くは測っていない。
/// - Peukert指数を1.0にしたのは、200Aで出した8.8Ahに対し、充電で戻した量が9.2Ahだったから。
///   1.20なら残量は3倍の速さで減り、戻す量も3倍ほど要るはず。
/// - 分極は200Aでの値で、電流に比例させている。ほかの電流で測っていないので、曲がり方は
///   このデータからは決まらない。
pub fn sli_15ah_crank(temperature_c: f64) -> CrankSet {
    let same = sli_15ah_same_rate(temperature_c).params;
    CrankSet {
        params: BatteryParams {
            resistance_base_ohm: 0.0078,
            cold: ColdLaw::AcidShare(ACID_SHARE),
            ..same
        },
        used_up_ohm: USED_UP_OHM,
    }
}

/// 比べる相手: 寒さで抵抗が増える傾き (1/℃)。[`fit_temperature`] の結果を丸めた値。
pub const TEMPERATURE_SLOPE_PER_C: f64 = 0.0134;

/// 比べる相手その1: 寒さで「一定の割合」ずつ増える式を、同じ測定に合わせた組。
///
/// 本体の前の式と同じ形で、傾きだけを合わせた。使うほど下がる分は入っていない。
pub fn sli_15ah_same_rate(temperature_c: f64) -> CrankSet {
    CrankSet {
        params: BatteryParams {
            capacity_ah: CAPACITY_AH,
            peukert_k: 1.0,
            specific_gravity_full: 1.331,
            specific_gravity_empty: 1.075,
            resistance_base_ohm: 0.0079,
            cold: ColdLaw::SameRate(TEMPERATURE_SLOPE_PER_C),
            // 200Aでしか測っていないので、その電流での値をそのまま掛ける
            polarization_knee_a: f64::INFINITY,
            polarization_fast_resistance_ohm: 0.0040,
            polarization_fast_tau_s: 0.19,
            polarization_resistance_ohm: 0.0108,
            relaxation_tau_s: 41.0,
            initial_soc: 1.0,
            temperature_c,
            // 充電効率は、このデータから決まらないので既定値のまま
            ..BatteryParams::automotive_12v()
        },
        used_up_ohm: 0.0,
    }
}

/// 比べる相手その2: [`sli_15ah_same_rate`] と同じ抵抗と分極で、傾きだけ直す前の本体の値（0.034）。
///
/// 気温の式だけを取り出して比べるためのもの。25℃では [`sli_15ah_same_rate`] と同じになる。
pub fn sli_15ah_before(temperature_c: f64) -> CrankSet {
    let CrankSet { params, used_up_ohm } = sli_15ah_same_rate(temperature_c);
    CrankSet { params: BatteryParams { cold: ColdLaw::SameRate(0.034), ..params }, used_up_ohm }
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

    /// 係数を決めるのに使っていない測定: 15℃と−5℃の2〜11回目と、どの気温でも12回目より後。
    fn unused() -> (Vec<Pulse>, Vec<Pulse>) {
        let later = pulses().into_iter().filter(|p| p.count >= 12).collect();
        ([near_full(15.0), near_full(-5.0)].concat(), later)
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
        let sag = |ohm: f64| {
            let params = BatteryParams { resistance_base_ohm: ohm, ..p.clone() };
            sag_v(&CrankSet { params, used_up_ohm: 0.0 }, 1.0)[9]
        };
        // 抵抗が0なら、残るのは3秒で使った分のOCVの下がりだけ
        assert!((0.0..0.01).contains(&sag(0.0)), "{}", sag(0.0));
        assert!(((sag(0.02) - sag(0.0)) / (sag(0.01) - sag(0.0)) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn written_values_match_the_fit() {
        let (p, w) = (pulses_for_fitting(), sli_15ah_same_rate(25.0).params);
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

        let (cold, w) = (fit_cold(&p, &shape), sli_15ah_crank(25.0));
        close(w.params.resistance_base_ohm, cold.lead_ohm + cold.acid_ohm);
        close(ACID_SHARE, cold.acid_share());
        close(w.used_up_ohm, cold.used_up_ohm);
    }

    #[test]
    fn fit_recovers_known_values_from_made_up_data() {
        // 答えの分かっている電池で波形を作り、同じ手順で元の値に戻れるか
        let mut made = pulses_for_fitting();
        for p in &mut made {
            let truth = sli_15ah_same_rate(p.temperature_c).params;
            let mut b = Battery::new(BatteryParams { initial_soc: p.soc(), ..truth });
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
        near(ohm, 0.0079);
        near(slope, TEMPERATURE_SLOPE_PER_C);
        near(shape.fast_ohm, 0.0040);
        near(shape.fast_tau_s, 0.19);
        near(shape.slow_ohm, 0.0108);
        near(shape.slow_tau_s, 41.0);
    }

    #[test]
    fn cold_fit_recovers_known_values_from_made_up_data() {
        // 分極は答えを渡し、3つの抵抗だけを当てさせる
        let truth = sli_15ah_crank(25.0);
        let p = &truth.params;
        let shape = Shape {
            fast_ohm: p.polarization_fast_resistance_ohm, fast_tau_s: p.polarization_fast_tau_s,
            slow_ohm: p.polarization_resistance_ohm, slow_tau_s: p.relaxation_tau_s,
        };
        let mut made = pulses_for_fitting();
        for one in &mut made { one.load_v = predict_v(&sli_15ah_crank(one.temperature_c), one); }
        let found = fit_cold(&made, &shape);
        let near = |found: f64, truth: f64| {
            assert!((found / truth - 1.0).abs() < 0.02, "求めた値 {found}、答え {truth}");
        };
        near(found.lead_ohm + found.acid_ohm, p.resistance_base_ohm);
        near(found.acid_share(), ACID_SHARE);
        near(found.used_up_ohm, USED_UP_OHM);
    }

    #[test]
    fn table_in_the_docs() {
        let mean = |f: &dyn Fn(&Pulse) -> f64, t: f64| {
            let p = near_full(t);
            p.iter().map(f).sum::<f64>() / p.len() as f64
        };
        for (t, measured, acid, same_rate, before) in [
            (25.0, 10.38, 10.37, 10.41, 10.41),
            (15.0, 10.36, 10.20, 10.15, 9.73),
            (5.0, 10.10, 9.95, 9.85, 8.78),
            (-5.0, 9.72, 9.52, 9.45, 7.41),
            (-15.0, 8.80, 8.89, 9.04, 5.55),
        ] {
            let near = |written: f64, v: f64| {
                assert!((written - v).abs() < 0.02, "{t}℃: 書いた値 {written}、計算 {v:.3}");
            };
            near(measured, mean(&|p| p.load_v[9], t));
            near(acid, mean(&|p| predict_v(&sli_15ah_crank(t), p)[9], t));
            near(same_rate, mean(&|p| predict_v(&sli_15ah_same_rate(t), p)[9], t));
            near(before, mean(&|p| predict_v(&sli_15ah_before(t), p)[9], t));
        }
        let (temps, late) = unused();
        let near = |written: f64, v: f64| {
            assert!((written - v).abs() < 0.01, "書いた値 {written}、計算 {v:.3}");
        };
        near(0.14, load_error_v(sli_15ah_crank, &temps));
        near(0.21, load_error_v(sli_15ah_same_rate, &temps));
        near(1.66, load_error_v(sli_15ah_before, &temps));
        near(0.14, load_error_v(sli_15ah_crank, &late));
        near(0.27, load_error_v(sli_15ah_same_rate, &late));
        near(0.88, load_error_v(sli_15ah_before, &late));
    }

    #[test]
    fn acid_law_beats_the_same_rate_on_everything_unused() {
        let (temps, late) = unused();
        for part in [temps, late] {
            let (acid, same_rate) =
                (load_error_v(sli_15ah_crank, &part), load_error_v(sli_15ah_same_rate, &part));
            assert!(acid < 0.7 * same_rate, "{acid} {same_rate}");
        }
        // いちばん使い切った最後の1回でも、大きく外れない（一定の割合では0.5V以上高く出る）
        for t in [25.0, 15.0, 5.0, -5.0, -15.0] {
            let last: Vec<Pulse> =
                pulses().into_iter().filter(|p| p.temperature_c == t).last().into_iter().collect();
            assert!(end_error_v(sli_15ah_crank, &last).abs() < 0.2, "{t}℃");
            assert!(end_error_v(sli_15ah_same_rate, &last) > 0.5, "{t}℃");
        }
    }

    #[test]
    fn closer_than_the_old_slope_on_unused_temperatures() {
        // 15℃と−5℃は、係数を決めるのに使っていない
        for t in [15.0, -5.0] {
            let p = near_full(t);
            let before = end_error_v(sli_15ah_before, &p).abs();
            let after = end_error_v(sli_15ah_crank, &p).abs();
            assert!(after < 0.25, "{t}℃: {after}");
            assert!(after < before / 3.0, "{t}℃: {before} → {after}");
        }
    }

    #[test]
    fn cold_hurts_less_than_the_old_formula_said() {
        // 係数を使わず、測った下がり幅だけで見る。気温の効きが強すぎることは、合わせ方によらない
        let sag = |t: f64| {
            let p = near_full(t);
            p.iter().map(|p| p.rest_v - p.load_v[9]).sum::<f64>() / p.len() as f64
        };
        let measured = sag(-15.0) / sag(25.0);
        assert!((1.45..1.60).contains(&measured), "{measured}");
        assert!(ColdLaw::SameRate(0.034).factor(-15.0) > 3.8);
    }

    #[test]
    fn known_gaps_remain() {
        // 合わない所を、合っているかのように直さないための記録
        for t in [15.0, 5.0, -5.0] {
            let middle = end_error_v(sli_15ah_crank, &near_full(t));
            assert!((-0.25..-0.1).contains(&middle), "{t}℃は、計算のほうが低い: {middle}");
        }
        let cold = end_error_v(sli_15ah_crank, &near_full(-15.0));
        assert!((0.0..0.15).contains(&cold), "−15℃は、計算のほうが高い: {cold}");

        // 止めて5秒後に残っている分極は、実測の7割に届かない
        let warm = near_full(25.0);
        let left = warm.iter().map(|p| p.rest_v - p.after_v[2]).sum::<f64>() / 10.0;
        let mut b = Battery::new(sli_15ah_crank(25.0).params);
        b.step(CURRENT_A, LOAD_S);
        b.step(0.0, 5.0);
        assert!(b.polarization_v() < 0.7 * left, "{} {left}", b.polarization_v());
    }

    #[test]
    fn better_than_the_scaled_defaults_everywhere() {
        let scaled = |t: f64| CrankSet {
            params: BatteryParams {
                temperature_c: t, peukert_k: 1.0, ..automotive_scaled_to(CAPACITY_AH)
            },
            used_up_ohm: 0.0,
        };
        for t in [25.0, 15.0, 5.0, -5.0, -15.0] {
            let p = near_full(t);
            assert!(load_error_v(sli_15ah_crank, &p) < load_error_v(scaled, &p) / 5.0, "{t}℃");
        }
    }
}
