//! 成層化: 充電でできた濃い酸が沈み、上と下で比重が分かれる。
//!
//! 極板の間を縦横の格子に分けて、比重の分布を解く。本体の
//! [`crate::diffusion::DiffusionGrid`] との違いは3つ。
//!
//! 1. **硫酸の量をSOCと一致させる。** 本体の格子は電極で出入りする硫酸の量が
//!    SOCと無関係で、10Aの放電を続けると比重が0を下回る。ここでは1刻みごとに
//!    「SOCの変化 × (1.265 − 1.100)」だけを電極の列に配るので、全体の平均は
//!    いつもSOCから求めた比重と同じになる。
//! 2. **横と縦で拡散の速さを変える。** 横（極板の間）は本体の緩和τと同じ15分。
//!    縦は電極の高さ114mmと硫酸の拡散係数 約3×10⁻⁹ m²/s から `H²/(π²D)` で
//!    約5日（どちらもPyBaMMのSulzer2019の値）。横は1時間で均一になるのに、
//!    縦の差は何日も残る。
//! 3. **液が動くのは「行き先の周りと釣り合うまで」。** 濃い液は下の段の平均より
//!    濃いあいだだけ沈み、薄い液は上の段の平均より薄いあいだだけ浮く。
//!    どちらも濃い酸を下へ運び、下が十分濃くなると止まる。
//!
//! 沈む強さ [`SINK`] と、かき混ぜで均一になる時間 [`MIX_S`] は仮定値。
//! `SINK` は、上下の差の測定例（米国特許11557815の試験で0.087）と桁が合うように
//! 置いた。実際の差は電池の形と充電のしかたで大きく変わる。
//!
//! 横と縦を同時に解く陽解法なので、安定条件は `2·(kx + ky) ≤ 1`。
//! 満たさない定数にするとコンパイルが通らないようにしてある。
//!
//! 省略: 正極と負極の違い、極板の中の細孔、上下の差で流れる電流、水の減少。

/// 横（極板の間）の格子数。
pub const NX: usize = 16;
/// 縦の格子数。0が下。
pub const NY: usize = 20;
/// 横の濃度差がならされる時定数 (秒)。本体の `relaxation_tau_s` と同じ。
pub(crate) const TAU_X_S: f64 = 900.0;
/// 縦の濃度差がならされる時定数 (秒)。約5日。
const TAU_Y_S: f64 = 0.114 * 0.114 / (PI2 * ACID_DIFFUSIVITY);
/// かき混ぜたとき縦が均一になる時定数 (秒)。仮定値。
pub const MIX_S: f64 = 3600.0;
/// 濃い液が沈む強さ（格子/秒、比重差1あたり）。仮定値。
pub const SINK: f64 = 0.2;
/// 時間刻み (秒)。
pub const DT_S: f64 = 20.0;

/// 硫酸の拡散係数 (m²/s)。
pub(crate) const ACID_DIFFUSIVITY: f64 = 3.0e-9;
pub(crate) const PI2: f64 = std::f64::consts::PI * std::f64::consts::PI;
/// 1刻みで横の隣と混ざる割合。
const KX: f64 = (NX * NX) as f64 / (4.0 * PI2 * TAU_X_S) * DT_S;
/// 1刻みで縦の隣と混ざる割合（静かに置いたとき）。
const KY_REST: f64 = (NY * NY) as f64 / (PI2 * TAU_Y_S) * DT_S;
/// 1刻みで縦の隣と混ざる割合（かき混ぜたとき）。
const KY_MIX: f64 = (NY * NY) as f64 / (PI2 * MIX_S) * DT_S;
const _: () = assert!(2.0 * (KX + KY_MIX) <= 1.0, "刻みが粗すぎて計算が発散する");

const SG_EMPTY: f64 = 1.100;
const SG_FULL: f64 = 1.265;
const CAPACITY_AH: f64 = 45.0;
const CHARGE_EFFICIENCY: f64 = 0.90;

/// 比重の分布。
#[derive(Debug, Clone)]
pub struct Electrolyte {
    /// 残量（0〜1）。
    pub soc: f64,
    c: Vec<f64>,
}

impl Electrolyte {
    /// 上下が均一な状態から始める。
    pub fn new(soc: f64) -> Self {
        Self { soc, c: vec![SG_EMPTY + (SG_FULL - SG_EMPTY) * soc; NX * NY] }
    }

    /// 格子点の比重。
    pub fn get(&self, x: usize, y: usize) -> f64 { self.c[y * NX + x] }

    /// 全体の平均の比重。
    pub fn mean(&self) -> f64 { self.c.iter().sum::<f64>() / self.c.len() as f64 }

    /// いちばん薄いところの比重。
    pub fn min(&self) -> f64 { self.c.iter().copied().fold(f64::MAX, f64::min) }

    /// 下から数えて `from..to` 行の平均の比重。
    fn band(&self, from: usize, to: usize) -> f64 {
        self.c[from * NX..to * NX].iter().sum::<f64>() / ((to - from) * NX) as f64
    }

