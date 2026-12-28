//! 公開された実測データに合わせた係数の組と、実測との突き合わせ。
//!
//! 本体の既定値 [`BatteryParams::automotive_12v`] は、典型的な値を置いたもの。ここには、
//! 出典のある測定から求めた係数を**別の組として**置く。
//!
//! | 係数の組 | 電池 | 合う範囲 |
//! |---|---|---|
//! | [`vrla_17ah`] | 密閉型 17Ah（太陽光の家庭用） | 0.5〜1.5Aの放電と、そのあとの休止。2A以上は低めに出る |
//! | [`agm_92ah`] | 車載AGM 92Ah | 5〜100Aを10秒まで。残量50〜80% |
//! | [`crank::sli_15ah_crank`] | 始動用 15Ah | 200Aを3秒。25〜−15℃ |
//!
//! ## 分極は、電流ほどには増えない
//!
//! 前の本体の式は、分極を「電流×抵抗」としていた。92Ahの表では、電流を5Aから100Aへ20倍に
//! しても、分極の電圧は6.8倍にしかならない（テスト `polarization_does_not_grow_like_the_current`）。そこで、伸びが鈍る式
//! （[`BatteryParams::settled_polarization_v`]）に替えた。鈍り始める電流は、表の5Aと100A
//! だけから決めた。間の10、25、50Aと、別の電池（17Ah）は確かめに使った。
//!
//! | 使っていない測定 | 比例の式 | 伸びが鈍る式 |
//! |---|---|---|
//! | 92Ah、10・25・50Aの下がり幅（残量の違う4行の平均） | 38・30・18%小さい | 2・4・4%小さい |
//! | 17Ah、3.0Aの放電（ずれのRMS） | 261mV | 164mV |
//! | 17Ah、2.5Aの放電 | 211mV | 151mV |
//! | 17Ah、2.0Aの放電 | 122mV | 91mV |
//! | 17Ah、1.5A以下の放電 | 27〜70mV | 27〜68mV |
//!
//! 鈍り始める電流を容量に比例させて（1Ahあたり0.125A）、92Ahから17Ahへ移しても、3Aのずれは
//! 4割近く減った。残りは別の原因（下の節）と思われる。表の値はテスト
//! `bent_polarization_helps_on_everything_unused` で確かめている。
//!
//! ## 既定値のほうも、測定に近づいたか
//!
//! 既定の45Ahの分極は、大きさを始動の150Aで決めてあり（[`BatteryParams::automotive_12v`]）、
//! 下の2つの電池には合わせていない。容量で換算して比べると、形を直しただけで近づいた。
//!
//! | 測定 | 測定の値 | 直す前の既定値 | いまの既定値 |
//! |---|---|---|---|
//! | 92Ah、5Aを10秒流したときの下がり幅 | 54mV | 22mV | 46mV |
//! | 92Ah、25A | 233mV | 110mV | 190mV |
//! | 92Ah、100A | 650mV | 441mV | 546mV |
//! | 17Ah、0.85Aを1時間流して止め、10秒後から2時間で戻る電圧 | 130mV | 9mV | 62mV |
//!
//! まだ小さめに出る。値はテスト `defaults_got_closer_without_being_fitted` で確かめている。
//!
//! ## まだ足りないところ
//!
//! 係数を動かしても残るずれは、式の形から来ている。寒さの効きすぎと、分極が電流に比例する
//! ことは直した（[`crank`] と上の節）。
//!
//! - オーム抵抗が残量の2乗で増える。残量50%で1.38倍になるが、実測は2種とも1.1倍以下で、
//!   増えるのは空に近づいてから（`data/` の `ohmic_mohm` と `r_s_mohm`）。
//! - OCVが直線。実測は少しS字で、空の手前で急に落ちる。直線とのずれは最大0.12V。
//! - Peukertの補正が残量そのものを余計に減らす。0.5〜3Aでは、そのような減り方は見えない。
//!
//! ## このデータから決まらない係数
//!
//! 次の係数は、使ったデータに手がかりがない。既定値のまま残してあり、実測に基づかない。
//!
//! - 充電効率、自己放電、サルフェーション、成層化
//! - [`agm_92ah`] のOCV、Peukert指数、分の単位の分極
//!
//! ## 読む順番
//!
//! [`Sample`] と [`parse`]（データの形）→ [`replay`]（実測の電流を流し直す）→
//! [`rms_error_v`]（ずれの測り方）→ [`fit_ocv`]・[`fit_polarization`]（係数の求め方）→ 係数の組。
//! 始動の大電流は、続けて [`crank`] を読む。動かすのは `cargo run --example measured`。
//! 残る外れが、条件の分からなさのせいか、式のせいかは [`spread`] で調べる。
//! 結果の図は公開ページの `measured.html` と `spread.html` にあり、その数字は [`page`] が作る。

use crate::cell::{Battery, BatteryParams};

pub mod crank;
pub mod page;
pub mod rated;
pub mod spread;

