//! 電池の大群: 気温と最初の残量だけが違う電池を並べ、1年ぶんの暮らしを計算する。
//!
//! WebGPU版（`app/src/fleet/fleet.wgsl`）の参照実装。横に気温、縦に最初の残量を
//! とって並べると、「何日目の朝に始動できなくなるか」の地図になる。
//!
//! ## 1日にやること
//!
//! 1. 朝の始動で電圧がどこまで落ちるかを計算し、合否の目安を下回ったら終わり。
//! 2. 乗る日なら、行きと帰りの2回、始動して走って戻す。
//! 3. 停めているあいだ、暗電流と自己放電で減る。
//!
//! 始動の電圧は [`crate::patterns::cold_crank`]、放置は [`crate::patterns::parked`]、
//! 走行は [`crate::patterns::short_trips`] と同じ式。足した仮定はない。
//!
//! ## 速く計算するための分け方
//!
//! 指数関数や累乗が要る値は、電池ごとに変わらない。気温だけで決まる値を
//! [`Climate`] に、全部で共通の値を [`Common`] に、先に計算しておく。
//! GPUにもこの2つを渡すので、係数はRustにしか書かれていない。
//!
//! 省略: 気温の日ごとの変化、サルフェーション、夕方の始動の合否。

use crate::patterns::parked::self_discharge_per_day;
use crate::patterns::short_trips::shortfall_kept;
use crate::patterns::{battery_at, cold_crank::CRANK_S, crank_pass_v, EXHAUSTION_OHM};

/// 計算する日数。
pub const DAYS: u32 = 365;
/// 行きの始動から帰りの始動までの時間。
const DAY_OUT_H: f32 = 10.0;

/// 車の使い方。どの電池も同じ。
#[derive(Debug, Clone, Copy)]
pub struct Habit {
    /// 停めているあいだの暗電流 (A)。
    pub dark_a: f64,
    /// 始動の電流 (A)。
    pub crank_a: f64,
    /// 片道の走行時間 (分)。
    pub drive_min: f64,
    /// 1週間に乗る日数（0〜7）。
    pub days_per_week: u32,
}

/// 気温が同じ電池で共通の値。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Climate {
    /// 満充電のときの始動の電圧降下 (V)。
    pub drop_full_v: f32,
    /// 残量が減ると足される電圧降下 (V)。`(1 − 残量)²` を掛けて使う。
    pub drop_low_v: f32,
    /// 始動の合否の目安 (V)。
    pub pass_v: f32,
    /// 1回走ったあと、満充電までの足りない量が何割残るか。
    pub kept: f32,
    /// 停めている1時間に減る残量。
    pub loss_per_h: f32,
}

/// すべての電池で共通の値。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Common {
    /// 空のときのOCV (V)。
    pub ocv_empty_v: f32,
    /// 空から満充電までのOCVの差 (V)。
    pub ocv_span_v: f32,
    /// 始動の終わりの分極 (V)。
    pub polarization_v: f32,
    /// 残量が尽きる直前の落ち込みの強さ (V)。`(1 − 残量) / 残量` を掛けて使う。
    pub exhaustion_v: f32,
    /// 始動1回で減る残量。
    pub crank_loss: f32,
    /// 片道の走行時間 (時間)。
    pub drive_h: f32,
    /// 1週間に乗る日数。
    pub days_per_week: f32,
}

impl Common {
    /// 使い方から決める。本体の電池を1回始動させて、その結果から読み取る。
    pub fn new(habit: &Habit) -> Self {
        let mut b = battery_at(1.0, 25.0);
        b.step(habit.crank_a, CRANK_S);
        let ocv = |soc| battery_at(soc, 25.0).ocv_v();
        Self {
            ocv_empty_v: ocv(0.0) as f32,
            ocv_span_v: (ocv(1.0) - ocv(0.0)) as f32,
            polarization_v: b.polarization_v() as f32,
            exhaustion_v: (EXHAUSTION_OHM * habit.crank_a) as f32,
            crank_loss: (1.0 - b.soc()) as f32,
            drive_h: (habit.drive_min / 60.0) as f32,
            days_per_week: habit.days_per_week as f32,
        }
    }
}

impl Climate {
    /// 気温と使い方から決める。
    pub fn new(habit: &Habit, temperature_c: f64) -> Self {
        let ohm = |soc| battery_at(soc, temperature_c).internal_resistance_ohm();
        let mut b = battery_at(1.0, temperature_c);
        b.step(habit.dark_a, 86_400.0);
        let loss_per_day = 1.0 - b.soc() + self_discharge_per_day(temperature_c);
        Self {
            drop_full_v: (habit.crank_a * ohm(1.0)) as f32,
            drop_low_v: (habit.crank_a * (ohm(0.0) - ohm(1.0))) as f32,
            pass_v: crank_pass_v(temperature_c) as f32,
            kept: shortfall_kept(temperature_c, habit.drive_min) as f32,
            loss_per_h: (loss_per_day / 24.0) as f32,
        }
    }
}

/// 残量 `soc` で始動したときの、いちばん低い電圧 (V)。
pub fn crank_v(c: &Common, w: &Climate, soc: f32) -> f32 {
    let s = (soc - c.crank_loss).max(0.0);
    let used = 1.0 - s;
    c.ocv_empty_v + c.ocv_span_v * s
        - (w.drop_full_v + w.drop_low_v * used * used)
        - c.polarization_v
        - c.exhaustion_v * used / s.max(1e-3)
}

