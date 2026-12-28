//! 公開された実測データと、計算との突き合わせ。
//!
//! 実測と同じ電流を [`Battery`] に流し、端子電圧のずれを測る。データの出典は `data/README.md`。

use crate::cell::{Battery, BatteryParams};

/// 実測データの本文。出典と間引き方は `data/README.md`。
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

/// 既定値を、容量が `capacity_ah` の電池に換算したもの。合わせる前の比べる相手。
///
/// 容量が半分なら極板の面積も半分、抵抗は2倍、と考えた目安。同じ容量でも、始動用は
/// 極板を薄く多くして抵抗を下げるので、つくりの違う電池では当てはまらない。
pub fn automotive_scaled_to(capacity_ah: f64) -> BatteryParams {
    let p = BatteryParams::automotive_12v();
    let k = p.capacity_ah / capacity_ah;
    BatteryParams {
        capacity_ah,
        resistance_base_ohm: p.resistance_base_ohm * k,
        polarization_fast_resistance_ohm: p.polarization_fast_resistance_ohm * k,
        polarization_resistance_ohm: p.polarization_resistance_ohm * k,
        ..p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_is_in_time_order_and_adds_up() {
        for csv in [data::GITT_BATTERY1, data::GITT_BATTERY2] {
            assert!(parse(csv).windows(2).all(|w| w[1].t_s > w[0].t_s));
        }
        assert_eq!(constant_current_runs().len(), 7);
        // 間引いても、流れた電気の量は元のデータと同じ
        let ah = discharged_ah(&parse(data::GITT_BATTERY2));
        assert!((ah[ah.len() - 1] - 22.05).abs() < 0.01);
    }
}
