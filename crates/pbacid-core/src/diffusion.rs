//! 電極間の硫酸濃度分布: 2D拡散グリッド（CPU参照実装）。
//!
//! ## 何を解いているか
//!
//! 電極板の間（左: Pb負極、右: PbO2正極）の電解液を2D格子で表し、
//! 硫酸濃度（ここでは比重に比例する無次元量として扱う）の時間発展を解く:
//!
//! ```text
//! ∂c/∂t = D ∇²c  （拡散）
//!         + 電極反応による生成・消費（境界のソース項）
//!         + 成層化（濃い酸が重力で沈む移流）
//! ```
//!
//! - 放電では両極表面で硫酸が消費され、電極近傍の濃度が下がる
//!   （濃度勾配＝濃度分極の源）。
//! - 充電では電極表面で硫酸が生成され、濃い酸が沈んで下部に溜まる
//!   （成層化: stratification）。上下で比重が違う状態は容量低下や
//!   劣化の原因になる。
//! - 電流を止めると拡散が勾配を均し、濃度が均一化していく。
//!   この均一化が、端子電圧がOCVへ収束する過程の物理的裏側である。
//!   [`DiffusionGrid::gradient_metric`] で勾配の大きさを測り、
//!   [`crate::cell::Battery::set_relaxation_tau_s`] と連動させられる
//!   （変換は [`DiffusionGrid::relaxation_tau_s`]）。
//!
//! ## 数値解法
//!
//! 陽解法（FTCS: 前進オイラー＋中心差分）。安定条件は
//! `D·dt/dx² ≤ 1/4`（2D）。境界はノイマン条件（フラックスなし）。
//! Web側のWebGPUコンピュートシェーダーは同じ式をGPUで計算する。
//! まずこのCPU参照実装で正しさを押さえ、GPU版はこれと突き合わせて検証する、
//! という順序を推奨する（引き継ぎメモ参照）。

/// 勾配→τ連動の強さ（無次元）。勾配が十分大きいとき、τは基準の
/// `1 + TAU_GRADIENT_GAIN` 倍に近づく。
///
/// 教育用に置いた典型オーダーの値で、実測値ではない。
pub const TAU_GRADIENT_GAIN: f64 = 1.0;

/// τの伸びが上限の半分になる勾配指標の値（比重の無次元量、隣接差のRMS）。
///
/// 教育用に置いた値で、実測値ではない。このグリッドで10A放電を数分〜数十分
/// 続けたときの勾配指標（0.01〜0.02程度）に合わせて選んだ。
pub const TAU_GRADIENT_HALF: f64 = 0.01;

/// 硫酸濃度の2Dグリッド。`x` は電極間方向（0=負極側、nx-1=正極側）、
/// `y` は鉛直方向（0=下、ny-1=上）。
#[derive(Debug, Clone)]
pub struct DiffusionGrid {
    /// x方向の格子数。
    pub nx: usize,
    /// y方向の格子数。
    pub ny: usize,
    /// 濃度（比重に比例する無次元量）。行優先 `c[y*nx+x]`。
    c: Vec<f64>,
    /// 拡散係数（格子単位、無次元化済み）。
    pub diffusivity: f64,
    /// 成層化の強さ（濃い酸の沈降速度係数）。
    pub stratification: f64,
}

impl DiffusionGrid {
    /// 一様濃度 `initial` でグリッドを作る。
    ///
    /// ```
    /// use pbacid_core::diffusion::DiffusionGrid;
    /// let g = DiffusionGrid::new(40, 24, 1.20);
    /// assert!((g.mean() - 1.20).abs() < 1e-12);
    /// assert!(g.gradient_metric() < 1e-12); // 一様なら勾配ゼロ
    /// ```
    pub fn new(nx: usize, ny: usize, initial: f64) -> Self {
        Self {
            nx,
            ny,
            c: vec![initial; nx * ny],
            diffusivity: 0.10,
            stratification: 0.02,
        }
    }

    fn idx(&self, x: usize, y: usize) -> usize { y * self.nx + x }

    /// 格子点の濃度。
    pub fn get(&self, x: usize, y: usize) -> f64 { self.c[self.idx(x, y)] }

    /// 全格子の平均濃度。
    pub fn mean(&self) -> f64 { self.c.iter().sum::<f64>() / self.c.len() as f64 }