/// 実測データの本文。出典と間引き方は `data/README.md`。始動の分は [`crank::PULSES`]。
pub mod data {
    /// 電池2のGITT（0.85Aで1時間放電、2時間休止の繰り返し）。係数を合わせるのに使う。
    pub const GITT_BATTERY2: &str = include_str!("../data/bboxx-17ah/gitt_battery2.csv");
    /// 電池1のGITT。確かめ用。
    pub const GITT_BATTERY1: &str = include_str!("../data/bboxx-17ah/gitt_battery1.csv");
    /// 休止2時間後の電圧と、オーム抵抗。
    pub const GITT_REST: &str = include_str!("../data/bboxx-17ah/gitt_rest.csv");
    /// 定電流の放電7回。確かめ用。
    pub const CONSTANT_CURRENT: &str = include_str!("../data/bboxx-17ah/constant_current.csv");
    /// 車載AGM 92Ahの抵抗の表（論文の付録）。
    pub const EPA_DISCHARGE: &str = include_str!("../data/epa-agm-92ah/discharge_pulse.csv");
}

// ---------------------------------------------------------------- データの形

/// 実測の1行。
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// 始めてからの時間 (秒)。
    pub t_s: f64,
    /// **前の行からこの行まで**に流れた電流 (A、放電が正)。
    pub current_a: f64,
    /// この時刻の端子電圧 (V)。
    pub voltage_v: f64,
}

/// CSVを数の表にする。1行目は見出しなので飛ばす。
///
/// 数でないものが混ざっていたら、黙って捨てずに止める。データは同梱なので、
/// 止まるのは書き写しを間違えたときだけ。
pub fn table(csv: &str) -> Vec<Vec<f64>> {
    csv.lines()
        .skip(1)
        .map(|line| line.split(',').map(|x| x.parse().expect("CSVの数")).collect())
        .collect()
}

/// `t_s,current_a,voltage_v` の表を読む。
pub fn parse(csv: &str) -> Vec<Sample> {
    table(csv).iter().map(|r| Sample { t_s: r[0], current_a: r[1], voltage_v: r[2] }).collect()
}

/// 定電流の放電を、1回ごとに分けて読む。先頭の列が何回目かを表す。
pub fn constant_current_runs() -> Vec<Vec<Sample>> {
    let rows = table(data::CONSTANT_CURRENT);
    (1..=7)
        .map(|run| {
            rows.iter()
                .filter(|r| r[0] == run as f64)
                .map(|r| Sample { t_s: r[1], current_a: r[2], voltage_v: r[3] })
                .collect()
        })
        .collect()
}

// ---------------------------------------------------------------- 突き合わせ

/// 実測と同じ電流を [`Battery`] に流し、各行の時刻の端子電圧を返す。
///
/// 本体の式をそのまま使う。行の間は電流が一定とみなすので、間隔が5分あいても
/// 分極とSOCは厳密解で進み、刻みの粗さによるずれは出ない。
pub fn replay(params: &BatteryParams, initial_soc: f64, samples: &[Sample]) -> Vec<f64> {
    let mut b = Battery::new(BatteryParams { initial_soc, ..params.clone() });
    let mut t = samples.first().map_or(0.0, |s| s.t_s);
    samples
        .iter()
        .map(|s| {
            b.step(s.current_a, s.t_s - t);
            t = s.t_s;
            b.terminal_voltage_v(s.current_a)
        })
        .collect()
}

/// 各行までに出た電気の量 (Ah)。
pub fn discharged_ah(samples: &[Sample]) -> Vec<f64> {
    let (mut ah, mut t) = (0.0, samples.first().map_or(0.0, |s| s.t_s));
    samples
        .iter()
        .map(|s| {
            ah += s.current_a * (s.t_s - t) / 3600.0;
            t = s.t_s;
            ah
        })
        .collect()
}

/// 出た電気の量が、全体の `share`（0〜1）になるまでの行。
///
/// 放電の終わり際は電圧が急に落ち、直線のOCVでは追えない。そこだけでずれが大きくなって
/// 途中の良し悪しが見えなくなるので、分けて測るのに使う。
pub fn first_part(samples: &[Sample], share: f64) -> &[Sample] {
    let ah = discharged_ah(samples);
    let limit = share * ah.last().copied().unwrap_or(0.0);
    &samples[..ah.partition_point(|x| *x <= limit)]
}

/// 計算と実測のずれ (V)。二乗して平均し、平方根をとったもの（RMS）。
///
/// 行の間隔で重みをつける。重みがないと、電流を切り替えた直後の、間隔の短い行ばかりが
/// 効いてしまう。`from_s` より前の行は数えない。
pub fn rms_error_v(calculated: &[f64], samples: &[Sample], from_s: f64) -> f64 {
    let (mut sum, mut weight) = (0.0, 0.0);
    for i in 1..samples.len() {
        let s = samples[i];
        if s.t_s < from_s { continue; }
        let dt = s.t_s - samples[i - 1].t_s;
        sum += dt * (calculated[i] - s.voltage_v).powi(2);
        weight += dt;
    }
    (sum / weight).sqrt()
}

/// 放電を始めたときの残量を、最初の `until_s` 秒だけから推定する。
///
/// 定電流の放電は、始めの残量が記録されていない。終わりまで見て決めると、合っているように
/// 見えてしまう。最初だけで決めれば、残りは本当の予測になる。
pub fn initial_soc_from_start(params: &BatteryParams, samples: &[Sample], until_s: f64) -> f64 {
    let head: Vec<Sample> = samples.iter().copied().filter(|s| s.t_s <= until_s).collect();
    let error = |soc: f64| rms_error_v(&replay(params, soc, &head), &head, 0.0);
    // 70%から100%まで0.5%刻みで、いちばん合うものを選ぶ
    (0..=60)
        .map(|i| 0.70 + 0.005 * i as f64)
        .min_by(|a, b| error(*a).total_cmp(&error(*b)))
        .unwrap()
}

