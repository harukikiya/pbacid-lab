//! 車の使い方を、時間の順に並んだ「刻み」の列に直す。
//!
//! 残量の推定は、電流と電圧を何千回も読みながら少しずつ進む。そこで先に2週間ぶんの
//! 出来事を並べておき、どの電池にも同じ列を順番に読ませる。
//!
//! ```text
//!  停める(60秒) 停める(60秒) … 始動(1秒)×3  走る(60秒)×5  エンジンを止める(20秒)×2 …
//!     刻み0        刻み1
//! ```
//!
//! 刻みの長さは、電圧の変わりかたに合わせる。始動は1秒、停めているあいだは1〜10分。
//! 車載のセンサーも、停めているあいだは眠り、ときどき起きて測るだけにして電気を節約する。
//!
//! 電池ごとに変わらない値（指数関数の要る割合、ノイズ、自己放電）は、ここで1回だけ計算して
//! 刻みに書いておく。すると電池ごとの計算は、足し算、掛け算、割り算だけになる。
//! GPUにもこの列をそのまま送るので、CPUとGPUで指数関数や乱数の答えがずれる心配もない。
//!
//! ## 仮定
//!
//! 走る時間、止まる回数、流れる電流は、違いが見えるように置いた仮の値。
//! 始動の150Aと3秒、暗電流の30mAは、ほかの計算（[`crate::patterns`]）と同じ。
//!
//! 省略: 気温の変化（ずっと25℃）、走行中の電装品の増減、発電機の細かな制御。

use super::truth::{SURFACE_BUILD_S, SURFACE_FADE_S};
use crate::cell::BatteryParams;
use crate::patterns::cold_crank::CRANK_S;
use crate::patterns::parked::self_discharge_per_day;

/// 計算する日数。
pub const DAYS: u32 = 14;
/// 気温 (℃)。2週間ずっと同じとする。
pub const TEMPERATURE_C: f64 = 25.0;
/// 停めているあいだの暗電流 (A)。
const DARK_A: f64 = 0.03;
/// 始動の電流 (A)。
const CRANK_A: f64 = 150.0;
/// エンジンを止めているあいだに、電池が電装品へ流す電流 (A)。仮定値。
const STOP_A: f64 = 20.0;
/// 電流計のノイズの大きさ（標準偏差、A）。仮定値。
const NOISE_A: f64 = 0.05;
/// 電圧計のノイズの大きさ（標準偏差、V）。仮定値。
pub const NOISE_V: f64 = 0.003;

/// 1刻みぶんの出来事。どの電池にも共通。
///
/// `repr(C)` で書いた順に並べ、そのままGPUへ送る。`truth.wgsl` の `Moment` と
/// 同じ順番にしておく。全部4バイトの小数で、1つは36バイト。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Moment {
    /// 刻みの長さ (秒)。
    pub dt_s: f32,
    /// 電池から出る電流 (A)。発電機が動いているあいだは使わない（電池が決める）。
    pub load_a: f32,
    /// 発電機が動いていれば1、いなければ0。
    pub engine: f32,
    /// この刻みの自己放電で減る残量（0〜1の割合）。電池の中で減るので、電流計には映らない。
    pub leak: f32,
    /// 速い分極が、この刻みのあとに何割残るか。
    pub keep_fast: f32,
    /// 遅い分極が、この刻みのあとに何割残るか。
    pub keep_slow: f32,
    /// 表面電荷が、この刻みのあとに何割残るか（充電中は、行き先までの差が何割残るか）。
    pub keep_surface: f32,
    /// 電流計のノイズ (A)。
    pub noise_a: f32,
    /// 電圧計のノイズ (V)。
    pub noise_v: f32,
}

/// 車の使い方。1日めは木曜で、2週間の最後の日が平日になる。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    /// 平日だけ、朝8時と夕方18時に20分ずつ走る。夜と週末にゆっくり休む。
    Commute,
    /// 配達。2時間ごとに80分走り、途中で3回、3分ずつ荷物を下ろす（電装品はつけたまま）。
    /// 休みは30分ずつと、夜の4時間半だけ。
    Delivery,
    /// 2週間ずっと停めておく。
    Parked,
}

/// 2週間ぶんの刻み。
pub struct Diary {
    /// 時間の順に並んだ刻み。
    pub moments: Vec<Moment>,
    /// 各日の最初の刻みの番号。最後に全体の個数を足してあるので、
    /// `days[d]..days[d + 1]` が `d` 日目の範囲になる。
    pub days: Vec<u32>,
}

impl Usage {
    /// 選べる使い方。番号（0、1、2）は画面からの指定に使う。
    pub const ALL: [Usage; 3] = [Usage::Commute, Usage::Delivery, Usage::Parked];

    /// 2週間ぶんの刻みを作る。
    pub fn diary(self) -> Diary {
        let mut w = Writer { moments: vec![], clock_s: 0.0, seed: 1 };
        let mut days = vec![0];
        for day in 0..DAYS {
            w.clock_s = 0.0;
            let weekend = (day + 3) % 7 >= 5; // 木曜が3。土曜が5、日曜が6
            match self {
                Usage::Commute if !weekend => for hour in [8.0, 18.0] {
                    w.park_until(hour);
                    w.trip(20, 3, 40.0);
                },
                Usage::Delivery => for i in 0..10 {
                    w.park_until(2.0 * i as f64);
                    w.trip(80, 3, 180.0);
                },
                _ => {}
            }
            w.park_until(24.0);
            days.push(w.moments.len() as u32);
        }
        Diary { moments: w.moments, days }
    }
}

