//! 残量の推定くらべ: 正解を知っているシミュレーターで、4つの推定を競わせる。
//!
//! 実際の車では、ほんとうの残量は測れない。シミュレーターなら答えを知っているので、
//! 推定がどれだけ外れたかを1刻みごとに確かめられる。
//!
//! ```text
//!   車の使い方 → 正解役の電池 → 端子の電流と電圧 → センサーのずれとノイズ
//!   usage.rs     truth.rs            │                       │
//!                   │                                         ↓
//!                   │                          推定1〜4（belief.rs の電池を信じている）
//!                   ↓                                         ↓
//!              ほんとうの残量 ───────── 比べる ─────────→ 外れ
//! ```
//!
//! WebGPU版（`app/src/estimate/`）の参照実装。ファイルの名前はGPU側とそろえてある。
//!
//! ## 読む順番
//!
//! 1. [`usage`] — 2週間の出来事を刻みの列にする。
//! 2. [`truth`] — 正解役。推定を難しくする事情を、ここに足してある。
//! 3. [`belief`] — 推定器が信じている電池。正解役との違いの表がある。
//! 4. [`coulomb`] → [`rest_ocv`] → [`observer`] → [`kalman`] — 推定を1つずつ。
//! 5. このファイル — ずれの条件、調整の値、競わせる手順。
//!
//! ## なぜこの4つか
//!
//! 前に作った `pbacid_lab.html` には6つの推定があった。そのうち残量を当てるのは
//! 電流の積算、OCV＋Aitken、PIオブザーバ、EKFの4つで、頼る情報が1つずつ違う。
//! 残りの2つは別のものを当てるので入れていない（RLSは古さ、SOFは始動できるかどうか）。
//! 式はそのまま写さず、この電池に合わせて書き直した。
//!
//! ## 大群にして分かること
//!
//! 電流計のずれ、電池の古さなど、[`Case`] の7つのずれから2つを選んで横と縦に並べると、
//! 「どんな条件で外れるか」の地図になる。1点が1台で、どの電池もほかの電池の結果を
//! 使わないので、GPUで何万台も同時に計算できる（[`crate::fleet`] と同じ形）。
//!
//! 省略: 気温の変化、電流計の倍率のずれ、測る値の刻み（量子化）、満充電を見つけて
//! 残量を100%に合わせ直す処理。

pub mod belief;
pub mod coulomb;
pub mod kalman;
pub mod observer;
pub mod rest_ocv;
pub mod truth;
pub mod usage;

use crate::cell::BatteryParams;
use belief::{Belief, Seen};
use kalman::Kalman;
use observer::Observer;
use rest_ocv::RestOcv;
use truth::{Real, Truth};
use usage::{Moment, NOISE_V};

/// 競わせる推定の数。並びは、積算、休んだ電圧で直す、オブザーバ、EKF。
pub const METHODS: usize = 4;
/// ほんとうの、最初の残量（0〜1）。
pub const START_SOC: f32 = 0.70;

// ===== ずれの条件 =====

/// 1台ぶんのずれ。推定器はこの7つを知らない。
///
/// `repr(C)` で7つの小数が並ぶので、番号でも選べる（[`Case::to_array`]）。
/// 画面の「横軸」「縦軸」は、この番号で指定する。
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Case {
    /// 0: 電流計のずれ (A)。いつもこれだけ多く出る。
    pub current_offset_a: f32,
    /// 1: 電圧計とOCV表のずれ (V)。いつもこれだけ高く出る。
    pub voltage_offset_v: f32,
    /// 2: 最初の思い込みのずれ（残量、0〜1の割合）。
    pub start_error: f32,
    /// 3: 実際の容量。新品を1とする。
    pub health: f32,
    /// 4: 実際の内部抵抗。設計値を1とする。
    pub resistance: f32,
    /// 5: 充電を続けたときにたまる表面電荷 (V)。
    pub surface_v: f32,
    /// 6: 充電で入る割合（0〜1）。設計値は0.90。
    pub charge_in: f32,
}

