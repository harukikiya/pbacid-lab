//! 電池の大群: 気温と最初の残量だけが違う電池を並べ、1年ぶんの暮らしを計算する。
//!
//! WebGPU版（`app/src/fleet/fleet.wgsl`）の参照実装。横に気温、縦に最初の残量を
//! とって並べると、「何日目の朝に始動できなくなるか」の地図になる。
//!
//! ```text
//!  最初の残量（y）
//!  100% ^ □ □ □ □ …
//!       | □ □ □ □ …
//!   20% +----------> 気温（x）
//! ```
//!
//! □1つが電池1台。その中に「何日目に始動できなくなるか」が1つ入る。
//!
//! どの電池も、ほかの電池の結果を使わない。だから何台あっても同時に計算できる。
//! これがGPUにいちばん向いた形で、WebGPUを読み始めるならこのファイルからがやさしい。
//!
//! ## 1日にやること
//!
//! 1. 朝の始動で電圧がどこまで落ちるかを計算し、合否の目安を下回ったら終わり。
//! 2. 乗る日なら、行きと帰りの2回、始動して走って戻す。
//! 3. 停めているあいだ、暗電流と自己放電で減る。
//!
//! ```text
//!  乗る日
//!    行き 始動 → 走る → 停める  計10時間
//!    帰り 始動 → 走る → 停める  計14時間
//!  乗らない日
//!    停める                     計24時間
//! ```
//!
//! 図の10時間が、下の `DAY_OUT_H`。
//!
//! 始動の電圧は [`crate::patterns::cold_crank`]、放置は [`crate::patterns::parked`]、
//! 走行は [`crate::patterns::short_trips`] と同じ式。足した仮定はない。
//!
//! ## 速く計算するための分け方
//!
//! 指数関数や累乗が要る値は、電池ごとに変わらない。気温だけで決まる値を
//! [`Climate`] に、全部で共通の値を [`Common`] に、先に計算しておく。
//! すると1日ぶんの計算は、足し算、掛け算、割り算が少しあるだけになる。
//!
//! GPUにもこの2つを渡すので、係数はRustにしか書かれていない。係数を直すときは
//! Rustだけを直せばよく、GPU側と食い違うことがない。
//!
//! 先に計算できるのは、本体の式が次の形をしているから。
//!
//! - OCVは残量の1次式: `OCV(s) = 空のOCV + 差 × s`
//! - 内部抵抗は「残量の式 × 気温の式」の積: `R(s, T) = R0 × (1 + 1.5(1−s)²) × f(T)`
//! - 始動や暗電流で減る残量は、いまの残量によらず同じ
//!
//! 係数は64ビットで求め、最後に32ビットへ丸めて渡す。WGSLの小数は32ビットまで。
//!
//! 省略: 気温の日ごとの変化、サルフェーション、夕方の始動の合否。前の2つは、季節と劣化を
//! 足して10年続ける [`winters`] で入れる。

pub mod places;
pub mod winters;

use crate::patterns::parked::self_discharge_per_day;
use crate::patterns::short_trips::shortfall_kept;
use crate::patterns::{battery_at, cold_crank::CRANK_S, crank_pass_v, exhaustion_drop_v};

/// 計算する日数。
pub const DAYS: u32 = 365;
/// 行きの始動から帰りの始動までの時間 (時間)。朝8時に出て18時に帰る、ちょい乗りの
/// 計算（`patterns/short_trips.rs`）と同じ間隔。
const DAY_OUT_H: f32 = 10.0;

/// 車の使い方。どの電池も同じ。
#[derive(Debug, Clone, Copy)]
pub struct Habit {
    /// 停めているあいだの暗電流 (A)。時計や盗難防止装置などに流れつづける電流。
    pub dark_a: f64,
    /// 始動の電流 (A)。
    pub crank_a: f64,
    /// 片道の走行時間 (分)。
    pub drive_min: f64,
    /// 1週間に乗る日数（0〜7）。
    pub days_per_week: u32,
}