    /// 上下の濃度差（下部平均 − 上部平均）。成層化の指標。
    pub fn stratification_metric(&self) -> f64 {
        let band = (self.ny / 4).max(1);
        let mut bottom = 0.0;
        let mut top = 0.0;
        for y in 0..band {
            for x in 0..self.nx {
                bottom += self.get(x, y);
                top += self.get(x, self.ny - 1 - y);
            }
        }
        (bottom - top) / (band * self.nx) as f64
    }

    /// 濃度勾配の大きさ（隣接差のRMS）。濃度分極・OCV収束の指標。
    /// 電流停止後はこれが0へ減衰していく。
    pub fn gradient_metric(&self) -> f64 {
        let mut sum = 0.0;
        let mut n = 0usize;
        for y in 0..self.ny {
            for x in 0..self.nx {
                if x + 1 < self.nx {
                    let d = self.get(x + 1, y) - self.get(x, y);
                    sum += d * d;
                    n += 1;
                }
                if y + 1 < self.ny {
                    let d = self.get(x, y + 1) - self.get(x, y);
                    sum += d * d;
                    n += 1;
                }
            }
        }
        (sum / n as f64).sqrt()
    }

    /// 勾配指標 `g` から、遅い分極の実効時定数 τ (秒) を求める。
    ///
    /// ```text
    /// τ = τ_base · (1 + GAIN · g / (g + HALF))
    /// ```
    ///
    /// - `g = 0`（濃度が均一）なら `τ = τ_base`。
    /// - `g` が大きいほど τ は長くなる。均す濃度差が大きいほど、
    ///   濃度分極が消えるまで時間がかかる、という向きだけを表す。
    /// - どれだけ `g` が大きくても `τ_base · (1 + GAIN)` は超えない。
    /// - τは分極が消えるときだけでなく、通電中に溜まるときにも効く。
    ///   そのため通電中の分極の立ち上がりも、固定τより少し遅くなる。
    ///
    /// 式の形も係数も教育用の仮定で、実測から求めたものではない。
    ///
    /// `tau_base_s` には毎回同じ基準値を渡す。前回の結果を渡すと、
    /// 呼ぶたびに τ が伸びてしまう。
    ///
    /// ```
    /// use pbacid_core::cell::{Battery, BatteryParams};
    /// use pbacid_core::diffusion::DiffusionGrid;
    ///
    /// let params = BatteryParams::automotive_12v();
    /// let tau_base_s = params.relaxation_tau_s;
    /// let mut bat = Battery::new(params);
    /// let mut grid = DiffusionGrid::new(60, 36, bat.specific_gravity());
    /// for _ in 0..300 { // 10A放電を5分
    ///     bat.set_relaxation_tau_s(grid.relaxation_tau_s(tau_base_s));
    ///     bat.step(10.0, 1.0);
    ///     grid.step(10.0, 0.05); // グリッドの時間は無次元（実時間とは対応しない）
    /// }
    /// assert!(grid.relaxation_tau_s(tau_base_s) > tau_base_s);
    /// ```
    pub fn relaxation_tau_s(&self, tau_base_s: f64) -> f64 {
        let g = self.gradient_metric();
        tau_base_s * (1.0 + TAU_GRADIENT_GAIN * g / (g + TAU_GRADIENT_HALF))
    }

