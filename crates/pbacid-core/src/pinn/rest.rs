//! 実測の休み休みの放電から、硫酸の偏りにあたる分を取り出す。
//!
//! ## 使うデータ
//!
//! 密閉型17Ahを0.85Aで1時間放電し、2時間休ませる。これを空まで繰り返した測定
//! （`data/README.md` の bboxx-17ah）。1時間と2時間の組を、ここでは**1回**とよぶ。
//!
//! - 合わせるのに使う: 電池2の、休止の5分後から2時間後まで
//! - 確かめに使う: 電池1の休止（別の1個、同じ条件）と、**両方の電池の放電中**（条件が違う）
//!
//! 使う回は2〜20回目。1回目は満充電の直後で、充電のなごりが混ざる。21回目から先は空に近く、
//! 電圧が急に曲がる。
//!
//! ## 電圧を偏りに直す
//!
//! 1Ah減ると電圧が `a` V下がるとする。`a` は、2時間休んだ後の電圧を回どうしで比べれば分かる。
//! 極板のまわりが平均より `w` Ah余計に減っていれば、電圧は `a·w` だけ低い。だから、
//!
//! ```text
//! w(止めて t 秒後) − w(休止の終わり) = （終わりの電圧 − t 秒後の電圧） / a
//! ```
//!
//! 電流で割って1Aあたりにすると、どの回も同じ曲線になるはず。`a` は別の測り方で決まっている
//! ので、曲線の**高さ**も手がかりになる。形だけを合わせて高さを自由にすると、手がかりが減る。

use crate::measured::{data, parse, table, Sample};

/// 1回の放電の長さ (秒)。
pub const ON_S: f64 = 3600.0;
/// 休止の、ここより後を合わせるのに使う (秒)。始めの5分は、反応の遅れが混ざる。
pub const FROM_S: f64 = 300.0;
/// 使う回。0から数えた番号なので、2〜20回目。
const USED: std::ops::Range<usize> = 1..20;

/// 1時間の放電と、そのあとの2時間の休止。
#[derive(Debug, Clone)]
pub struct Cycle {
    /// 放電の電流 (A)。
    pub current_a: f64,
    /// 1Ah減ると、休んだ後の電圧が何V下がるか。前後の回との差から求める。
    pub volt_per_ah: f64,
    /// 放電を始める直前の電圧 (V)。
    pub before_v: f64,
    /// 放電中の `(流し始めてからの秒, 電圧)`。
    pub discharge: Vec<(f64, f64)>,
    /// 休止中の `(止めてからの秒, 電圧)`。2時間後まで。
    pub rest: Vec<(f64, f64)>,
}

impl Cycle {
    /// 休止の最後の `(秒, 電圧)`。
    fn end(&self) -> (f64, f64) { self.rest[self.rest.len() - 1] }
    /// 1Aあたりの偏りが1Ahのとき、電圧が何V下がるか。
    fn volt_per_shortage(&self) -> f64 { self.volt_per_ah * self.current_a }
}

/// 電池1か2の、使う回だけを取り出す。
pub fn cycles(battery: usize) -> Vec<Cycle> {
    let samples = parse(if battery == 1 { data::GITT_BATTERY1 } else { data::GITT_BATTERY2 });
    // 2時間休んだ後の表: (それまでに出た量 Ah, 電圧 V)
    let rested: Vec<(f64, f64)> = table(data::GITT_REST)
        .iter()
        .filter(|r| r[0] == battery as f64)
        .map(|r| (r[1], r[3]))
        .collect();
    // 電流が切り替わる所で区切ると、放電、休止、放電、休止 … と並ぶ
    let blocks: Vec<&[Sample]> =
        samples.chunk_by(|a, b| (a.current_a > 0.0) == (b.current_a > 0.0)).collect();
    USED.map(|k| {
        let (previous, on, off) = (blocks[2 * k - 1], blocks[2 * k], blocks[2 * k + 1]);
        let (start, stop) = (previous[previous.len() - 1], on[on.len() - 1]);
        let (earlier, later) = (rested[k - 1], rested[k + 1]);
        Cycle {
            current_a: stop.current_a,
            volt_per_ah: (earlier.1 - later.1) / (later.0 - earlier.0),
            before_v: start.voltage_v,
            discharge: on.iter().map(|s| (s.t_s - start.t_s, s.voltage_v)).collect(),
            rest: off
                .iter()
                .map(|s| (s.t_s - stop.t_s, s.voltage_v))
                .filter(|p| p.0 <= 7200.0)
                .collect(),
        }
    })
    .collect()
}

