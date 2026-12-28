//! 何年目の冬に始動できなくなるか: 大群に、季節の気温と劣化を足す。
//!
//! WebGPU版（`app/src/winters/winters.wgsl`）の参照実装。先に [`crate::fleet`] を読むと早い。
//! 1日の暮らしは同じで、変わるのは3つだけ。
//!
//! ```text
//!                 fleet.rs              ここ
//!  気温           1年じゅう同じ         週ごとに変わる（places.rs の平年値）
//!  劣化           なし                  細かい硫酸鉛が、毎日すこしずつ硬くなる
//!  続ける長さ     1年                   10年、または始動できなくなるまで
//! ```
//!
//! 地図は、横が場所（寒い順に7か所）、縦が片道の走行時間。
//!
//! ```text
//!  片道の走行（y）
//!   60分 ^ □ □ □ □ …
//!        | □ □ □ □ …
//!    0分 +----------> 場所（x）  旭川 … 那覇
//! ```
//!
//! ## 劣化の入れ方
//!
//! [`crate::patterns::sulfation`] の3つの箱を、毎日の暮らしの中で動かす。
//!
//! ```text
//!   充電された分 ──放電──> 細かい硫酸鉛 ──日がたつ──> 硬い硫酸鉛
//!        ^                    |                        （戻らない）
//!        └───────充電─────────┘
//! ```
//!
//! 硬くなった分だけ、満充電にしても残量の上限が下がる。残量が減れば、始動の電圧も下がる。
//! だから「劣化すると電圧がいくら下がるか」という新しい係数は要らない。本体の式にある
//! 残量の効き方（OCV、内部抵抗、尽きる直前の落ち込み）が、そのまま劣化の効き方になる。
//!
//! 走る時間が短い車ほど満充電に戻らず、細かい硫酸鉛がいつも残っている。それが硬くなって、
//! 上限が下がり、冬の朝に合否の目安を割る。これが地図に見える境目。
//!
//! ## 何が測定で、何が仮定か
//!
//! | 使うもの | 出どころ |
//! |---|---|
//! | 寒さで電圧が下がる大きさ | 測定に合わせた式（[`crate::measured::crank`]） |
//! | 季節の気温 | 気象庁の平年値（[`places`](super::places)） |
//! | 始動の合否の目安 | 整備資料の表（[`crate::patterns::crank_pass_v`]） |
//! | 硬くなる速さ [`HARDEN_DAYS`] | **仮定**。6つの現象の「サルフェーション」と同じ値 |
//! | 10℃で2倍速く硬くなる | **仮定**。同じ |
//! | 走行中の充電の入り方 | 古くからの目安（[`crate::patterns::short_trips`]） |
//! | 朝の電池の温度 = その日の最低気温 | **仮定** |
//! | 4月に新品を載せる | **仮定** |
//!
//! ## 寿命の統計と比べる
//!
//! 速さの仮定は、始動用電池の寿命の統計と桁が合うかで確かめた。米国の業界団体BCIの2010年の
//! 調査では、交換された電池の年齢は平均55か月（寒い北部59か月、暑い南部47か月。
//! Battery University BU-806aより）。米国の片道の通勤時間は同じ年に平均25.3分（国勢調査局）。
//!
//! ここの式で、片道25分、週5日、暗電流30mAとすると、7か所の平均は44か月。寿命の数字に
//! 合わせて係数を動かしてはいないが、2割ほど短いだけで済んだ。暑いほど短い向きも同じだが、
//! 差は調査より小さい（札幌45か月、那覇41か月）。
//!
//! 寒さの式を直す前の形に戻すと、同じ車が旭川では2年目の12月に切れる（直した式では4年目の
//! 12月）。寒さの効きを大きく見積もると、北の電池が短命になり、調査とは逆の向きになる。
//!
//! 統計には、いろいろな乗り方と、サルフェーションではない壊れ方が混ざっている。桁が合った
//! ことは、式が正しい証拠にはならない。
//!
//! ## 省略
//!
//! - **格子の腐食、活物質の脱落、水の減り**。実物はいつも満充電でも、これらで寿命が来る。
//!   だから地図の「10年もつ」は「サルフェーションでは切れない」という意味でしかない。
//! - 日ごとの寒暖と、年ごとの違い。寒波は [`Life::snap_c`] で、毎朝を同じだけ冷やして試す。
//! - 寒い朝にエンジンが重くなって、始動の電流が増えること。
//! - 長い時間の充電で、硬くなった分が少し戻ること。

use super::places::{weather, FIRST_MONTH, WEEKS_PER_YEAR};
use super::{crank_v, Climate, Common, Habit, DAY_OUT_H};
use crate::patterns::short_trips::shortfall_kept;