/// 直す前の既定値を、容量が `capacity_ah` の電池に換算したもの。比べる相手。
pub fn automotive_scaled_to(capacity_ah: f64) -> BatteryParams {
    scaled_to(BatteryParams::automotive_12v_before(), capacity_ah)
}

/// 係数の組 `p` を、容量が `capacity_ah` の電池に換算したもの。
///
/// 容量が半分なら極板の面積も半分、抵抗は2倍、と考えた目安。同じ容量でも、始動用は
/// 極板を薄く多くして抵抗を下げるので、つくりの違う電池では当てはまらない。
pub fn scaled_to(p: BatteryParams, capacity_ah: f64) -> BatteryParams {
    let k = p.capacity_ah / capacity_ah;
    BatteryParams {
        capacity_ah,
        // 極板が半分なら、同じ電流でも1か所の忙しさは2倍。だから、鈍り始める電流は半分になる
        polarization_knee_a: p.polarization_knee_a / k,
        resistance_base_ohm: p.resistance_base_ohm * k,
        polarization_fast_resistance_ohm: p.polarization_fast_resistance_ohm * k,
        polarization_resistance_ohm: p.polarization_resistance_ohm * k,
        ..p
    }
}

// ---------------------------------------------------------------- 係数の求め方

/// 電池2が空になるまでに出した電気の量 (Ah)。0.85Aで、途中に休止をはさんだ値。
///
/// 定格の17Ahより多い。電流が小さく、休みもはさんだためと思われる。
pub const VRLA_CAPACITY_AH: f64 = 22.05;

/// オーム抵抗の土台 (Ω) を、残量ごとの測定から求める。
///
/// 本体の式は `R = 土台 × (1 + 1.5(1−残量)²)`。右の括弧を `f` とすると、測った `R` との
/// ずれの二乗を最小にする土台は `Σ f·R / Σ f²`。
pub fn fit_ohmic(rows: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (mut fr, mut ff) = (0.0, 0.0);
    for (soc, ohm) in rows {
        let f = 1.0 + 1.5 * (1.0 - soc).powi(2);
        fr += f * ohm;
        ff += f * f;
    }
    fr / ff
}

/// OCVの両端の比重 `(満充電, 空)` を、休止後の電圧から求める。
///
/// 2時間休んだあとの電圧をOCVとみなす。本体の式は残量 `s` の直線なので、横に残量、縦に
/// セルあたりの電圧（から0.845を引いたもの）をとり、直線を1本引けば両端が決まる。
///
/// 出てくる「比重」は、電圧から逆算した**見かけの値**。液を測ったものではない。
pub fn fit_ocv(rows: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    let points: Vec<(f64, f64)> = rows.map(|(soc, volt)| (soc, volt / 6.0 - 0.845)).collect();
    let (slope, at_zero) = line(&points);
    (at_zero + slope, at_zero)
}

/// 「係数 × 決まった倍率」の足し算が、測った値にいちばん近くなる係数を求める。
///
/// 1行は `(倍率の並び, 測った値)`。ずれの二乗の合計は、係数の2次式になる。いちばん低い所では
/// どの係数で微分しても0なので、係数の数だけの連立1次方程式になる。それを、上の行から順に
/// 文字を1つずつ消して解く（ガウスの消去法）。係数を2つか3つまとめて決めるときに使う。
fn least_squares<const N: usize>(rows: &[([f64; N], f64)]) -> [f64; N] {
    // m が「倍率どうしの積の合計」、right が「倍率と測った値の積の合計」
    let mut m = [[0.0; N]; N];
    let mut right = [0.0; N];
    for (x, y) in rows {
        for i in 0..N {
            for j in 0..N { m[i][j] += x[i] * x[j]; }
            right[i] += x[i] * y;
        }
    }
    // 掃き出し: i番目の文字を、ほかの全部の行から消す
    for i in 0..N {
        for k in 0..N {
            if k == i { continue; }
            let times = m[k][i] / m[i][i];
            for j in 0..N { m[k][j] -= times * m[i][j]; }
            right[k] -= times * right[i];
        }
    }
    std::array::from_fn(|i| right[i] / m[i][i])
}

/// 点の並びに、ずれの二乗が最小になる直線を引く。返すのは傾きと、横が0のときの高さ。
fn line(points: &[(f64, f64)]) -> (f64, f64) {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    (sxy / sxx, my - sxy / sxx * mx)
}