/// 1Aあたりの偏り1Ahを電圧に直す倍率 (V) の、全部の回の平均。図をmVで描くのに使う。
pub fn mean_volt(cycles: &[Cycle]) -> f64 {
    cycles.iter().map(Cycle::volt_per_shortage).sum::<f64>() / cycles.len() as f64
}

/// 点の並びから、`t_s` 秒の値を読む。間は直線でつなぐ。
fn read(points: &[(f64, f64)], t_s: f64) -> f64 {
    let i = points.partition_point(|p| p.0 < t_s).clamp(1, points.len() - 1);
    let ((t0, v0), (t1, v1)) = (points[i - 1], points[i]);
    v0 + (v1 - v0) * (t_s - t0) / (t1 - t0)
}

/// 合わせる相手の曲線。
#[derive(Debug, Clone)]
pub struct Recovery {
    /// `(止めてからの秒, 1Aあたりの偏り (Ah)。休止の終わりを0とする)`。
    pub points: Vec<(f64, f64)>,
    /// 休止の終わり (秒)。
    pub end_s: f64,
}

impl Recovery {
    /// 全部の回を1本の曲線にまとめる。
    ///
    /// 回ごとの電圧を `a·I·y` とみなし、ずれの二乗がいちばん小さくなる `y` を選ぶ。
    /// `a·I` の大きい回ほど、同じ雑音でも `y` が正確に出るので、重くなる。
    pub fn from_measured(cycles: &[Cycle], from_s: f64) -> Self {
        let first = &cycles[0];
        let points = first
            .rest
            .iter()
            .filter(|p| p.0 >= from_s && p.0 < first.end().0)
            .map(|&(t, _)| {
                let up: f64 = cycles.iter().map(|c| c.volt_per_shortage() * (c.end().1 - read(&c.rest, t))).sum();
                let down: f64 = cycles.iter().map(|c| c.volt_per_shortage().powi(2)).sum();
                (t, up / down)
            })
            .collect();
        Self { points, end_s: first.end().0 }
    }

    /// 答えの分かっている曲線を作る。`shortage` は、流し始めてからの秒を渡すと偏りを返す関数。
    ///
    /// 時刻は実測と同じ。`noise_ah` を0より大きくすると、その大きさのでたらめなずれを足す。
    pub fn made_up(times: &Self, shortage: impl Fn(f64) -> f64, noise_ah: f64, seed: u64) -> Self {
        let mut random = super::net::Random(seed);
        let end = shortage(ON_S + times.end_s);
        let points = times
            .points
            .iter()
            .map(|&(t, _)| (t, shortage(ON_S + t) - end + noise_ah * random.normal()))
            .collect();
        Self { points, end_s: times.end_s }
    }
}

// ---------------------------------------------------------------- 確かめ

/// 休止の電圧のずれ (V、二乗平均の平方根)。`from_s` から休止の終わりまで。
///
/// `shortage` は、流し始めてからの秒を渡すと、1Aあたりの偏り (Ah) を返す関数。
pub fn rest_gap_v(cycles: &[Cycle], shortage: impl Fn(f64) -> f64, from_s: f64) -> f64 {
    let (mut sum, mut count) = (0.0, 0);
    for c in cycles {
        let (end_s, end_v) = c.end();
        for &(t, v) in c.rest.iter().filter(|p| p.0 >= from_s) {
            let left = c.volt_per_shortage() * (shortage(ON_S + t) - shortage(ON_S + end_s));
            sum += (end_v - left - v).powi(2);
            count += 1;
        }
    }
    (sum / count as f64).sqrt()
}

/// 放電中、15分後から1時間後までに電圧が下がった幅 (V)。返すのは `(計算, 実測)` の平均。
///
/// 下がる理由は2つ。全体の硫酸が減ることと、極板のまわりがそれ以上に減ること（偏りが育つ
/// 分）。反応の遅れは、15分たてばほぼ一定なので、引き算で消える。拡散が遅いほど、偏りは
/// 1時間かけて育ち続け、下がる幅が大きくなる。
pub fn discharge_drop_v(cycles: &[Cycle], shortage: impl Fn(f64) -> f64) -> (f64, f64) {
    const LATER: f64 = 900.0;
    let grown = shortage(ON_S) - shortage(LATER);
    let n = cycles.len() as f64;
    let calculated = cycles
        .iter()
        .map(|c| c.volt_per_shortage() * ((ON_S - LATER) / 3600.0 + grown))
        .sum::<f64>();
    let measured = cycles.iter().map(|c| read(&c.discharge, LATER) - read(&c.discharge, ON_S)).sum::<f64>();
    (calculated / n, measured / n)
}