/// ずれの範囲と、ふつうの大きさ。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Range {
    /// 地図の左端・下端の値。
    pub low: f32,
    /// 地図の右端・上端の値。
    pub high: f32,
    /// 地図の軸に選ばないときの値。
    pub usual: f32,
}

/// 7つのずれの範囲。[`Case`] と同じ順番。
///
/// どれも、違いが見えるように置いた仮定。センサーの2つは、公開されている車載用の
/// 測定IC（NXP MM912_637）のデータシートで大きさの見当をつけた。ICだけなら、電流は
/// 0.5µVまで（100µΩの抵抗で測ると5mA）、電圧は0.15%まで（12.6Vで約19mV）ずれる。
/// 実際には、測る抵抗や配線、OCV表の誤差も加わるので、範囲はそれより広く取った。
pub const RANGES: [Range; 7] = [
    Range { low: -0.05, high: 0.05, usual: 0.005 },
    Range { low: -0.03, high: 0.03, usual: 0.01 },
    Range { low: -0.30, high: 0.30, usual: 0.0 },
    Range { low: 0.50, high: 1.10, usual: 0.85 },
    Range { low: 1.0, high: 3.0, usual: 1.3 },
    Range { low: 0.0, high: 0.15, usual: 0.05 },
    Range { low: 0.80, high: 1.00, usual: 0.85 },
];

impl Case {
    /// 設計値のとおりの新品で、センサーにもずれがない。
    pub fn design() -> Self {
        Self {
            current_offset_a: 0.0,
            voltage_offset_v: 0.0,
            start_error: 0.0,
            health: 1.0,
            resistance: 1.0,
            surface_v: 0.0,
            charge_in: BatteryParams::automotive_12v().charge_efficiency as f32,
        }
    }

    /// どれも少しずつずれた、ふつうの電池（[`RANGES`] の `usual`）。
    pub fn usual() -> Self { Self::from_array(RANGES.map(|r| r.usual)) }

    /// 番号で選べる配列にする。
    pub fn to_array(self) -> [f32; 7] {
        [
            self.current_offset_a, self.voltage_offset_v, self.start_error, self.health,
            self.resistance, self.surface_v, self.charge_in,
        ]
    }

    /// 配列から戻す。
    pub fn from_array(a: [f32; 7]) -> Self {
        let [current_offset_a, voltage_offset_v, start_error, health, resistance, surface_v, charge_in] = a;
        Self { current_offset_a, voltage_offset_v, start_error, health, resistance, surface_v, charge_in }
    }
}

// ===== 調整の値 =====

/// 推定器の調整。直す強さと、電圧を使ってよいかの線引き。
///
/// `race.wgsl` の `Tuning` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Tuning {
    /// 休んだ電圧で直す: 電圧を平均する1区間の長さ (秒)。3区間そろうと直せる。
    pub rest_span_s: f32,
    /// 休んだ電圧で直す: これより電流が小さければ休みとみなす (A)。
    pub rest_a: f32,
    /// 休んだ電圧で直す: 3点の差がこれより小さければ、落ち着いたとみなす (V)。
    pub settled_v: f32,
    /// 休んだ電圧で直す: 差が縮む割合の上限。1に近いほど、ノイズに弱い先読みも許す。
    pub shrink_max: f32,
    /// 休んだ電圧で直す: 先読みしてよい電圧の幅 (V)。
    pub ahead_max_v: f32,
    /// オブザーバ: 差1Vにつき、1秒で残量をいくつ戻すか (1/(V·秒))。
    pub observer_p: f32,
    /// オブザーバ: 差の合計1V·秒につき、1秒で残量をいくつ戻すか (1/(V·秒²))。
    pub observer_i: f32,
    /// EKF: 最初の残量のあやしさ（標準偏差、0〜1の割合）。
    pub kalman_start: f32,
    /// EKF: 数えているだけで増える、残量のあやしさ（1秒あたりの標準偏差、1/√秒）。
    pub kalman_drift: f32,
    /// EKF: 分極の予想がどれくらい外れると見ておくか（標準偏差、V）。
    pub kalman_slow_v: f32,
    /// EKF: 電圧計のノイズ（標準偏差、V）。
    pub kalman_noise_v: f32,
}

