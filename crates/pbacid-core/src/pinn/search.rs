//! 普通の合わせ方: マスで1回解いた表を使い、いちばん合う `D` を探す。PINNの比べる相手。
//!
//! 当てる数は `D` の1つだけ。だから、`D` を小さいほうから大きいほうまで試し、実測とのずれが
//! いちばん小さい所を選べばよい。表は1回作れば使い回せるので（[`super::gap`] の3つめの
//! 置きかえ）、1つの `D` を試すのは、表を数十か所読むだけで済む。

use super::gap::{Clock, Table};
use super::rest::{Recovery, ON_S};

/// 探す範囲 (m²/s)。
pub const RANGE: (f64, f64) = (1e-11, 1e-8);

/// `D` が `d` のときの、実測の曲線とのずれ（二乗の合計）。
fn squared_gap(table: &Table, target: &Recovery, d: f64) -> f64 {
    let clock = Clock::new(d);
    let shortage = |t: f64| clock.pulse(|s| table.at(s), ON_S, ON_S + t);
    let end = shortage(target.end_s);
    target.points.iter().map(|&(t, y)| (shortage(t) - end - y).powi(2)).sum()
}

/// いちばん合う `D` (m²/s)。
pub fn best_d(table: &Table, target: &Recovery) -> f64 { lowest(|d| squared_gap(table, target, d)) }

/// `gap(D)` がいちばん小さくなる `D` を、[`RANGE`] の中から探す。
///
/// まず範囲を対数で60に分けて全部試し、いちばん良い所の両どなりのあいだを、3分の1ずつ
/// 狭めていく。始めに全体を見るのは、谷が2つあったときに、浅いほうへ落ちないため。
fn lowest(gap: impl Fn(f64) -> f64) -> f64 {
    let gap = |x: f64| gap(x.exp());
    let (low, high) = (RANGE.0.ln(), RANGE.1.ln());
    let step = (high - low) / 60.0;
    let best = (0..=60)
        .map(|i| low + step * i as f64)
        .min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
        .unwrap();
    let (mut left, mut right) = (best - step, best + step);
    while right - left > 1e-6 {
        let third = (right - left) / 3.0;
        if gap(left + third) < gap(right - third) { right -= third } else { left += third }
    }
    ((left + right) / 2.0).exp()
}

// ---------------------------------------------------------------- どう測れば決まるか

/// 比重を直接測る試験の条件。
#[derive(Debug, Clone, Copy)]
pub struct GravityTest {
    /// 流す電流 (A)。偏りは電流に比例するので、大きいほど見えやすい。
    pub current_a: f64,
    /// 流す時間 (秒)。このあと止めて測る。
    pub on_s: f64,
    /// 比重計の雑音（読みのばらつき）。
    pub noise: f64,
}

/// 止めたあと、セパレーターの真ん中の比重が、落ち着いた値からどれだけずれているか。
///
/// `gravity_per_ah` は、1Ah減ると比重がいくつ下がるか。放電中、真ん中には硫酸が余っているので、
/// ずれは正。
pub fn gravity_left(table: &Table, d: f64, test: &GravityTest, gravity_per_ah: f64, after_s: f64) -> f64 {
    let shortage = Clock::new(d).pulse(|s| table.at_middle(s), test.on_s, test.on_s + after_s);
    -shortage * test.current_a * gravity_per_ah
}

/// 計算で作った比重の読み（1分ごとに30分）から `D` を当て、答えの何倍になったかを返す。
///
/// 高さは決めつけず、戻り方の形だけを使う。極板の寸法や、比重と残量の関係が少し違っていても
/// 使えるようにするため。1つの `D` について、いちばん合う高さは割り算1回で出る。
pub fn d_from_gravity(table: &Table, d: f64, test: &GravityTest, gravity_per_ah: f64, seed: u64) -> f64 {
    let mut random = super::net::Random(seed);
    let minutes = (1..=30).map(|m| 60.0 * m as f64);
    let read: Vec<(f64, f64)> = minutes
        .map(|t| (t, gravity_left(table, d, test, gravity_per_ah, t) + test.noise * random.normal()))
        .collect();
    let gap = |d: f64| {
        let shape: Vec<f64> = read.iter().map(|&(t, _)| gravity_left(table, d, test, 1.0, t)).collect();
        let (up, down) = read.iter().zip(&shape).fold((0.0, 0.0), |a, (r, x)| (a.0 + r.1 * x, a.1 + x * x));
        read.iter().zip(&shape).map(|(r, x)| (r.1 - up / down * x).powi(2)).sum::<f64>()
    };
    lowest(gap) / d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pinn::gap::{literature_d, SETTLED};
    use crate::pinn::rest::{cycles, rest_gap_v, FROM_S};

    #[test]
    fn finds_the_value_behind_made_up_data() {
        let table = Table::solve(SETTLED);
        let times = Recovery::from_measured(&cycles(2), 0.0);
        for d in [3e-11, 1e-10, 1e-9, 3e-9] {
            let made = Recovery::made_up(&times, |t| Clock::new(d).pulse(|s| table.at(s), ON_S, t), 0.0, 1);
            assert!((best_d(&table, &made) / d - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn rest_alone_points_to_one_value_and_fits_another_battery() {
        let table = Table::solve(SETTLED);
        let (one, two) = (cycles(1), cycles(2));
        let d = best_d(&table, &Recovery::from_measured(&two, FROM_S));
        assert!((1.1e-10..1.3e-10).contains(&d), "{d:e}");
        let shortage = |d: f64| { let t = &table; move |time: f64| Clock::new(d).pulse(|s| t.at(s), ON_S, time) };
        // 合わせた電池2でも、使っていない電池1でも、文献の値よりずっとよく合う
        for (battery, within) in [(&two, 0.004), (&one, 0.006)] {
            assert!(rest_gap_v(battery, shortage(d), FROM_S) < within);
            assert!(rest_gap_v(battery, shortage(literature_d(4.0)), FROM_S) > 0.012);
        }
    }

    #[test]
    fn gravity_between_the_plates_tells_the_two_values_apart() {
        // 5Aで20分流して止め、10分後の比重のずれを読む。0.001まで読めれば見分けられる
        let table = Table::solve(SETTLED);
        let per_ah = (1.340 - 1.046) / crate::measured::VRLA_CAPACITY_AH;
        let left = |d: f64, amps: f64| {
            let test = GravityTest { current_a: amps, on_s: 1200.0, noise: 0.001 };
            gravity_left(&table, d, &test, per_ah, 600.0)
        };
        assert!(left(1.21e-10, 5.0) > 0.015);
        assert!(left(literature_d(4.0), 5.0) < 0.001);
        // 0.85Aのままでは、文献の値の偏りは読めない
        assert!(left(literature_d(4.0), 0.85) < 0.0002);
    }
}
