//! ちょい乗り: 走って入る量と、停めて減る量の釣り合い。
//!
//! 充電の入り方はアンペアアワー則で決める。「受け入れられる電流 (A) は、
//! 満充電までに足りない量 (Ah) に等しい」という古くからの目安で、
//! 満充電に近いほど電流が細る。足りない量は走行中に指数関数で縮む:
//!
//! ```text
//! d(1−s)/dt = −(1−s)·η·f(T) / 1時間
//! ```
//!
//! `η` は本体の充電効率。`f(T)` は低温での入りにくさで、「10℃下がるごとに約7割になる」
//! と置いた仮定（[`COLD_CHARGE_PER_C`]）。アンペアアワー則は「これ以上は流さない」
//! 上限の目安なので、実車より入りやすい側の見積もりになる。
//!
//! 省略: 走行中の電装品の消費、オルタネーターの制御、サルフェーション。

use super::battery_at;
use crate::cell::BatteryParams;

/// 始動1回の電流 (A) と時間 (秒)。本体のプリセットと同じ。
const CRANK_A: f64 = 150.0;
const CRANK_S: f64 = 3.0;

/// 1℃冷えるごとに、充電が入りにくくなる割合 (1/℃)。仮定値。
///
/// もとは、直す前の本体の「寒さで抵抗が増える傾き」（0.034）をそのまま使っていた。本体の式は
/// 放電の測定に合わせて直したが、**ここは変えていない**。理由は2つ。
///
/// - 使った測定は放電だけで、充電の入りにくさについては何も言っていない。
/// - 充電を遅くするのは、液の抵抗より、硫酸鉛が溶けて極板に戻る反応のほう。抵抗の増え方が
///   小さかったからといって、充電も入りやすいとは言えない。
///
/// 本体に合わせて小さくすると、寒い所の車が根拠なしに長もちすることになる。
pub const COLD_CHARGE_PER_C: f64 = 0.034;

/// 乗り方の条件。乗る日は1日に2回（行きと帰り）走る。
#[derive(Debug, Clone, Copy)]
pub struct ShortTrips {
    /// 片道の走行時間 (分)。
    pub drive_min: f64,
    /// 1週間に乗る日数（0〜7）。
    pub days_per_week: u32,
    /// 停めているあいだの暗電流 (A)。
    pub dark_a: f64,
    /// 気温 (℃)。
    pub temperature_c: f64,
}

/// 出来事のたびの残量。
#[derive(Debug, Clone, Copy)]
pub struct TripPoint {
    /// 始めてからの日数。
    pub day: f64,
    /// 残量（0〜1）。
    pub soc: f64,
    /// 走り終えた点なら真。偽なら停めていたあとの点。
    pub drove: bool,
}

/// `drive_min` 分走ったあとに、満充電までの足りない量が何割残るか。
///
/// ファイルの冒頭の式を解いた `exp(−η·f(T)·時間)`。いまの残量によらないので、
/// 電池の大群（[`crate::fleet`]）では気温ごとに1回だけ計算して使い回す。
pub fn shortfall_kept(temperature_c: f64, drive_min: f64) -> f64 {
    // f(T): 25℃で1。低温ほど小さく、充電が入りにくい
    let cold = (-COLD_CHARGE_PER_C * (25.0 - temperature_c)).exp();
    (-BatteryParams::automotive_12v().charge_efficiency * cold * drive_min / 60.0).exp()
}

impl ShortTrips {
    /// 停めておく（暗電流で減る）。
    fn park(&self, soc: f64, hours: f64) -> f64 {
        let mut b = battery_at(soc, self.temperature_c);
        b.step(self.dark_a, hours * 3600.0);
        b.soc()
    }

    /// 1回走る（始動で減って、走行で戻る）。
    fn drive(&self, soc: f64) -> f64 {
        let mut b = battery_at(soc, self.temperature_c);
        b.step(CRANK_A, CRANK_S);
        1.0 - (1.0 - b.soc()) * shortfall_kept(self.temperature_c, self.drive_min)
    }

    /// 残量 `soc` から1日ぶん進める。`log` には出来事ごとの点を足す。
    fn day(&self, day: u32, mut soc: f64, log: &mut Vec<TripPoint>) -> f64 {
        let mut push = |hour: f64, soc: f64, drove: bool| {
            log.push(TripPoint { day: day as f64 + hour / 24.0, soc, drove });
        };
        if day % 7 < self.days_per_week {
            let h = self.drive_min / 60.0;
            for (stop, start) in [(8.0, 0.0), (18.0, 8.0 + h)] {
                soc = self.park(soc, stop - start);
                push(stop, soc, false);
                soc = self.drive(soc);
                push(stop + h, soc, true);
            }
            soc = self.park(soc, 6.0 - h);
        } else {
            soc = self.park(soc, 24.0);
        }
        push(24.0, soc, false);
        soc
    }

    /// `weeks` 週間の残量の動き。
    pub fn run(&self, initial_soc: f64, weeks: u32) -> Vec<TripPoint> {
        let mut log = vec![TripPoint { day: 0.0, soc: initial_soc, drove: false }];
        let mut soc = initial_soc;
        for day in 0..weeks * 7 { soc = self.day(day, soc, &mut log); }
        log
    }

    /// 週の終わりの残量が落ち着く値。0以下なら、続けるといつか空になる。
    ///
    /// 残量が0や1に張り付かないかぎり、1週間の変化は `s' = a·s + b` の
    /// 1次式になる。2点を試せば `a` と `b` が分かり、`s' = s` を解ける。
    pub fn balance_soc(&self) -> f64 {
        let week = |s0: f64| {
            let run = self.run(s0, 1);
            run[run.len() - 1].soc
        };
        let (hi, lo) = (week(1.0), week(0.9));
        let a = (hi - lo) / 0.1;
        if (1.0 - a).abs() < 1e-9 { return 0.0; } // まったく乗らない
        (hi - a) / (1.0 - a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trips(drive_min: f64) -> ShortTrips {
        ShortTrips { drive_min, days_per_week: 5, dark_a: 0.03, temperature_c: 25.0 }
    }

    #[test]
    fn longer_drives_settle_higher() {
        assert!(trips(30.0).balance_soc() > trips(10.0).balance_soc());
        assert!(trips(10.0).balance_soc() > trips(5.0).balance_soc());
    }

    #[test]
    fn cold_settles_lower() {
        let cold = ShortTrips { temperature_c: 0.0, ..trips(20.0) };
        assert!(cold.balance_soc() < trips(20.0).balance_soc());
    }

    #[test]
    fn long_run_reaches_the_balance() {
        // どこから始めても、同じ残量に落ち着く
        let t = trips(15.0);
        for s0 in [0.5, 1.0] {
            let run = t.run(s0, 60);
            let last = run[run.len() - 1].soc;
            assert!((last - t.balance_soc()).abs() < 1e-3, "{last} vs {}", t.balance_soc());
        }
    }

    #[test]
    fn never_exceeds_full() {
        let run = trips(120.0).run(1.0, 8);
        assert!(run.iter().all(|p| (0.0..=1.0).contains(&p.soc)));
    }

    #[test]
    fn time_moves_forward() {
        let run = trips(60.0).run(0.9, 2);
        assert!(run.windows(2).all(|w| w[1].day > w[0].day));
    }

    #[test]
    fn without_driving_it_runs_empty() {
        let t = ShortTrips { days_per_week: 0, ..trips(15.0) };
        assert_eq!(t.balance_soc(), 0.0);
    }
}