    /// 上から1/5の平均。比重計で吸い上げるのはこのあたり。
    pub fn top(&self) -> f64 { self.band(NY - NY / 5, NY) }

    /// 下から1/5の平均。
    pub fn bottom(&self) -> f64 { self.band(0, NY / 5) }

    /// 電流 `current_a`（放電が正）で [`DT_S`] だけ進める。
    pub fn step(&mut self, current_a: f64, mixing: bool) {
        // 1. SOCを進め、変化したぶんの硫酸を両端の列に配る
        let ah = current_a * DT_S / 3600.0;
        let used = if current_a > 0.0 { ah } else { ah * CHARGE_EFFICIENCY };
        let next = (self.soc - used / CAPACITY_AH).clamp(0.0, 1.0);
        let source = (SG_FULL - SG_EMPTY) * (next - self.soc) * NX as f64 / 2.0;
        self.soc = next;
        for y in 0..NY {
            self.c[y * NX] += source;
            self.c[y * NX + NX - 1] += source;
        }
        // 2. 拡散（横と縦で速さが違う）
        let ky = if mixing { KY_MIX } else { KY_REST };
        let old = self.c.clone();
        // 端では自分自身を隣とみなす（外との出入りなし）
        let at = |x: usize, y: usize| old[y * NX + x];
        for y in 0..NY {
            for x in 0..NX {
                let v = at(x, y);
                let dx = at(x.saturating_sub(1), y) + at((x + 1).min(NX - 1), y) - 2.0 * v;
                let dy = at(x, y.saturating_sub(1)) + at(x, (y + 1).min(NY - 1)) - 2.0 * v;
                self.c[y * NX + x] = v + KX * dx + ky * dy;
            }
        }
        // 3. 沈み込み（行き先の段の平均との差で動く。上下2段のやり取りなので量は保存）
        let old = self.c.clone();
        let row = |y: usize| old[y * NX..(y + 1) * NX].iter().sum::<f64>() / NX as f64;
        for y in 0..NY - 1 {
            let (low_mean, up_mean) = (row(y), row(y + 1));
            for x in 0..NX {
                let heavy = (old[(y + 1) * NX + x] - low_mean).max(0.0); // 上の濃い液が沈む
                let light = (up_mean - old[y * NX + x]).max(0.0); // 下の薄い液が浮く
                let flux = SINK * DT_S * (heavy * heavy + light * light);
                self.c[y * NX + x] += flux;
                self.c[(y + 1) * NX + x] -= flux;
            }
        }
    }

    /// `hours` 時間ぶん進める。
    pub fn advance(&mut self, current_a: f64, hours: f64, mixing: bool) {
        for _ in 0..(hours * 3600.0 / DT_S).round() as usize { self.step(current_a, mixing); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5Aで6時間充電した直後。
    fn charged() -> Electrolyte {
        let mut e = Electrolyte::new(0.4);
        e.advance(-5.0, 6.0, false);
        e
    }

    fn gravity_from_soc(e: &Electrolyte) -> f64 { SG_EMPTY + (SG_FULL - SG_EMPTY) * e.soc }

    #[test]
    fn acid_matches_soc() {
        let mut e = charged();
        assert!((e.mean() - gravity_from_soc(&e)).abs() < 1e-9);
        e.advance(10.0, 1.0, false);
        e.advance(0.0, 24.0, true);
        assert!((e.mean() - gravity_from_soc(&e)).abs() < 1e-9);
    }

    #[test]
    fn long_discharge_never_goes_below_water() {
        // 本体の格子では、10Aで2時間放電すると比重が0を下回る。
        // ここでは3時間（残量90%→23%）流しても、どこも水の比重1.0を下回らない
        let mut e = Electrolyte::new(0.9);
        for _ in 0..6 {
            e.advance(10.0, 0.5, false);
            assert!(e.min() > 1.0, "min={}", e.min());
        }
    }

    #[test]
    fn charging_makes_the_bottom_denser() {
        let e = charged();
        assert!(e.bottom() - e.top() > 0.02, "差={}", e.bottom() - e.top());
        assert!(e.top() >= SG_EMPTY + (SG_FULL - SG_EMPTY) * 0.4 - 1e-6, "上は薄まらない");
    }

    #[test]
    fn difference_remains_for_days_at_rest() {
        let mut e = charged();
        let after_charge = e.bottom() - e.top();
        e.advance(0.0, 24.0, false);
        let after_day = e.bottom() - e.top();
        assert!(after_day > after_charge * 0.5, "1日では消えない");
        assert!(after_day < after_charge * 1.5);
        e.advance(0.0, 24.0 * 20.0, false);
        assert!(e.bottom() - e.top() < after_day * 0.1, "20日たてばほぼ均一");
    }

    #[test]
    fn mixing_clears_it_within_hours() {
        let mut e = charged();
        let before = e.bottom() - e.top();
        e.advance(0.0, 2.0, true);
        assert!(e.bottom() - e.top() < before * 0.2);
    }
}