/// 分極の抵抗と、遅い成分の時定数を、放電を止めたあとの電圧の戻りから求める。
///
/// `known` には、先に求めたOCV・オーム抵抗・容量と、分極の伸びが鈍り始める電流を入れておく。
/// 満充電から始まるデータを渡す。
///
/// ## 考え方
///
/// 休んでいる間は残量が変わらないので、OCVも変わらない。だから、止めたあとに戻る電圧は
/// 分極が消えていくぶんだけになる。戻り方は二段に分かれていて、記録は10秒ごと。
///
/// ```text
/// 止める直前 ──(オーム損)── 10秒後 ─────────────── 2時間後
///            └ 速い分極 ┘         └ 遅い分極（指数で消える）┘
/// ```
///
/// - 速い成分: 最初の10秒で戻るぶんから、オーム損を引く。時定数は10秒より短いとしか
///   分からないので、既定値（5秒）のまま。
/// - 遅い成分: 10秒後から2時間後まで。時定数を仮に決めれば、抵抗は「実測に何倍すれば
///   いちばん合うか」の計算1回で出る。だから、探すのは時定数1つでよい。
pub fn fit_polarization(known: &BatteryParams, samples: &[Sample]) -> BatteryParams {
    // 速い成分: 止める直前と10秒後の電圧の差の平均
    let still = BatteryParams {
        polarization_fast_resistance_ohm: 0.0, polarization_resistance_ohm: 0.0, ..known.clone()
    };
    // 分極のない電池に同じ電流を流すと「OCV − I·R」。行が替わるときの差は、ほぼオーム損
    let without = replay(&still, 1.0, samples);
    let jumps: Vec<f64> = (1..samples.len())
        .filter(|&i| samples[i].current_a == 0.0 && samples[i - 1].current_a > 0.0)
        .map(|i| {
            let measured = samples[i].voltage_v - samples[i - 1].voltage_v;
            // 抵抗が1Ωだったときの分極で割れば、抵抗になる
            (measured - (without[i] - without[i - 1])) / one_ohm(known, samples[i - 1].current_a)
        })
        .collect();
    let fast = jumps.iter().sum::<f64>() / jumps.len() as f64;

    // 遅い成分: 100秒から1時間強まで、3%刻みの倍率で時定数を試す
    let (slow, tau) = (0..=120)
        .map(|i| 100.0 * 1.03_f64.powi(i))
        .map(|tau| (slow_resistance(known, samples, tau), tau))
        .min_by(|a, b| a.0.1.total_cmp(&b.0.1))
        .map(|((ohm, _), tau)| (ohm, tau))
        .unwrap();
    BatteryParams {
        polarization_fast_resistance_ohm: fast,
        polarization_resistance_ohm: slow,
        relaxation_tau_s: tau,
        ..known.clone()
    }
}

/// 抵抗が1Ωだったら、分極が落ち着く電圧 (V)。比例の式なら、電流と同じ数になる。
fn one_ohm(params: &BatteryParams, current_a: f64) -> f64 {
    params.settled_polarization_v(current_a, 1.0)
}

/// 遅い成分の時定数を決めたときの、いちばん合う抵抗 (Ω) と、残ったずれの二乗の合計。
fn slow_resistance(known: &BatteryParams, samples: &[Sample], tau: f64) -> (f64, f64) {
    // u は「抵抗が1Ωだったら」の分極電圧。放電中は落ち着く電圧へ近づき、休止中は0へ近づく
    let (mut u, mut t) = (0.0_f64, samples[0].t_s);
    let all: Vec<f64> = samples
        .iter()
        .map(|s| {
            let settled = one_ohm(known, s.current_a);
            u = settled + (u - settled) * (-(s.t_s - t) / tau).exp();
            t = s.t_s;
            u
        })
        .collect();
    // 休止ごとに、終わり（2時間後）を基準にした差をとる。OCVはここで引き算されて消える
    let mut rows: Vec<(f64, f64)> = Vec::new();
    for (i, s) in samples.iter().enumerate() {
        if s.current_a > 0.0 { continue; }
        let end = (i..samples.len()).take_while(|&k| samples[k].current_a == 0.0).last().unwrap();
        rows.push((all[i] - all[end], samples[end].voltage_v - s.voltage_v));
    }
    let xy: f64 = rows.iter().map(|(x, y)| x * y).sum();
    let xx: f64 = rows.iter().map(|(x, _)| x * x).sum();
    let ohm = xy / xx;
    (ohm, rows.iter().map(|(x, y)| (ohm * x - y).powi(2)).sum())
}

/// Peukert指数を、電流の違う放電の「電圧の下がる速さ」から求める。
///
/// 本体の式では、電流 `I` で放電すると残量が `I^(k−1)` 倍の速さで減る。だから、電圧が
/// 12.3Vから11.6Vへ下がるまでに出た電気の量は `I^−(k−1)` に比例する。両方の対数をとると
/// 直線になり、その傾きが `−(k−1)`。始めの残量が違っていても影響を受けない。
pub fn peukert_from_runs(runs: &[Vec<Sample>]) -> f64 {
    let points: Vec<(f64, f64)> = runs
        .iter()
        .map(|run| {
            let ah = ah_until(run, 11.6) - ah_until(run, 12.3);
            (mean_current_a(run).ln(), ah.ln())
        })
        .collect();
    1.0 - line(&points).0
}

/// 放電の平均の電流 (A)。
pub fn mean_current_a(run: &[Sample]) -> f64 {
    let (first, last) = (run[0], run[run.len() - 1]);
    discharged_ah(run)[run.len() - 1] * 3600.0 / (last.t_s - first.t_s)
}

/// 電圧が `volt` を下回るまでに出た電気の量 (Ah)。行の間は直線でつなぐ。
fn ah_until(run: &[Sample], volt: f64) -> f64 {
    let ah = discharged_ah(run);
    // 放電の始めは電圧が一度へこんで戻るので、最初の30分は見ない
    let i = (1..run.len())
        .find(|&i| run[i].voltage_v < volt && run[i - 1].t_s >= 1800.0)
        .expect("放電の終わりまでに下回るはず");
    let part = (run[i - 1].voltage_v - volt) / (run[i - 1].voltage_v - run[i].voltage_v);
    ah[i - 1] + (ah[i] - ah[i - 1]) * part.clamp(0.0, 1.0)
}

// ---------------------------------------------------------------- 係数の組

