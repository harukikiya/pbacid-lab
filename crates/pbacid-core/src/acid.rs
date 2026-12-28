//! 硫酸の抵抗率: 液そのものが、寒いとどれだけ電気を通しにくくなるか。
//!
//! 電池の抵抗のうち、寒さで大きく変わるのは液（硫酸）の部分。液の抵抗率は電池と別に、
//! 液だけで正確に測られている。その測定を使えば、電池のデータに合わせる数を減らせる。
//!
//! ## 出典
//!
//! G. W. Vinal, D. N. Craig「Resistivity of Sulphuric-Acid Solutions and Its Relation to
//! Viscosity and Temperature」, J. Res. Natl. Bur. Stand. 13, 689 (1934), RP738, 表2。
//! 米国標準局（いまのNIST）の測定で、15〜45%の硫酸を、+30℃から−40℃まで測っている。
//! <https://nvlpubs.nist.gov/nistpubs/jres/13/jresv13n5p689_a2b.pdf>
//!
//! ここで使うのは35%の列。比重にすると約1.26で、満充電の電池の液にあたる。
//!
//! ## 指数の式との違い
//!
//! ```text
//! 25℃を1とした倍率      25℃   5℃   −15℃   −30℃
//!   硫酸（測定）          1.0   1.4    2.4    4.3
//!   10℃ごとに1.25倍なら   1.0   1.6    2.4    3.3
//! ```
//!
//! 寒くなるほど、同じ10℃でも増え方が急になる。液がねばって、イオンが動きにくくなるため。
//! 「一定の割合で増える」指数の式では、この曲がりを出せない。

/// 硫酸35%の抵抗率 (Ω·cm)。気温の範囲は−30〜40℃を考えている。
///
/// ```text
/// ρ(T) = 10^(1 / (0.929 + 0.00888·T)) / 6
/// ```
///
/// 論文の著者は、`1 / log10(6ρ)` を縦にとって気温と並べると、ほぼ直線になることを見つけ、
/// 表の間を埋めるのに使った。その直線を表の35%の列に引き、`ρ` について解いたのがこの式。
/// 表とのずれは−30〜30℃で2%まで（テスト `follows_the_1934_table`）。30℃より上は、直線を
/// 延ばしただけで、測定はない。
pub fn resistivity_ohm_cm(temperature_c: f64) -> f64 {
    10f64.powf(1.0 / (0.929 + 0.00888 * temperature_c)) / 6.0
}

/// 25℃のときの何倍か。電池の計算で使うのは、この倍率だけ。
pub fn resistivity_ratio(temperature_c: f64) -> f64 {
    resistivity_ohm_cm(temperature_c) / resistivity_ohm_cm(25.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 論文の表2、35%の列（気温℃, 抵抗率 Ω·cm）。
    const TABLE_2: [(f64, f64); 14] = [
        (30.0, 1.140), (25.0, 1.231), (20.0, 1.334), (18.0, 1.380), (15.0, 1.454),
        (10.0, 1.602), (5.0, 1.782), (0.0, 1.998), (-5.0, 2.27), (-10.0, 2.60),
        (-15.0, 3.01), (-20.0, 3.57), (-25.0, 4.32), (-30.0, 5.29),
    ];

    #[test]
    fn follows_the_1934_table() {
        for (t, measured) in TABLE_2 {
            let gap = resistivity_ohm_cm(t) / measured - 1.0;
            assert!(gap.abs() < 0.02, "{t}℃: 表 {measured}、式 {:.3}", resistivity_ohm_cm(t));
        }
    }

    #[test]
    fn each_ten_degrees_hurts_more_than_the_last() {
        // 指数の式なら、10℃ごとの倍率はどこでも同じになる
        let step = |t: f64| resistivity_ratio(t - 10.0) / resistivity_ratio(t);
        assert!(step(25.0) < step(5.0) && step(5.0) < step(-15.0));
        assert!((resistivity_ratio(25.0) - 1.0).abs() < 1e-12);
    }
}
