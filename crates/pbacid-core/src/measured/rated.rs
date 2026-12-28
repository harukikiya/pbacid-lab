//! 寒さの式を、メーカーの公称値で確かめる。係数を決めるのには使っていない。
//!
//! 始動用電池の仕様には、同じ試験を3つの気温でしたときの電流が書いてあることがある。
//!
//! | 記号 | 気温 | 決めかた |
//! |---|---|---|
//! | HCA | 27℃ | 30秒流し終わったときに7.2V（1セル1.2V）を保てる、いちばん大きい電流 |
//! | MCA | 0℃ | 同上 |
//! | CCA | −18℃ | 同上 |
//!
//! だから `CCA / HCA` は「寒さで、出せる電流が何割に減るか」をそのまま表す。
//! [`super::crank`] の測定は1個の電池だけなので、ほかの電池でも同じ向きになるかを見る。
//!
//! ## 結果
//!
//! | 27℃を1としたとき | 0℃ | −18℃ |
//! |---|---|---|
//! | 公称値、36機種の中央値（いちばん小さい〜大きい） | 0.85（0.74〜0.94） | 0.70（0.49〜0.85） |
//! | 硫酸の式 | 0.86 | 0.69 |
//! | 一定の割合の式（0.0134） | 0.85 | 0.74 |
//! | 直す前の式（0.034） | 0.62 | 0.41 |
//!
//! 硫酸の式は中央値とほぼ同じになった。直す前の式は、36機種のどれよりも寒さに弱い。
//!
//! ## 当てにしすぎないこと
//!
//! - 公称値は「少なくともこれだけ出る」という約束で、測定そのものではない。
//! - 1つのメーカーの、極板の薄い密閉型（AGM）ばかり。液式の電池は入っていない。
//! - 小さい電池ほど寒さに弱い。20Ahより小さい6機種の中央値は0.54で、硫酸の式より低い。
//!
//! 出典は `data/README.md`。

use super::crank::CrankSet;
use super::table;
use crate::cell::{Battery, BatteryParams};
use crate::patterns::used_up_drop_v;

/// 公称値の表の本文。
pub const RATED: &str = include_str!("../../data/odyssey-rated/cranking_amps.csv");

/// 試験の長さ (秒) と、終わりに保つ電圧 (V)。
const TEST_S: f64 = 30.0;
const END_V: f64 = 7.2;

/// 公称値の、27℃を1とした割合。返すのは機種ごとの `[0℃, −18℃]`。
pub fn rated_ratios() -> Vec<[f64; 2]> {
    table(RATED).iter().map(|r| [r[2] / r[1], r[3] / r[1]]).collect()
}

/// 並べたときに真ん中に来る値。偶数個なら、真ん中の2つの平均。
pub fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut all: Vec<f64> = values.collect();
    all.sort_by(f64::total_cmp);
    let half = all.len() / 2;
    if all.len() % 2 == 1 { all[half] } else { (all[half - 1] + all[half]) / 2.0 }
}

/// 係数の組 `set` の電池が、30秒後に7.2Vを保てる、いちばん大きい電流 (A)。
///
/// 電流を増やすほど30秒後の電圧は下がるので、保てる電流と保てない電流の間を半分ずつに
/// 縮めていけば見つかる（二分探索）。
pub fn cranking_amps(set: &CrankSet) -> f64 {
    let holds = |amps: f64| {
        let mut b = Battery::new(BatteryParams { initial_soc: 1.0, ..set.params.clone() });
        b.step(amps, TEST_S);
        let used = used_up_drop_v(set.used_up_ohm, amps, b.soc(), set.params.temperature_c);
        b.terminal_voltage_v(amps) - used >= END_V
    };
    let (mut ok, mut too_much) = (0.0, 5000.0);
    for _ in 0..40 {
        let middle = (ok + too_much) / 2.0;
        if holds(middle) { ok = middle } else { too_much = middle }
    }
    ok
}

/// 計算での、27℃を1とした割合 `[0℃, −18℃]`。`set` には、気温から係数の組を作る関数を渡す。
pub fn calculated_ratios(set: impl Fn(f64) -> CrankSet) -> [f64; 2] {
    let warm = cranking_amps(&set(27.0));
    [cranking_amps(&set(0.0)) / warm, cranking_amps(&set(-18.0)) / warm]
}

#[cfg(test)]
mod tests {
    use super::super::crank::{sli_15ah_before, sli_15ah_crank, sli_15ah_same_rate};
    use super::*;

    #[test]
    fn table_in_the_docs() {
        let all = rated_ratios();
        assert_eq!(all.len(), 36);
        for (i, middle, low, high) in [(0, 0.85, 0.74, 0.94), (1, 0.70, 0.49, 0.85)] {
            let one = || all.iter().map(|r| r[i]);
            for (written, now) in [
                (middle, median(one())),
                (low, one().fold(f64::MAX, f64::min)),
                (high, one().fold(0.0, f64::max)),
            ] {
                assert!((written - now).abs() < 0.006, "書いた値 {written}、計算 {now:.3}");
            }
        }
        let near = |written: [f64; 2], now: [f64; 2]| {
            for i in 0..2 {
                assert!((written[i] - now[i]).abs() < 0.006, "書いた値 {written:?}、計算 {now:.3?}");
            }
        };
        near([0.86, 0.69], calculated_ratios(sli_15ah_crank));
        near([0.85, 0.74], calculated_ratios(sli_15ah_same_rate));
        near([0.62, 0.41], calculated_ratios(sli_15ah_before));
        // 小さい電池の弱さは、この式では出せない
        let small = table(RATED).into_iter().filter(|r| r[0] < 20.0).map(|r| r[3] / r[1]);
        assert!((median(small) - 0.54).abs() < 0.006);
    }

    #[test]
    fn old_formula_is_worse_than_any_listed_battery() {
        let old = calculated_ratios(sli_15ah_before);
        assert!(rated_ratios().iter().all(|r| r[0] > old[0] && r[1] > old[1]));
    }
}