/// 容量1Ahあたりの、分極の伸びが鈍り始める電流 (A)。[`fitted_knee_per_ah`] を丸めた値。
///
/// 45Ahなら約5.6A、92Ahなら約11.5A。どの電池でも容量に比例する、というのは仮定。
pub const KNEE_PER_AH: f64 = 0.125;

/// 鈍り始める電流を、車載AGMの表の、5Aと100Aの行だけから求める。
///
/// 伸びが鈍る式では、2つの電流での分極の比が `asinh(100/k) / asinh(5/k)` になり、抵抗は
/// 割り算で消える。だから、比が合う `k` を探すだけでよい。間の10、25、50Aは確かめに残す。
pub fn fitted_knee_per_ah() -> f64 {
    let volt = |amps: f64| mean_polarization_v(amps);
    let measured = volt(100.0) / volt(5.0);
    let error = |k: f64| ((100.0 / k).asinh() / (5.0 / k).asinh() - measured).abs();
    // 1Aから100A強まで、0.5%刻みの倍率で試す
    let knee = (0..1000)
        .map(|i| 1.005_f64.powi(i))
        .min_by(|a, b| error(*a).total_cmp(&error(*b)))
        .unwrap();
    knee / 92.0
}

/// 車載AGMの表の、分極が落ち着く電圧 (V)。残量の違う4行の平均。
fn mean_polarization_v(current_a: f64) -> f64 {
    let rows: Vec<PulseRow> =
        pulse_rows().into_iter().filter(|r| r.current_a == current_a).collect();
    rows.iter().map(|r| current_a * (r.short_ohm + r.long_ohm)).sum::<f64>() / rows.len() as f64
}

/// 密閉型（VRLA）12V 17Ah。小さい電流の放電と、そのあとの休止に合わせた係数。
///
/// 求め方は [`fitted_vrla_17ah`]。ここには、その結果を丸めて書いた。2つが食い違わないことは
/// テスト `written_values_match_the_fit` で確かめている。
///
/// | 係数 | 前の既定値を容量で換算 | 実測から | 何から決めたか |
/// |---|---|---|---|
/// | 比重 満 / 空 | 1.265 / 1.100 | 1.340 / 1.046 | 休止2時間後の電圧 |
/// | オーム抵抗 | 12.2mΩ | 11.0mΩ | インピーダンス測定 |
/// | 分極が鈍り始める電流 | （なし） | 2.1A | 92Ahの表から、容量で換算 |
/// | 速い分極 | 4.1mΩ | 90mΩ | 止めて10秒で戻る電圧 |
/// | 遅い分極 | 8.2mΩ | 107mΩ | 10秒後から2時間後までの戻り |
/// | 遅い分極の時定数 | 900秒 | 970秒 | 同上 |
/// | Peukert指数 | 1.20 | 1.0（効果なし） | 0.5〜3Aの放電7回の傾き |
///
/// 鈍り始める電流だけは、別の電池（車載AGM 92Ah）から持ってきた。この電池の放電は、
/// 確かめに残しておくため。
pub fn vrla_17ah() -> BatteryParams {
    BatteryParams {
        polarization_knee_a: KNEE_PER_AH * 17.0,
        polarization_fast_resistance_ohm: 0.090,
        polarization_resistance_ohm: 0.107,
        ..vrla_17ah_proportional()
    }
}

/// 比べる相手: 分極が電流に比例する、前の式で合わせた組。
///
/// 分極の抵抗が既定値の20倍も大きいのは、前の既定値が150Aの始動を思い描いた値で、こちらは
/// 1A前後の値だから。比例の式では、この2つを1組で表せなかった（150Aを流し続けると、分極だけで
/// 28Vになってしまう）。
pub fn vrla_17ah_proportional() -> BatteryParams {
    BatteryParams {
        capacity_ah: VRLA_CAPACITY_AH,
        peukert_k: 1.0,
        specific_gravity_full: 1.340,
        specific_gravity_empty: 1.046,
        resistance_base_ohm: 0.011,
        polarization_knee_a: f64::INFINITY,
        polarization_fast_resistance_ohm: 0.087,
        polarization_resistance_ohm: 0.104,
        relaxation_tau_s: 970.0,
        initial_soc: 1.0,
        // 速い分極の時定数、充電効率、気温は、このデータから決まらないので既定値のまま
        ..BatteryParams::automotive_12v()
    }
}

/// [`vrla_17ah`] の値を、電池2のデータから計算し直す。電池1と定電流の放電は使わない
/// （Peukert指数だけは、電流を変えた放電が要るので定電流のほうから決めた）。
///
/// `knee_a` は、分極の伸びが鈍り始める電流。`f64::INFINITY` なら、比例の式の組になる。
pub fn fitted_vrla_17ah(knee_a: f64) -> BatteryParams {
    // 電池2の行だけを (残量, 休止後の電圧, オーム抵抗) にする
    let rest: Vec<(f64, f64, f64)> = table(data::GITT_REST)
        .iter()
        .filter(|r| r[0] == 2.0)
        .map(|r| (1.0 - r[1] / VRLA_CAPACITY_AH, r[3], r[4] / 1000.0))
        .collect();
    let (full, empty) = fit_ocv(rest.iter().map(|r| (r.0, r.1)));
    let known = BatteryParams {
        capacity_ah: VRLA_CAPACITY_AH,
        peukert_k: 1.0,
        specific_gravity_full: full,
        specific_gravity_empty: empty,
        resistance_base_ohm: fit_ohmic(rest.iter().map(|r| (r.0, r.2))),
        polarization_knee_a: knee_a,
        initial_soc: 1.0,
        ..BatteryParams::automotive_12v()
    };
    fit_polarization(&known, &parse(data::GITT_BATTERY2))
}