impl Tuning {
    /// 選んだ値。
    ///
    /// 3つの推定を公平に比べるため、同じ条件で選んだ。7つのずれを [`RANGES`] の中で
    /// でたらめに変えた96台を、3つの使い方で2週間走らせ、2日目からの「その日いちばんの
    /// 外れ」の平均が小さくなる値を探した（`cargo run --release --example tune_estimators`）。
    ///
    /// EKFの2つの値は、いっしょに大きくしても小さくしても、外れがほとんど変わらない
    /// （`1e-5` と10mV、`3e-5` と40mV、`1e-4` と80mVがほぼ同点）。効くのは2つの比、つまり
    /// 「数えた残量と電圧の、どちらを疑うか」だから。ここでは真ん中の組を選んだ。
    ///
    /// ずれの範囲や電池の式が変われば、いちばんよい値も変わる。どの電池にも合う値ではない。
    /// 実際、分極の式を直したとき（小さい電流の分極が大きくなった）に、休んだ電圧の1区間は
    /// 60分から90分に変わった。走ったあとに残る分極が消えるまで、長く待つほうがよくなったため。
    pub fn chosen() -> Self {
        Self {
            rest_span_s: 5400.0,
            rest_a: 0.5,
            settled_v: 0.008,
            shrink_max: 0.8,
            ahead_max_v: 0.04,
            observer_p: 1.0 / (8.0 * 3600.0), // 差が約3分の1に縮むまで8時間
            observer_i: 0.0,
            kalman_start: 0.15,
            kalman_drift: 3e-5, // 1時間で約0.2ポイント、1日で約0.9ポイント
            kalman_slow_v: 0.04,
            kalman_noise_v: NOISE_V as f32,
        }
    }
}

/// 全部の電池で共通の決まり。このままの並びでGPUへ送る。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Rules {
    /// 正解役の係数。
    pub real: Real,
    /// 推定器が信じている電池。
    pub belief: Belief,
    /// 推定器の調整。
    pub tuning: Tuning,
}

impl Rules {
    /// 設計値と、`tuning` の調整。
    pub fn new(tuning: Tuning) -> Self {
        let real = Real::new();
        Self { real, belief: Belief::new(&real), tuning }
    }
}

// ===== 競わせる =====

/// 1台ぶんの途中の状態。正解役と4つの推定が、同じ電池を見ている。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Racer {
    /// 正解役。
    pub truth: Truth,
    /// 推定1: 電流の積算（残量だけ）。
    pub counted: f32,
    /// 推定2: 休んだ電圧で直す。
    pub rest: RestOcv,
    /// 推定3: オブザーバ。
    pub observer: Observer,
    /// 推定4: EKF。
    pub kalman: Kalman,
}

impl Racer {
    /// 出発点。4つとも、同じまちがった思い込みから始める。
    pub fn new(rules: &Rules, case: &Case) -> Self {
        let guess = (START_SOC + case.start_error).clamp(0.0, 1.0);
        Self {
            truth: Truth::rested(START_SOC),
            counted: guess,
            rest: RestOcv::new(guess),
            observer: Observer::new(guess),
            kalman: Kalman::new(&rules.tuning, guess),
        }
    }

    /// 1刻み進める。
    pub fn step(&self, rules: &Rules, case: &Case, m: &Moment) -> Self {
        let (truth, end) = truth::step(&rules.real, case, self.truth, m);
        // センサーを通す。ここから先、推定器にはほんとうの値が見えない
        let seen = Seen {
            current_a: end.current_a + case.current_offset_a + m.noise_a,
            voltage_v: end.voltage_v + case.voltage_offset_v + m.noise_v,
            dt_s: m.dt_s,
            keep_slow: m.keep_slow,
        };
        let (b, t) = (&rules.belief, &rules.tuning);
        Self {
            truth,
            counted: coulomb::step(b, self.counted, &seen),
            rest: rest_ocv::step(b, t, self.rest, &seen),
            observer: observer::step(b, t, self.observer, &seen),
            kalman: kalman::step(b, t, self.kalman, &seen),
        }
    }