/// 気温が同じ電池で共通の値。地図の1列（x）に1つ。
///
/// `repr(C)` で、書いた順のとおりにメモリへ並べる。この並びのままGPUへ送り、
/// `fleet.wgsl` の `Climate` として読むので、項目を足すときや並べかえるときは両方を直す。
/// 1つは4バイトの小数が6つで24バイト。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Climate {
    /// 満充電のときの始動の電圧降下 (V)。`始動の電流 × 満充電の内部抵抗`。
    pub drop_full_v: f32,
    /// 残量が減ると足される電圧降下 (V)。`(1 − 残量)²` を掛けて使う。
    /// 内部抵抗のうち、残量で変わる部分だけを取り出したもの。
    pub drop_low_v: f32,
    /// 始動の合否の目安 (V)。
    pub pass_v: f32,
    /// 1回走ったあと、満充電までの足りない量が何割残るか（0〜1）。
    /// 走らなければ1、長く走るほど0に近づく。
    pub kept: f32,
    /// 停めている1時間に減る残量（0〜1の割合）。暗電流と自己放電の合計。
    pub loss_per_h: f32,
    /// 使うほど下がる分の強さ (V)。`(1 − 残量) / 残量` を掛けて使う。寒いほど大きい。
    pub exhaustion_v: f32,
}

/// すべての電池で共通の値。
///
/// GPUには、この6つの後ろに地図の範囲を足して送る（`app/src/fleet/engine.ts`）。
/// 本来は整数の `days_per_week` も小数にしてあるので、6つをまとめて
/// 「小数が6つ並んだ配列」として扱える。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Common {
    /// 空のときのOCV (V)。
    pub ocv_empty_v: f32,
    /// 空から満充電までのOCVの差 (V)。
    pub ocv_span_v: f32,
    /// 始動の終わりの分極 (V)。電流を流したことで電極の表面にたまる、電圧の落ち込み。
    pub polarization_v: f32,
    /// 始動1回で減る残量（0〜1の割合）。150Aを3秒なら約0.0064。
    pub crank_loss: f32,
    /// 片道の走行時間 (時間)。
    pub drive_h: f32,
    /// 1週間に乗る日数。
    pub days_per_week: f32,
}

impl Common {
    /// 使い方から決める。本体の電池を1回始動させて、その結果から読み取る。
    ///
    /// 式をここに書き写さず、本体（`cell.rs`）を動かして結果を読むのは、本体の係数を
    /// 変えたときに自動でそろうようにするため。分極と減る量は残量にも気温にも
    /// よらないので、満充電、25℃で1回だけ試せば全部の電池に使える。
    pub fn new(habit: &Habit) -> Self {
        let mut b = battery_at(1.0, 25.0);
        b.step(habit.crank_a, CRANK_S);
        let ocv = |soc| battery_at(soc, 25.0).ocv_v();
        Self {
            ocv_empty_v: ocv(0.0) as f32,
            ocv_span_v: (ocv(1.0) - ocv(0.0)) as f32,
            polarization_v: b.polarization_v() as f32,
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
        // 暗電流を1日（86,400秒）流して、減った残量を読み取る
        let mut b = battery_at(1.0, temperature_c);
        b.step(habit.dark_a, 86_400.0);
        let loss_per_day = 1.0 - b.soc() + self_discharge_per_day(temperature_c);
        Self {
            drop_full_v: (habit.crank_a * ohm(1.0)) as f32,
            // 空と満充電の差が、ちょうど (1 − 残量)² の係数になる（s = 0 で (1 − 0)² = 1）
            drop_low_v: (habit.crank_a * (ohm(0.0) - ohm(1.0))) as f32,
            pass_v: crank_pass_v(temperature_c) as f32,
            kept: shortfall_kept(temperature_c, habit.drive_min) as f32,
            loss_per_h: (loss_per_day / 24.0) as f32,
            // 残量が半分のとき (1 − 残量)/残量 は1なので、そのときの値がちょうど係数になる
            exhaustion_v: exhaustion_drop_v(habit.crank_a, 0.5, temperature_c) as f32,
        }
    }
}

/// 残量 `soc` で始動したときの、いちばん低い電圧 (V)。
///
/// ```text
///   V = OCV − I·R − 分極 − 尽きる直前の落ち込み
/// ```
///
/// 電圧がいちばん低くなるのは始動の終わりなので、始動で減ったあとの残量 `s` で計算する。
/// [`cold_crank`](crate::patterns::cold_crank) の `min_voltage_v` と同じ値になる（テストあり）。
pub fn crank_v(c: &Common, w: &Climate, soc: f32) -> f32 {
    let s = (soc - c.crank_loss).max(0.0);
    let used = 1.0 - s;
    // 1行目からOCV、I·R、分極、尽きる直前の落ち込み。
    // 最後の max(1e-3) は、空のときに0で割らないため
    c.ocv_empty_v + c.ocv_span_v * s
        - (w.drop_full_v + w.drop_low_v * used * used)
        - c.polarization_v
        - w.exhaustion_v * used / s.max(1e-3)
}

/// 朝から次の朝まで進めたあとの残量。
///
/// `day` は0から数えた日付。7日ごとに区切り、はじめの `days_per_week` 日を乗る日とする。
pub fn next_morning(c: &Common, w: &Climate, soc: f32, day: u32) -> f32 {
    // 停める: 時間に比例して減る。空より下にはならない
    let park = |soc: f32, hours: f32| (soc - w.loss_per_h * hours).max(0.0);
    // 走る: 始動で減ってから、満充電までの足りない量（1 − 残量）が kept 倍に縮む
    let drive = |soc: f32| 1.0 - (1.0 - (soc - c.crank_loss).max(0.0)) * w.kept;
    if (day % 7) as f32 >= c.days_per_week { return park(soc, 24.0); }
    // 行き。走っている時間は停めている時間から引く
    let evening = park(drive(soc), DAY_OUT_H - c.drive_h);
    // 帰り。そのまま次の朝まで停める
    park(drive(evening), 24.0 - DAY_OUT_H - c.drive_h)
}

/// 何日目の朝に始動できなくなるか。1年もてば [`DAYS`]。
///
/// 始動できなくなったら、その日で終わる。寒い所や残量が少ない所ほど早く終わるので、
/// 計算の量は電池ごとに違う。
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
    // x = 0 が左端ちょうど、x = size−1 が右端ちょうどになるように等分する（y も同じ）