/// 朝から次の朝まで進めたあとの残量。
pub fn next_morning(c: &Common, w: &Climate, soc: f32, day: u32) -> f32 {
    let park = |soc: f32, hours: f32| (soc - w.loss_per_h * hours).max(0.0);
    let drive = |soc: f32| 1.0 - (1.0 - (soc - c.crank_loss).max(0.0)) * w.kept;
    if (day % 7) as f32 >= c.days_per_week { return park(soc, 24.0); }
    let evening = park(drive(soc), DAY_OUT_H - c.drive_h);
    park(drive(evening), 24.0 - DAY_OUT_H - c.drive_h)
}

/// 何日目の朝に始動できなくなるか。1年もてば [`DAYS`]。
pub fn first_fail_day(c: &Common, w: &Climate, initial_soc: f32) -> u32 {
    let mut soc = initial_soc;
    for day in 0..DAYS {
        if crank_v(c, w, soc) < w.pass_v { return day; }
        soc = next_morning(c, w, soc, day);
    }
    DAYS
}

/// 地図の範囲とマス数。1マスが電池1台。
#[derive(Debug, Clone, Copy)]
pub struct Map {
    /// 横と縦のマス数。
    pub size: usize,
    /// 左端と右端の気温 (℃)。
    pub temperature_c: (f64, f64),
    /// 下端と上端の、最初の残量（0〜1）。
    pub soc: (f64, f64),
}

impl Map {
    /// 横 `x` 番目の気温 (℃)。
    pub fn temperature_at(&self, x: usize) -> f64 { self.between(self.temperature_c, x) }

    /// 縦 `y` 番目の、最初の残量。0が下。
    pub fn soc_at(&self, y: usize) -> f64 { self.between(self.soc, y) }

    fn between(&self, (lo, hi): (f64, f64), i: usize) -> f64 {
        lo + (hi - lo) * i as f64 / (self.size - 1) as f64
    }

    /// 全部の電池を計算する。横に進む順に並べる。
    pub fn run(&self, habit: &Habit) -> Vec<u32> {
        let c = Common::new(habit);
        let climates: Vec<_> =
            (0..self.size).map(|x| Climate::new(habit, self.temperature_at(x))).collect();
        (0..self.size)
            .flat_map(|y| {
                let soc = self.soc_at(y) as f32;
                climates.iter().map(move |w| first_fail_day(&c, w, soc))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patterns::{cold_crank::ColdCrank, parked::Parked, short_trips::ShortTrips};

    const PARKED: Habit = Habit { dark_a: 0.03, crank_a: 150.0, drive_min: 0.0, days_per_week: 0 };

    fn fail_day(habit: &Habit, temperature_c: f64, soc: f64) -> u32 {
        first_fail_day(&Common::new(habit), &Climate::new(habit, temperature_c), soc as f32)
    }

    #[test]
    fn crank_voltage_matches_cold_crank() {
        for temperature_c in [-20.0, 0.0, 25.0] {
            for soc in [0.3, 0.6, 1.0] {
                let one = ColdCrank { temperature_c, soc, current_a: 150.0 }.min_voltage_v();
                let w = Climate::new(&PARKED, temperature_c);
                let many = crank_v(&Common::new(&PARKED), &w, soc as f32) as f64;
                assert!((one - many).abs() < 1e-4, "{temperature_c}℃ {soc}: {one} vs {many}");
            }
        }
    }

    #[test]
    fn parking_only_matches_parked() {
        for temperature_c in [-10.0, 0.0, 20.0, 35.0] {
            for initial_soc in [0.6, 0.9] {
                let p = Parked { dark_a: 0.03, temperature_c, initial_soc, crank_a: 150.0 };
                let last = p.last_startable_day(DAYS).map_or(0, |d| d + 1);
                assert_eq!(fail_day(&PARKED, temperature_c, initial_soc), last.min(DAYS));
            }
        }
    }

    #[test]
    fn driving_settles_where_short_trips_does() {
        let habit = Habit { drive_min: 15.0, days_per_week: 5, ..PARKED };
        let (c, w) = (Common::new(&habit), Climate::new(&habit, 25.0));
        let soc = (0..70).fold(0.7, |soc, day| next_morning(&c, &w, soc, day)) as f64;
        let trips = ShortTrips { drive_min: 15.0, days_per_week: 5, dark_a: 0.03, temperature_c: 25.0 };
        // こちらは自己放電も入るので、わずかに低く落ち着く
        let gap = trips.balance_soc() - soc;
        assert!((0.0..0.03).contains(&gap), "差 {gap}");
    }

    #[test]
    fn map_only_gets_worse_downward_and_with_more_dark_current() {
        let map = Map { size: 24, temperature_c: (-30.0, 40.0), soc: (0.2, 1.0) };
        let days = map.run(&PARKED);
        for i in 24..days.len() { assert!(days[i - 24] <= days[i], "下ほど早く切れる"); }
        let heavy = map.run(&Habit { dark_a: 0.10, ..PARKED });
        assert!(days.iter().zip(&heavy).all(|(a, b)| b <= a));
        assert!(days.iter().any(|&d| d == 0) && days.iter().any(|&d| d > 30));
    }
}