    /// 4つの推定の、いまの残量。
    pub fn guesses(&self) -> [f32; METHODS] {
        [self.counted, self.rest.soc, self.observer.soc, self.kalman.soc]
    }

    /// 1日ぶん進め、4つの推定それぞれの「その日いちばんの外れ」を返す。
    ///
    /// 外れは 推定 − ほんとう。プラスなら、実際より多く見積もっている。始動できない電池を
    /// 「まだある」と言ってしまう、困るほうの外れになる。
    pub fn day(&mut self, rules: &Rules, case: &Case, moments: &[Moment]) -> [f32; METHODS] {
        let mut worst = [0.0f32; METHODS];
        for m in moments {
            *self = self.step(rules, case, m);
            for (w, guess) in worst.iter_mut().zip(self.guesses()) {
                let miss = guess - self.truth.soc;
                if miss.abs() > w.abs() { *w = miss; }
            }
        }
        worst
    }
}

// ===== 地図 =====

/// 7つのずれのうち2つを、横と縦に並べた地図。1点が電池1台。
///
/// 場所 (x, y) のずれは `corner + across × x + up × y`。軸に選ばなかったずれは、
/// `across` と `up` が0なので、どこでも同じ値になる。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Field {
    /// 左下の電池のずれ。
    pub corner: [f32; 7],
    /// 右へ1台進むと変わる分。
    pub across: [f32; 7],
    /// 上へ1台進むと変わる分。
    pub up: [f32; 7],
}

impl Field {
    /// 一辺 `size` 台の地図。`x_axis` と `y_axis` はずれの番号（0〜6）で、違うものを選ぶ。
    /// 軸に選ばなかったずれは `base` の値になる。
    pub fn new(size: usize, x_axis: usize, y_axis: usize, base: Case) -> Self {
        let mut f = Self { corner: base.to_array(), across: [0.0; 7], up: [0.0; 7] };
        for (axis, step) in [(x_axis, &mut f.across), (y_axis, &mut f.up)] {
            let r = RANGES[axis];
            f.corner[axis] = r.low;
            step[axis] = (r.high - r.low) / (size - 1) as f32;
        }
        f
    }