/// 車載AGM 12V 92Ah。5〜100Aを10秒まで流すときの係数。
///
/// 求め方は [`fitted_agm_92ah`]。論文の付録の表の、5Aと100Aの行を、本体の式に当てはめた。
///
/// - OCVは表にないので既定値のまま。電圧の**下がり幅**だけを見ること。
/// - 遅い分極は時定数が約8秒。10秒のパルスから出した値で、既定値の900秒とは別の現象。
///   止めてから数十分の戻りは計算できない。
/// - 表では、短い側の時定数が、電流が大きいほど短い（5Aで3.2秒、100Aで1.1秒）。ここでは
///   2つの平均にした。だから、流し始めの1〜2秒の形は合わない。
pub fn agm_92ah() -> BatteryParams {
    BatteryParams {
        capacity_ah: 92.0,
        resistance_base_ohm: 0.0036,
        polarization_knee_a: KNEE_PER_AH * 92.0,
        polarization_fast_resistance_ohm: 0.0044,
        polarization_fast_tau_s: 2.2,
        polarization_resistance_ohm: 0.0031,
        relaxation_tau_s: 7.8,
        ..BatteryParams::automotive_12v()
    }
}

/// [`agm_92ah`] の値を、論文の表から計算し直す。
pub fn fitted_agm_92ah() -> BatteryParams {
    let bent = BatteryParams {
        polarization_knee_a: KNEE_PER_AH * 92.0, ..BatteryParams::automotive_12v()
    };
    let rows: Vec<PulseRow> =
        pulse_rows().into_iter().filter(|r| [5.0, 100.0].contains(&r.current_a)).collect();
    let mean = |f: &dyn Fn(&PulseRow) -> f64| rows.iter().map(f).sum::<f64>() / rows.len() as f64;
    // 表の抵抗は「その電流での値」。電流を掛けて電圧に戻し、鈍る式の抵抗に直す
    let small = |r: &PulseRow, ohm: f64| ohm * r.current_a / one_ohm(&bent, r.current_a);
    BatteryParams {
        capacity_ah: 92.0,
        resistance_base_ohm: fit_ohmic(rows.iter().map(|r| (r.soc, r.ohmic_ohm))),
        polarization_fast_resistance_ohm: mean(&|r| small(r, r.short_ohm)),
        polarization_fast_tau_s: mean(&|r| r.short_tau_s),
        polarization_resistance_ohm: mean(&|r| small(r, r.long_ohm)),
        relaxation_tau_s: mean(&|r| r.long_tau_s),
        ..bent
    }
}

/// 比べる相手: 分極が電流に比例する、前の式で合わせた組。100Aの4行だけに合わせた。
pub fn agm_92ah_proportional() -> BatteryParams {
    BatteryParams {
        capacity_ah: 92.0,
        resistance_base_ohm: 0.0036,
        polarization_knee_a: f64::INFINITY,
        polarization_fast_resistance_ohm: 0.0015,
        polarization_fast_tau_s: 1.1,
        polarization_resistance_ohm: 0.0010,
        relaxation_tau_s: 8.9,
        ..BatteryParams::automotive_12v()
    }
}

/// [`agm_92ah_proportional`] の値を、論文の表から計算し直す。
pub fn fitted_agm_92ah_proportional() -> BatteryParams {
    let rows: Vec<PulseRow> = pulse_rows().into_iter().filter(|r| r.current_a == 100.0).collect();
    let mean = |f: fn(&PulseRow) -> f64| rows.iter().map(f).sum::<f64>() / rows.len() as f64;
    BatteryParams {
        capacity_ah: 92.0,
        resistance_base_ohm: fit_ohmic(rows.iter().map(|r| (r.soc, r.ohmic_ohm))),
        polarization_knee_a: f64::INFINITY,
        polarization_fast_resistance_ohm: mean(|r| r.short_ohm),
        polarization_fast_tau_s: mean(|r| r.short_tau_s),
        polarization_resistance_ohm: mean(|r| r.long_ohm),
        relaxation_tau_s: mean(|r| r.long_tau_s),
        ..BatteryParams::automotive_12v()
    }
}

/// 論文の表の1行（放電側）。
#[derive(Debug, Clone, Copy)]
pub struct PulseRow {
    /// パルスの電流 (A)。
    pub current_a: f64,
    /// 残量（0〜1）。
    pub soc: f64,
    /// オーム抵抗 (Ω)。
    pub ohmic_ohm: f64,
    /// 短い側の分極の抵抗 (Ω)。
    pub short_ohm: f64,
    /// 長い側の分極の抵抗 (Ω)。
    pub long_ohm: f64,
    /// 短い側の時定数 (秒)。抵抗×容量。
    pub short_tau_s: f64,
    /// 長い側の時定数 (秒)。
    pub long_tau_s: f64,
}

impl PulseRow {
    /// `seconds` 秒流したときの電圧の下がり幅 (V)。
    pub fn drop_v(&self, seconds: f64) -> f64 {
        let grown = |ohm: f64, tau: f64| ohm * (1.0 - (-seconds / tau).exp());
        self.current_a
            * (self.ohmic_ohm
                + grown(self.short_ohm, self.short_tau_s)
                + grown(self.long_ohm, self.long_tau_s))
    }
}