    /// 1ステップ進める。
    ///
    /// - `current_a`: 電流（放電正）。電極表面（x=0 と x=nx-1 の列）で
    ///   放電時に硫酸を消費、充電時に生成するソース項になる。
    /// - `dt`: 無次元時間刻み。安定のため内部で `D·dt ≤ 0.2` に丸める。
    pub fn step(&mut self, current_a: f64, dt: f64) {
        let dt = dt.min(0.2 / self.diffusivity.max(1e-9));
        let d = self.diffusivity;
        let old = self.c.clone();
        let at = |x: isize, y: isize| -> f64 {
            // ノイマン境界: 端の値を複製
            let x = x.clamp(0, self.nx as isize - 1) as usize;
            let y = y.clamp(0, self.ny as isize - 1) as usize;
            old[y * self.nx + x]
        };
        // 電極ソース: 電流に比例（係数は教育用のスケーリング）
        let source = -current_a * 0.000_02;
        for y in 0..self.ny {
            for x in 0..self.nx {
                let (xi, yi) = (x as isize, y as isize);
                let lap = at(xi - 1, yi) + at(xi + 1, yi) + at(xi, yi - 1)
                    + at(xi, yi + 1) - 4.0 * at(xi, yi);
                let mut v = at(xi, yi) + d * dt * lap;
                if x == 0 || x == self.nx - 1 {
                    v += source * dt * self.nx as f64;
                }
                let i = self.idx(x, y);
                self.c[i] = v;
            }
        }
        // 成層化: 平均より濃い（重い）液は沈み、薄い液は浮く浮力移流。
        // 界面フラックスをスナップショットから計算し保存的に適用する。
        // 電極表面で生成された濃い酸が沈んで下部に溜まるのが成層化。
        let mean = self.mean();
        let k = (self.stratification * dt).min(0.5);
        let snap = self.c.clone();
        for y in 0..self.ny - 1 {
            for x in 0..self.nx {
                let lower = self.idx(x, y);
                let upper = self.idx(x, y + 1);
                // 上側が平均より濃いほど下向きフラックスが大きい
                let flux = k * (snap[upper] - mean);
                self.c[lower] += flux;
                self.c[upper] -= flux;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffusion_smooths_gradient() {
        let mut g = DiffusionGrid::new(20, 12, 1.10);
        // 左半分を濃くして放置 → 勾配が減衰する（OCV収束の裏側）
        for y in 0..g.ny {
            for x in 0..g.nx / 2 {
                let i = y * g.nx + x;
                g.c[i] = 1.26;
            }
        }
        let g0 = g.gradient_metric();
        for _ in 0..200 { g.step(0.0, 1.0); }
        assert!(g.gradient_metric() < g0 * 0.5);
    }

    #[test]
    fn mass_conserved_without_current() {
        let mut g = DiffusionGrid::new(16, 10, 1.20);
        g.c[0] = 1.40;
        let m0 = g.mean();
        for _ in 0..100 { g.step(0.0, 1.0); }
        assert!((g.mean() - m0).abs() < 1e-9, "mean {} vs {m0}", g.mean());
    }

    #[test]
    fn discharge_depletes_near_electrodes() {
        let mut g = DiffusionGrid::new(30, 16, 1.24);
        for _ in 0..50 { g.step(100.0, 1.0); }
        let near = (0..g.ny).map(|y| g.get(0, y)).sum::<f64>() / g.ny as f64;
        let center = (0..g.ny).map(|y| g.get(g.nx / 2, y)).sum::<f64>() / g.ny as f64;
        assert!(near < center, "電極近傍が薄くなるはず near={near} center={center}");
        assert!(g.mean() < 1.24, "放電で平均濃度も下がる");
    }

    #[test]
    fn charging_stratifies() {
        let mut g = DiffusionGrid::new(30, 20, 1.15);
        for _ in 0..300 { g.step(-10.0, 1.0); }
        assert!(g.stratification_metric() > 0.0, "下部が濃くなるはず");
    }

    #[test]
    fn uniform_grid_keeps_base_tau() {
        let g = DiffusionGrid::new(20, 12, 1.20);
        assert!((g.relaxation_tau_s(900.0) - 900.0).abs() < 1e-9);
    }

    #[test]
    fn steeper_gradient_gives_longer_but_bounded_tau() {
        // 左半分だけ濃くし、差を広げていく → τは単調に伸び、上限は超えない
        let mut prev = 900.0;
        for step in 1..=20 {
            let mut g = DiffusionGrid::new(20, 12, 1.10);
            for y in 0..g.ny {
                for x in 0..g.nx / 2 {
                    let i = y * g.nx + x;
                    g.c[i] += 0.02 * step as f64;
                }
            }
            let tau = g.relaxation_tau_s(900.0);
            assert!(tau > prev, "勾配が増えたらτも伸びるはず: {tau} <= {prev}");
            assert!(tau < 900.0 * (1.0 + TAU_GRADIENT_GAIN));
            prev = tau;
        }
    }

    #[test]
    fn tau_returns_to_base_as_grid_relaxes() {
        // 放電で勾配を作って止める → 濃度が均一化し、τは基準値へ戻っていく
        let mut g = DiffusionGrid::new(20, 12, 1.24);
        for _ in 0..50 { g.step(10.0, 1.0); }
        let mut prev = g.relaxation_tau_s(900.0);
        assert!(prev > 900.0 * 1.1, "放電直後はτが伸びているはず: {prev}");
        for _ in 0..40 {
            for _ in 0..100 { g.step(0.0, 1.0); }
            let tau = g.relaxation_tau_s(900.0);
            assert!(tau <= prev + 1e-9, "停止中にτは伸びないはず: {tau} > {prev}");
            prev = tau;
        }
        assert!((prev - 900.0).abs() < 9.0, "基準値へ戻るはず: {prev}");
    }
}