/// 切り替えてから落ち着くまでを、流し始めと止めた後で並べる。
///
/// 返すのは `(切り替えてからの秒, 流し始めの残り, 止めた後の残り)`。残りは、落ち着いた値まで
/// あと何Vか（全部の回の平均）。流し始めは、全体の硫酸が減って下がる分を除いてから比べ、
/// 15分後から1時間後までの平均を、落ち着いた値とする。
///
/// 拡散が原因なら2つは重なる（[`super::gap`] の「流して止めた電流は、引き算で作る」）。
pub fn mirror(cycles: &[Cycle]) -> Vec<(f64, f64, f64)> {
    let n = cycles.len() as f64;
    // 下がった幅から、全体が減って下がる分を引く
    let dropped = |t: f64| {
        cycles.iter().map(|c| c.before_v - read(&c.discharge, t) - c.volt_per_shortage() * t / 3600.0).sum::<f64>() / n
    };
    let settled = (0..=9).map(|i| dropped(900.0 + 300.0 * i as f64)).sum::<f64>() / 10.0;
    let left = |t: f64| cycles.iter().map(|c| c.end().1 - read(&c.rest, t)).sum::<f64>() / n;
    [10.0, 20.0, 30.0, 60.0, 120.0, 180.0, 300.0, 600.0, 900.0, 1200.0, 1800.0, 2700.0, 3600.0]
        .map(|t| (t, settled - dropped(t), left(t)))
        .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pinn::gap::{literature_d, Clock, Table, SETTLED};

    #[test]
    fn cycles_are_one_hour_on_and_two_hours_off() {
        for battery in [1, 2] {
            let all = cycles(battery);
            assert_eq!(all.len(), 19);
            for c in &all {
                assert!((c.discharge[c.discharge.len() - 1].0 - ON_S).abs() < 5.0);
                assert!((7100.0..=7200.0).contains(&c.end().0));
                assert!((0.84..0.86).contains(&c.current_a) && (0.06..0.12).contains(&c.volt_per_ah));
            }
        }
    }

    #[test]
    fn one_curve_stands_for_all_the_cycles() {
        // 答えの分かっている偏りで電圧を作り直し、まとめた曲線が元に戻るか
        let mut made = cycles(2);
        let shortage = |t: f64| (-t / 5000.0).exp();
        for c in &mut made {
            let scale = c.volt_per_shortage();
            for p in &mut c.rest { p.1 = 13.0 - scale * shortage(ON_S + p.0); }
        }
        let curve = Recovery::from_measured(&made, FROM_S);
        for (t, y) in &curve.points {
            assert!((y - (shortage(ON_S + t) - shortage(ON_S + curve.end_s))).abs() < 1e-9);
        }
        assert!(rest_gap_v(&made, shortage, FROM_S) < 1e-9);
    }

    /// `D` が `d` のときの、1Aあたりの偏り。
    fn shortage(table: &Table, d: f64) -> impl Fn(f64) -> f64 + '_ {
        move |t| Clock::new(d).pulse(|s| table.at(s), ON_S, t)
    }

    #[test]
    fn the_same_value_fails_during_discharge() {
        let table = Table::solve(SETTLED);
        for battery in [1, 2] {
            let cycles = cycles(battery);
            let (from_rest, measured) = discharge_drop_v(&cycles, shortage(&table, 1.21e-10));
            let (from_paper, _) = discharge_drop_v(&cycles, shortage(&table, literature_d(4.0)));
            // 休止から当てた値は、下がる幅を4割以上大きく見積もる。文献の値なら5%以内
            assert!(from_rest > 1.4 * measured, "電池{battery}: {from_rest} {measured}");
            assert!((from_paper / measured - 1.0).abs() < 0.05, "電池{battery}: {from_paper} {measured}");
        }
    }

    #[test]
    fn starting_settles_much_faster_than_stopping() {
        // 拡散なら同じ形になるはず。5分後に残っているのは、流し始めが1割弱、止めた後が4割弱
        for battery in [1, 2] {
            let m = mirror(&cycles(battery));
            let at = |t: f64| *m.iter().find(|x| x.0 == t).unwrap();
            let (first, later) = (at(10.0), at(300.0));
            assert!((first.1 / first.2 - 1.0).abs() < 0.05, "10秒後はほぼ同じ");
            assert!(later.1 < 0.1 * first.1 && later.2 > 0.3 * first.2, "{later:?}");
        }
    }
}