    /// 場所 (x, y) の電池のずれ。
    pub fn case_at(&self, x: usize, y: usize) -> Case {
        Case::from_array(std::array::from_fn(|i| {
            self.corner[i] + self.across[i] * x as f32 + self.up[i] * y as f32
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use usage::Usage;

    /// 2週間走らせ、日ごと、推定ごとの、いちばんの外れ（ポイント）を返す。
    fn race(usage: Usage, case: Case) -> Vec<[f32; METHODS]> {
        let (rules, diary) = (Rules::new(Tuning::chosen()), usage.diary());
        let mut racer = Racer::new(&rules, &case);
        diary.days.windows(2)
            .map(|w| racer.day(&rules, &case, &diary.moments[w[0] as usize..w[1] as usize]))
            .map(|day| day.map(|miss| miss * 100.0))
            .collect()
    }

    /// 最後の1週間で、いちばん大きな外れ（ポイント、符号なし）。
    fn last_week(usage: Usage, case: Case) -> [f32; METHODS] {
        let days = race(usage, case);
        std::array::from_fn(|i| days[7..].iter().map(|d| d[i].abs()).fold(0.0, f32::max))
    }

    #[test]
    fn everyone_is_close_when_nothing_is_wrong() {
        for usage in Usage::ALL {
            for miss in last_week(usage, Case::design()) { assert!(miss < 2.5, "{usage:?}: {miss}"); }
        }
    }

    // ここから下の6つは、画面の「分かったこと」に書いた結論。係数や調整を変えて
    // 結論が変わったら、ここで止まるので、文章も直す

    #[test]
    fn counting_alone_cannot_forget_a_mistake() {
        let wrong_start = Case { start_error: 0.3, ..Case::usual() };
        let leaky_sensor = Case { current_offset_a: 0.05, ..Case::usual() };
        for case in [wrong_start, leaky_sensor] {
            let [counted, rest, observer, kalman] = last_week(Usage::Parked, case);
            assert!(counted > 20.0, "積算 {counted}");
            for miss in [rest, observer, kalman] { assert!(miss < 5.0, "電圧も見る推定 {miss}"); }
        }
    }

    #[test]
    fn voltage_error_goes_straight_through_the_other_three() {
        let high = Case { voltage_offset_v: 0.03, ..Case::design() };
        let [counted, rest, observer, kalman] = last_week(Usage::Parked, high);
        assert!(counted < 2.5, "積算は電圧を見ない: {counted}");
        for miss in [rest, observer, kalman] { assert!((2.5..4.0).contains(&miss), "約3ポイント: {miss}"); }
    }

    #[test]
    fn rest_ocv_needs_a_long_rest() {
        // 1区間を2時間にすると、直すのに6時間の休みが要る。4時間半しか休まない車では一度も直せない
        let case = Case { current_offset_a: 0.05, ..Case::design() };
        let diary = Usage::Delivery.diary();
        let slow = Rules::new(Tuning { rest_span_s: 7200.0, ..Tuning::chosen() });
        let mut racer = Racer::new(&slow, &case);
        for m in &diary.moments { racer = racer.step(&slow, &case, m); }
        assert_eq!(racer.rest.soc, racer.counted, "積算とまったく同じ");
        let [counted, rest, ..] = last_week(Usage::Delivery, case);
        assert!(rest < 6.0 && counted > 20.0, "1時間半ずつなら、ぎりぎり間に合う: {rest}");
    }

    #[test]
    fn kalman_recovers_first() {
        // 2日目の外れ。EKFは最初の静かな電圧で直し、オブザーバは時間をかけて直す
        let day2 = race(Usage::Commute, Case { start_error: -0.3, ..Case::design() })[1];
        assert!(day2[3].abs() < 1.0 && day2[2].abs() > 1.0 && day2[0].abs() > 25.0, "{day2:?}");
    }

    #[test]
    fn kalman_is_fooled_by_an_aged_battery() {
        // 内部抵抗が3倍の電池で配達する。荷下ろし中の低い電圧を「残量が少ない」と読む
        let aged = Case { resistance: 3.0, ..Case::design() };
        let [counted, rest, observer, kalman] = last_week(Usage::Delivery, aged);
        assert!(kalman > 10.0 && observer < 6.0 && rest < 2.5 && counted < 2.5, "EKF {kalman}");
    }

    #[test]
    fn surface_charge_fools_the_always_on_estimators() {
        // 走ったあとの高い電圧を、残量が増えたと読む。4時間半待って先読みする方法は影響が小さい
        let shiny = Case { surface_v: 0.15, ..Case::design() };
        let [counted, rest, observer, kalman] = last_week(Usage::Commute, shiny);
        assert!(observer > 4.5 && kalman > 4.5 && rest < 3.5 && counted < 2.5, "{rest} {observer} {kalman}");
    }

    #[test]
    fn field_puts_the_chosen_errors_on_the_axes() {
        let f = Field::new(5, 0, 3, Case::usual());
        let (a, b) = (f.case_at(0, 0), f.case_at(4, 4));
        assert!((a.current_offset_a + 0.05).abs() < 1e-6 && (b.current_offset_a - 0.05).abs() < 1e-6);
        assert!((a.health - 0.5).abs() < 1e-6 && (b.health - 1.1).abs() < 1e-6);
        assert_eq!(a.surface_v, Case::usual().surface_v, "選ばなかったずれは変わらない");
    }
}