    /// 横 `x` 番目の気温 (℃)。
    pub fn temperature_at(&self, x: usize) -> f64 { self.between(self.temperature_c, x) }

    /// 縦 `y` 番目の、最初の残量。0が下。
    pub fn soc_at(&self, y: usize) -> f64 { self.between(self.soc, y) }

    fn between(&self, (lo, hi): (f64, f64), i: usize) -> f64 {
        lo + (hi - lo) * i as f64 / (self.size - 1) as f64
    }

    /// 全部の電池を計算する。横に進む順に並べる。
    ///
    /// 結果の `y·size + x` 番目が、気温 x、残量 y の電池の日数。GPU版の `fail_day` と
    /// 同じ並びなので、2つの配列を頭から順に比べれば答え合わせになる。
    pub fn run(&self, habit: &Habit) -> Vec<u32> {
        let c = Common::new(habit);
        // 気温が同じ電池は、同じ Climate を使い回す。512×512台でも求めるのは512回で済む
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

    // この計算は、既存の3つの計算を速くするために書き直したもの。
    // だから正しさは「元の計算と同じ答えになるか」で確かめる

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
                // 元の計算は「始動できる最後の日」、こちらは「できなくなる日」なので1日ずれる
                let last = p.last_startable_day(DAYS).map_or(0, |d| d + 1);
                assert_eq!(fail_day(&PARKED, temperature_c, initial_soc), last.min(DAYS));
            }
        }
    }

    #[test]
    fn driving_settles_where_short_trips_does() {
        let habit = Habit { drive_min: 15.0, days_per_week: 5, ..PARKED };
        let (c, w) = (Common::new(&habit), Climate::new(&habit, 25.0));
        // 10週間続ければ、残量はほぼ落ち着く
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
        // 24個前は、1段下（最初の残量が少ない側）の電池
        for i in 24..days.len() { assert!(days[i - 24] <= days[i], "下ほど早く切れる"); }
        let heavy = map.run(&Habit { dark_a: 0.10, ..PARKED });
        assert!(days.iter().zip(&heavy).all(|(a, b)| b <= a));
        assert!(days.iter().any(|&d| d == 0) && days.iter().any(|&d| d > 30));
    }
}