/// 論文の表を読む。mΩはΩに直す。
pub fn pulse_rows() -> Vec<PulseRow> {
    table(data::EPA_DISCHARGE)
        .iter()
        .map(|r| {
            let (short_ohm, long_ohm) = (r[3] / 1000.0, r[4] / 1000.0);
            PulseRow {
                current_a: r[0],
                soc: r[1] / 100.0,
                ohmic_ohm: r[2] / 1000.0,
                short_ohm,
                long_ohm,
                short_tau_s: short_ohm * r[5],
                long_tau_s: long_ohm * r[6],
            }
        })
        .collect()
}

/// 係数の組 `params` で、残量 `soc` から `current_a` を `seconds` 秒流したときの下がり幅 (V)。
pub fn pulse_drop_v(params: &BatteryParams, soc: f64, current_a: f64, seconds: f64) -> f64 {
    let mut b = Battery::new(BatteryParams { initial_soc: soc, ..params.clone() });
    b.step(current_a, seconds);
    // 流したあとのOCVから測る。残量が減ってOCVが下がったぶんは、下がり幅に数えない
    b.ocv_v() - b.terminal_voltage_v(current_a)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 全体のずれ (V)。満充電から始まるGITT用。
    fn gitt_error(params: &BatteryParams, csv: &str) -> f64 {
        let samples = parse(csv);
        rms_error_v(&replay(params, 1.0, &samples), &samples, 0.0)
    }

    /// 最初の2時間で始めの残量を決め、そのあと9割を出し終わるまでを予測したときのずれ (V)。
    fn run_error(params: &BatteryParams, run: &[Sample]) -> f64 {
        let soc = initial_soc_from_start(params, run, 7200.0);
        let part = first_part(run, 0.9);
        rms_error_v(&replay(params, soc, part), part, 7200.0)
    }

    fn close(written: f64, fitted: f64) {
        assert!((written / fitted - 1.0).abs() < 0.03, "書いた値 {written}、求めた値 {fitted}");
    }

    #[test]
    fn data_is_in_time_order_and_adds_up() {
        for csv in [data::GITT_BATTERY1, data::GITT_BATTERY2] {
            assert!(parse(csv).windows(2).all(|w| w[1].t_s > w[0].t_s));
        }
        assert_eq!(constant_current_runs().len(), 7);
        assert_eq!(pulse_rows().len(), 20);
        // 間引いても、流れた電気の量は元のデータと同じ
        let ah = discharged_ah(&parse(data::GITT_BATTERY2));
        assert!((ah[ah.len() - 1] - VRLA_CAPACITY_AH).abs() < 0.01);
    }

    #[test]
    fn written_values_match_the_fit() {
        for (w, f) in [
            (vrla_17ah(), fitted_vrla_17ah(KNEE_PER_AH * 17.0)),
            (vrla_17ah_proportional(), fitted_vrla_17ah(f64::INFINITY)),
            (agm_92ah(), fitted_agm_92ah()),
            (agm_92ah_proportional(), fitted_agm_92ah_proportional()),
        ] {
            close(w.specific_gravity_full, f.specific_gravity_full);
            close(w.specific_gravity_empty, f.specific_gravity_empty);
            close(w.resistance_base_ohm, f.resistance_base_ohm);
            close(w.polarization_fast_resistance_ohm, f.polarization_fast_resistance_ohm);
            close(w.polarization_fast_tau_s, f.polarization_fast_tau_s);
            close(w.polarization_resistance_ohm, f.polarization_resistance_ohm);
            close(w.relaxation_tau_s, f.relaxation_tau_s);
        }
        close(KNEE_PER_AH, fitted_knee_per_ah());
    }

    #[test]
    fn fit_recovers_known_values_from_made_up_data() {
        // 答えの分かっている電池で波形を作り、同じ手順で元の値に戻れるか
        let truth = vrla_17ah();
        let mut samples = parse(data::GITT_BATTERY2);
        let made = replay(&truth, 1.0, &samples);
        for (s, v) in samples.iter_mut().zip(made) { s.voltage_v = v; }
        let found = fit_polarization(&truth, &samples);
        assert!((found.relaxation_tau_s / truth.relaxation_tau_s - 1.0).abs() < 0.05, "{found:?}");
        let slow = found.polarization_resistance_ohm / truth.polarization_resistance_ohm;
        assert!((slow - 1.0).abs() < 0.05, "{found:?}");
        // 速い成分は「10秒で戻るぶん」と決めたので、残る e^-2 のぶんだけ小さく出る
        let fast = found.polarization_fast_resistance_ohm / truth.polarization_fast_resistance_ohm;
        assert!((0.8..1.0).contains(&fast), "{found:?}");
    }

    #[test]
    fn closer_than_defaults_on_a_battery_not_used_for_fitting() {
        let before = gitt_error(&automotive_scaled_to(VRLA_CAPACITY_AH), data::GITT_BATTERY1);
        let after = gitt_error(&vrla_17ah(), data::GITT_BATTERY1);
        assert!(after < before / 2.0, "{before} → {after}");
    }

    #[test]
    fn closer_than_defaults_only_while_the_current_is_small() {
        for run in constant_current_runs() {
            let amps = mean_current_a(&run);
            let before = run_error(&automotive_scaled_to(VRLA_CAPACITY_AH), &run);
            let after = run_error(&vrla_17ah(), &run);
            if amps < 1.6 {
                assert!(after < before / 3.0, "{amps:.1}A: {before} → {after}");
            }
            if amps > 2.4 {
                // 合わせた電流の3倍。伸びが鈍る式でも、まだ下げすぎる
                assert!(after > before, "{amps:.1}A: {before} → {after}");
            }
        }
    }

    #[test]
    fn bent_polarization_helps_on_everything_unused() {
        // 17Ah: 鈍り始める電流は、別の電池から持ってきた値
        for run in constant_current_runs() {
            let amps = mean_current_a(&run);
            let straight = run_error(&vrla_17ah_proportional(), &run);
            let bent = run_error(&vrla_17ah(), &run);
            if amps > 1.9 { assert!(bent < 0.8 * straight, "{amps:.1}A: {straight} → {bent}"); }
            if amps < 1.6 { assert!((bent - straight).abs() < 0.005, "{amps:.1}A: 変わらない"); }
            if amps > 2.9 { assert!((straight - 0.261).abs() < 0.002 && (bent - 0.164).abs() < 0.003, "{bent}"); }
        }
        // 92Ah: 10、25、50Aは、どちらの組を決めるのにも使っていない
        for (amps, straight, bent) in [(10.0, -0.38, -0.02), (25.0, -0.30, -0.04), (50.0, -0.18, -0.04)] {
            let gap = |p: &BatteryParams| {
                let rows: Vec<PulseRow> =
                    pulse_rows().into_iter().filter(|r| r.current_a == amps).collect();
                let one = |r: &PulseRow| pulse_drop_v(p, r.soc, amps, 10.0) / r.drop_v(10.0) - 1.0;
                rows.iter().map(one).sum::<f64>() / rows.len() as f64
            };
            for (written, now) in [(straight, gap(&agm_92ah_proportional())), (bent, gap(&agm_92ah()))] {
                assert!((written - now).abs() < 0.01, "{amps}A: 書いた値 {written}、計算 {now:.3}");
            }
        }
    }

    #[test]
    fn defaults_got_closer_without_being_fitted() {
        let near = |written: f64, now: f64| {
            assert!((written - now).abs() < 1.0, "書いた値 {written}mV、計算 {now:.1}mV");
        };
        let old = |ah: f64| scaled_to(BatteryParams::automotive_12v_before(), ah);
        let new = |ah: f64| scaled_to(BatteryParams::automotive_12v(), ah);
        for (amps, measured, before, after) in
            [(5.0, 54.0, 22.0, 46.0), (25.0, 233.0, 110.0, 190.0), (100.0, 650.0, 441.0, 546.0)]
        {
            let rows: Vec<PulseRow> =
                pulse_rows().into_iter().filter(|r| r.current_a == amps).collect();
            let mean = |f: &dyn Fn(&PulseRow) -> f64| rows.iter().map(f).sum::<f64>() / 4.0 * 1e3;
            near(measured, mean(&|r| r.drop_v(10.0)));
            near(before, mean(&|r| pulse_drop_v(&old(92.0), r.soc, amps, 10.0)));
            near(after, mean(&|r| pulse_drop_v(&new(92.0), r.soc, amps, 10.0)));
        }
        // 電池1の、はじめの15回の休止。10秒後の行から、休止の最後の行まで
        let samples = parse(data::GITT_BATTERY1);
        let back = |volt: &[f64]| {
            let stops: Vec<f64> = (1..samples.len())
                .filter(|&i| samples[i].current_a == 0.0 && samples[i - 1].current_a > 0.0)
                .map(|i| {
                    let end = (i..samples.len()).take_while(|&k| samples[k].current_a == 0.0);
                    volt[end.last().unwrap()] - volt[i]
                })
                .take(15)
                .collect();
            stops.iter().sum::<f64>() / stops.len() as f64 * 1e3
        };
        near(130.0, back(&samples.iter().map(|s| s.voltage_v).collect::<Vec<_>>()));
        near(9.0, back(&replay(&old(17.0), 1.0, &samples)));
        near(62.0, back(&replay(&new(17.0), 1.0, &samples)));
    }

    #[test]
    fn no_peukert_effect_between_half_and_three_amperes() {
        // 既定値の1.20なら、電流を0.5Aから3Aにすると残量の減り方が1.4倍になるはず
        let k = peukert_from_runs(&constant_current_runs());
        assert!((0.93..1.03).contains(&k), "k={k}");
    }

    #[test]
    fn polarization_does_not_grow_like_the_current() {
        let ohm = |a: f64| {
            let rows: Vec<PulseRow> =
                pulse_rows().into_iter().filter(|r| r.current_a == a).collect();
            rows.iter().map(|r| r.short_ohm + r.long_ohm).sum::<f64>() / rows.len() as f64
        };
        // 電圧が電流に比例するなら、抵抗は電流によらず同じになる
        assert!(ohm(5.0) > 2.5 * ohm(100.0), "{} {}", ohm(5.0), ohm(100.0));
    }

    #[test]
    fn proportional_set_fits_100a_but_not_small_currents() {
        for r in pulse_rows() {
            let ratio =
                pulse_drop_v(&agm_92ah_proportional(), r.soc, r.current_a, 10.0) / r.drop_v(10.0);
            if r.current_a == 100.0 {
                assert!((ratio - 1.0).abs() < 0.10, "{r:?}: {ratio}");
            }
            if r.current_a == 5.0 {
                assert!(ratio < 0.70, "5Aでは小さく出すぎる: {ratio}");
            }
        }
    }
}