/// 計算する年数。
pub const YEARS: u32 = 10;
/// 計算する週の数。
pub const WEEKS: u32 = YEARS * WEEKS_PER_YEAR;
/// 計算する日数。
pub const DAYS: u32 = WEEKS * 7;

/// 25℃で、細かい硫酸鉛が硬くなる時定数 (日)。仮定値。
///
/// 90日は「戻せる硫酸鉛を90日放っておくと、37%だけが細かいまま残る」という意味。
/// `web/patterns.html` のサルフェーションの、最初の値と同じ。
pub const HARDEN_DAYS: f64 = 90.0;

/// 地図のどの電池にも共通の暮らし方。
#[derive(Debug, Clone, Copy)]
pub struct Life {
    /// 車の使い方。`drive_min` は使わない（地図の縦の軸が決める）。
    pub habit: Habit,
    /// 毎朝の気温を、平年の最低気温から何℃下げるか。0なら平年どおり。
    pub snap_c: f64,
    /// 25℃で硬くなる時定数 (日)。
    pub harden_days: f64,
}

/// ある場所の、ある週の値。気温で決まる。
///
/// 小数8つで32バイト。並びは `winters.wgsl` の `Week` と同じ。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Week {
    /// 始動、放置、走行の値。始動の3つ（電圧降下など）は朝の最低気温、残りは平均気温で求める。
    /// `kept` は走行時間で変わるので、[`Week::for_drive`] が埋めるまでは1。
    pub air: Climate,
    /// 1時間走ると、満充電までの足りない量が縮む速さ (1/時間)。寒いほど小さい。
    pub charge_per_h: f32,
    /// 1日で、細かい硫酸鉛の何割が硬くなるか。暑いほど大きい。
    pub harden: f32,
}

impl Week {
    /// 場所 `place`（[`places::PLACES`](super::places::PLACES) の番号、小数でよい）の
    /// `week` 週目（0が4月の初め、51が3月の終わり）の値。
    pub fn new(life: &Life, place: f64, week: u32) -> Self {
        let w = weather(place, week);
        let parked = Habit { drive_min: 0.0, ..life.habit }; // 走行の分は、下の for_drive が足す
        let morning = Climate::new(&parked, w.low_c - life.snap_c);
        let day = Climate::new(&parked, w.mean_c);
        // 10℃上がるごとに2倍速く硬くなる（patterns/sulfation.rs と同じ）
        let speed = 2f64.powf((w.mean_c - 25.0) / 10.0);
        Self {
            // `..morning` は「書いていない項目は morning と同じ」という書き方
            air: Climate { kept: day.kept, loss_per_h: day.loss_per_h, ..morning },
            // 足りない量は exp(−速さ × 時間) 倍に縮むので、60分の値から速さを逆算する
            charge_per_h: -shortfall_kept(w.mean_c, 60.0).ln() as f32,
            harden: (1.0 - (-speed / life.harden_days).exp()) as f32,
        }
    }

    /// 片道 `drive_h` 時間の車の値にする。
    ///
    /// 走行時間は地図の行ごとに違うので、場所と週の表には入れておけない。
    /// 指数関数は重いが、週に1回だけなので気にならない。
    pub fn for_drive(self, drive_h: f32) -> Self {
        Self { air: Climate { kept: (-self.charge_per_h * drive_h).exp(), ..self.air }, ..self }
    }
}

/// 極板の状態。新品の容量を1とする。残り（1 − 2つの合計）が、充電で戻せる硫酸鉛。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    /// 充電された割合。新品の満充電なら1。[`crank_v`] に渡す残量はこの値。
    pub charged: f32,
    /// 硬くなって戻らない割合。`1 − hard` が、満充電にしたときに使える容量。
    pub hard: f32,
}

impl Plate {
    /// 満充電の新品。
    pub const NEW: Plate = Plate { charged: 1.0, hard: 0.0 };
}

/// 朝から次の朝まで進める。
///
/// [`super::next_morning`] との違いは、満充電が「1」ではなく「1 − 硬くなった分」になることと、
/// 1日の終わりに硬くなる分を足すこと。
pub fn next_morning(c: &Common, w: &Week, p: Plate, day: u32) -> Plate {
    let full = 1.0 - p.hard;
    let park = |s: f32, hours: f32| (s - w.air.loss_per_h * hours).max(0.0);
    // 充電が入るのは、足りない量のうち戻せる分だけ
    let drive = |s: f32| full - (full - (s - c.crank_loss).max(0.0)) * w.air.kept;
    let charged = if (day % 7) as f32 >= c.days_per_week {
        park(p.charged, 24.0)
    } else {
        let evening = park(drive(p.charged), DAY_OUT_H - c.drive_h);
        park(drive(evening), 24.0 - DAY_OUT_H - c.drive_h)
    };
    // 次の朝に残っている細かい硫酸鉛（full − charged）の一部が硬くなる。
    // 充電された分は減らないので、charged はそのまま
    Plate { charged, hard: p.hard + (full - charged) * w.harden }
}