/// 刻みを書き足していく係。
struct Writer {
    moments: Vec<Moment>,
    /// その日の0時からの秒数。
    clock_s: f64,
    /// 乱数の種。同じ種から始めるので、何度作っても同じノイズになる。
    seed: u32,
}

impl Writer {
    /// 1刻み書き足す。
    fn push(&mut self, dt_s: f64, load_a: f64, engine: bool) {
        let p = BatteryParams::automotive_12v();
        // 時定数 tau の1次遅れは、dt 秒で exp(−dt/tau) 倍に縮む（cell.rs の step と同じ）
        let keep = |tau_s: f64| (-dt_s / tau_s).exp() as f32;
        let noise_a = (self.random() * NOISE_A) as f32;
        let noise_v = (self.random() * NOISE_V) as f32;
        self.moments.push(Moment {
            dt_s: dt_s as f32,
            load_a: load_a as f32,
            engine: if engine { 1.0 } else { 0.0 },
            leak: (self_discharge_per_day(TEMPERATURE_C) * dt_s / 86_400.0) as f32,
            keep_fast: keep(p.polarization_fast_tau_s),
            keep_slow: keep(p.relaxation_tau_s),
            keep_surface: keep(if engine { SURFACE_BUILD_S } else { SURFACE_FADE_S }),
            noise_a,
            noise_v,
        });
        self.clock_s += dt_s;
    }

    /// 平均0、標準偏差1の乱数。
    ///
    /// 0〜1の一様な乱数を12個足して6を引くと、標準偏差がちょうど1の、つりがね形に近い
    /// ばらつきになる。種から次の種を作る式は、線形合同法（決まった掛け算と足し算）。
    fn random(&mut self) -> f64 {
        let mut sum = 0.0;
        for _ in 0..12 {
            self.seed = self.seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
            // 下の桁ほど規則的になるので、上の16ビットだけを使う
            sum += (self.seed >> 16) as f64 / 65_536.0;
        }
        sum - 6.0
    }

    /// 始動。電圧の動きが速いので、1秒ずつ。
    fn crank(&mut self) {
        for _ in 0..CRANK_S as u32 { self.push(1.0, CRANK_A, false); }
    }

    /// `minutes` 分走る。途中で `stops` 回、`stop_s` 秒ずつエンジンを止める。
    fn trip(&mut self, minutes: u32, stops: u32, stop_s: f64) {
        for part in 0..=stops {
            if part > 0 {
                for _ in 0..(stop_s / 20.0) as u32 { self.push(20.0, STOP_A, false); }
            }
            self.crank();
            for _ in 0..minutes / (stops + 1) { self.push(60.0, 0.0, true); }
        }
    }

    /// その日の `hour` 時まで停める。電圧の戻りが速い最初の2時間は1分ごと、あとは10分ごと。
    fn park_until(&mut self, hour: f64) {
        let start_s = self.clock_s;
        let end_s = hour * 3600.0;
        while self.clock_s < end_s {
            let dt_s: f64 = if self.clock_s - start_s < 7200.0 { 60.0 } else { 600.0 };
            self.push(dt_s.min(end_s - self.clock_s), DARK_A, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_day_has_24_hours() {
        for usage in Usage::ALL {
            let d = usage.diary();
            assert_eq!(d.days.len(), DAYS as usize + 1);
            for w in d.days.windows(2) {
                let day = &d.moments[w[0] as usize..w[1] as usize];
                let seconds: f64 = day.iter().map(|m| m.dt_s as f64).sum();
                assert!((seconds - 86_400.0).abs() < 1e-3, "{usage:?}: {seconds}秒");
            }
        }
    }

    #[test]
    fn noise_has_the_stated_size() {
        let d = Usage::Delivery.diary();
        let n = d.moments.len() as f64;
        let mean = d.moments.iter().map(|m| m.noise_v as f64).sum::<f64>() / n;
        let var = d.moments.iter().map(|m| (m.noise_v as f64 - mean).powi(2)).sum::<f64>() / n;
        assert!(mean.abs() < NOISE_V * 0.05, "平均 {mean}");
        assert!((var.sqrt() / NOISE_V - 1.0).abs() < 0.05, "標準偏差 {}", var.sqrt());
    }

    #[test]
    fn delivery_never_rests_five_hours() {
        // 「休んだ電圧で直す」方法の弱点を見せるための使い方なので、休みの長さを確かめておく
        let (mut rest, mut longest) = (0.0f32, 0.0f32);
        for m in Usage::Delivery.diary().moments {
            rest = if m.load_a == DARK_A as f32 { rest + m.dt_s } else { 0.0 };
            longest = longest.max(rest);
        }
        assert!((4.0..5.0).contains(&(longest / 3600.0)), "{}時間", longest / 3600.0);
    }
}