/// 1台を新品から進め、始動できなくなる朝が来るまでの日数を返す。10年もてば [`DAYS`]。
///
/// `year` は1年ぶんの週の表。`each_week` は週の初めの朝ごとに呼ばれ、状態とその週の値を受け取る
/// （グラフ用。要らなければ何もしない関数を渡す）。
pub fn first_fail_day(c: &Common, year: &[Week], mut each_week: impl FnMut(Plate, &Week)) -> u32 {
    let mut p = Plate::NEW;
    for week in 0..WEEKS {
        let w = year[(week % WEEKS_PER_YEAR) as usize].for_drive(c.drive_h);
        each_week(p, &w);
        for day in week * 7..week * 7 + 7 {
            if crank_v(c, &w.air, p.charged) < w.air.pass_v { return day; }
            p = next_morning(c, &w, p, day);
        }
    }
    DAYS
}

/// 日数を「何年目の何月か」に直す。年は1から、月は1〜12。
///
/// 4月に始めるので、同じ「n年目」の中に、秋、冬、春がひと続きで入る。
pub fn year_and_month(day: u32) -> (u32, u32) {
    let days_per_year = WEEKS_PER_YEAR * 7;
    let month = day % days_per_year * 12 / days_per_year;
    (day / days_per_year + 1, (FIRST_MONTH + month) % 12 + 1)
}

/// 地図の範囲とマス数。1マスが電池1台。横はいつも [`places::PLACES`](super::places::PLACES) の全体。
#[derive(Debug, Clone, Copy)]
pub struct Map {
    /// 横と縦のマス数。
    pub size: usize,
    /// 下端と上端の、片道の走行時間 (分)。
    pub drive_min: (f64, f64),
}

impl Map {
    /// 横 `x` 番目の場所。0が旭川、右端が那覇。
    pub fn place_at(&self, x: usize) -> f64 {
        (super::places::PLACES.len() - 1) as f64 * x as f64 / (self.size - 1) as f64
    }

    /// 縦 `y` 番目の、片道の走行時間 (時間)。0が下。
    ///
    /// GPUと同じ答えにするため、32ビットの小数で、`winters.wgsl` と同じ順に計算する。
    pub fn drive_h_at(&self, y: usize) -> f32 {
        let [low, high] = [self.drive_min.0, self.drive_min.1].map(|m| (m / 60.0) as f32);
        low + (high - low) * y as f32 / (self.size - 1) as f32
    }

    /// 場所と週の表。`週 × size + x` の順に並べ、このままGPUへ送る。
    pub fn weeks(&self, life: &Life) -> Vec<Week> {
        (0..WEEKS_PER_YEAR)
            .flat_map(|week| (0..self.size).map(move |x| Week::new(life, self.place_at(x), week)))
            .collect()
    }

    /// 全部の電池を計算する。並びは [`super::Map::run`] と同じで、結果の `y·size + x` 番目。
    pub fn run(&self, life: &Life) -> Vec<u32> {
        let weeks = self.weeks(life);
        let common = Common::new(&life.habit);
        // 1台ごとに週の表をとびとびに読むと遅いので、場所ごとに1年ぶんをまとめておく
        let years: Vec<Vec<Week>> = (0..self.size)
            .map(|x| weeks.iter().skip(x).step_by(self.size).copied().collect())
            .collect();
        (0..self.size)
            .flat_map(|y| {
                let c = Common { drive_h: self.drive_h_at(y), ..common };
                years.iter().map(move |year| first_fail_day(&c, year, |_, _| {}))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::PLACES;
    use super::*;

    /// 週5日乗る、暗電流30mAの車。ちょい乗りの計算と同じ。
    const COMMUTER: Life = Life {
        habit: Habit { dark_a: 0.03, crank_a: 150.0, drive_min: 0.0, days_per_week: 5 },
        snap_c: 0.0,
        harden_days: HARDEN_DAYS,
    };

    fn year(life: &Life, place: f64) -> Vec<Week> {
        (0..WEEKS_PER_YEAR).map(|w| Week::new(life, place, w)).collect()
    }

    fn fail_day(life: &Life, place: f64, drive_min: f32) -> u32 {
        let c = Common { drive_h: drive_min / 60.0, ..Common::new(&life.habit) };
        first_fail_day(&c, &year(life, place), |_, _| {})
    }

    /// 月数に直す。1年は364日。
    fn months(day: u32) -> f64 { day as f64 / 364.0 * 12.0 }

    #[test]
    fn without_hardening_one_day_is_the_same_as_the_simple_fleet() {
        // 硬くならないようにすれば、1日の動きは fleet.rs の計算と同じはず
        let life = Life { harden_days: 1e12, ..COMMUTER };
        for drive_min in [0.0, 15.0, 60.0] {
            let habit = Habit { drive_min, ..life.habit };
            let c = Common::new(&habit);
            let w = Week::new(&life, 3.0, 40).for_drive(c.drive_h);
            let simple = Climate::new(&habit, weather(3.0, 40).mean_c);
            for day in 0..7 {
                let after = next_morning(&c, &w, Plate { charged: 0.8, hard: 0.0 }, day);
                assert!((after.charged - super::super::next_morning(&c, &simple, 0.8, day)).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn morning_uses_the_low_and_the_day_uses_the_mean() {
        let life = Life { snap_c: 5.0, ..COMMUTER };
        let (w, t) = (Week::new(&life, 0.0, 41), weather(0.0, 41));
        let morning = Climate::new(&life.habit, t.low_c - 5.0);
        assert_eq!(w.air.drop_full_v, morning.drop_full_v);
        assert_eq!(w.air.pass_v, morning.pass_v);
        assert_eq!(w.air.loss_per_h, Climate::new(&life.habit, t.mean_c).loss_per_h);
        assert_eq!(w.harden, Week::new(&COMMUTER, 0.0, 41).harden, "寒波は、硬くなる速さを変えない");
    }

    #[test]
    fn parts_never_exceed_the_whole_and_hard_never_shrinks() {
        let c = Common { drive_h: 0.4, ..Common::new(&COMMUTER.habit) };
        let mut hard = 0.0;
        first_fail_day(&c, &year(&COMMUTER, 6.0), |p, _| {
            assert!(p.charged >= 0.0 && p.charged + p.hard <= 1.0 + 1e-5);
            assert!(p.hard >= hard, "硬くなった分は戻らない");
            hard = p.hard;
        });
        assert!(hard > 0.3, "切れるころには、容量の3割以上を失っている: {hard}");
    }

    #[test]
    fn longer_drives_last_longer_and_cold_snaps_shorten() {
        for place in 0..PLACES.len() {
            let days = [5.0, 15.0, 25.0, 40.0, 60.0].map(|m| fail_day(&COMMUTER, place as f64, m));
            assert!(days.windows(2).all(|d| d[0] <= d[1]), "{days:?}");
            let snap = Life { snap_c: 10.0, ..COMMUTER };
            assert!(fail_day(&snap, place as f64, 25.0) <= days[2]);
        }
    }

    #[test]
    fn lifetime_is_the_right_order_against_the_statistics() {
        // 説明の「寿命の統計と比べる」の数字。寿命に合わせて係数を決めたのではない
        let each: Vec<f64> =
            (0..PLACES.len()).map(|p| months(fail_day(&COMMUTER, p as f64, 25.0))).collect();
        let mean = each.iter().sum::<f64>() / each.len() as f64;
        assert_eq!(mean.round(), 44.0, "{each:?}");
        assert_eq!([each[1].round(), each[6].round()], [45.0, 41.0], "札幌、那覇");
        assert!((mean / 55.0 - 1.0).abs() < 0.25, "調査の55か月と、2割ほどの違い");
    }

    #[test]
    fn most_commuters_fail_in_the_cold_half_of_the_year() {
        let map = Map { size: 25, drive_min: (10.0, 60.0) };
        let failed: Vec<u32> = map.run(&COMMUTER).into_iter().filter(|&d| d < DAYS).collect();
        let cold = failed.iter().filter(|&&d| !(4..=9).contains(&year_and_month(d).1)).count();
        let share = cold as f64 / failed.len() as f64;
        assert!(share > 0.85, "10月から3月に切れる割合 {share}");
    }

    #[test]
    fn calendar_starts_in_april() {
        assert_eq!(year_and_month(0), (1, 4));
        assert_eq!(year_and_month(41 * 7 + 3), (1, 1), "1月のまん中は、まだ1年目");
        assert_eq!(year_and_month(364), (2, 4));
        assert_eq!(year_and_month(DAYS - 1), (10, 3));
    }

    #[test]
    fn map_matches_one_by_one() {
        let map = Map { size: 13, drive_min: (0.0, 60.0) };
        let days = map.run(&COMMUTER);
        // 13マスなら、1つおきがちょうど7か所にあたる
        for (x, y) in [(0, 4), (6, 5), (12, 12)] {
            let drive_min = map.drive_h_at(y) * 60.0;
            assert_eq!(days[y * 13 + x], fail_day(&COMMUTER, x as f64 / 2.0, drive_min));
        }
    }
}
