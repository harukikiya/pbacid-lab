//! 拡散グリッドとバッテリーを連動させたときの、OCVへの収束を確かめる。
//!
//! `cell.rs` のτは固定でも収束する。ここでは濃度勾配に応じてτを毎秒
//! 差し替えても、収束の向きと行き先が変わらないことを見る。

use pbacid_core::cell::{Battery, BatteryParams};
use pbacid_core::diffusion::DiffusionGrid;

/// シミュレーション1秒あたりに進めるグリッドの無次元時間。
/// Web版（simulator.html）の `simDt*0.05` に合わせた教育用の換算。
const GRID_DT_PER_S: f64 = 0.05;

struct Coupled {
    bat: Battery,
    grid: DiffusionGrid,
    tau_base_s: f64,
}

impl Coupled {
    fn new() -> Self {
        let params = BatteryParams::automotive_12v();
        let tau_base_s = params.relaxation_tau_s;
        let bat = Battery::new(params);
        let grid = DiffusionGrid::new(60, 36, bat.specific_gravity());
        Self { bat, grid, tau_base_s }
    }

    /// 1秒進める: 勾配からτを決める → 電池を進める → グリッドを進める。
    fn step_1s(&mut self, current_a: f64) {
        self.bat.set_relaxation_tau_s(self.grid.relaxation_tau_s(self.tau_base_s));
        self.bat.step(current_a, 1.0);
        self.grid.step(current_a, GRID_DT_PER_S);
    }

    /// 停止時の端子電圧とOCVの差 (V)。放電後は負、充電後は正。
    fn gap_v(&self) -> f64 { self.bat.terminal_voltage_v(0.0) - self.bat.ocv_v() }
}

#[test]
fn coupled_voltage_converges_to_ocv_from_below_after_discharge() {
    let mut c = Coupled::new();
    for _ in 0..1800 { c.step_1s(10.0); } // 10A放電を30分
    let mut prev = c.gap_v();
    assert!(prev < -0.02, "停止直後はOCVより低いはず: {prev}");
    for _ in 0..120 {
        for _ in 0..60 { c.step_1s(0.0); } // 1分刻みで2時間
        let gap = c.gap_v();
        assert!(gap <= 0.0 && gap >= prev - 1e-12, "下から単調に収束するはず");
        prev = gap;
    }
    assert!(prev.abs() < 0.005, "2時間後はほぼOCV: {prev}");
}

#[test]
fn coupled_voltage_converges_to_ocv_from_above_after_charge() {
    let mut c = Coupled::new();
    for _ in 0..1800 { c.step_1s(-5.0); } // 5A充電を30分
    let mut prev = c.gap_v();
    assert!(prev > 0.005, "停止直後はOCVより高いはず: {prev}");
    for _ in 0..120 {
        for _ in 0..60 { c.step_1s(0.0); }
        let gap = c.gap_v();
        assert!(gap >= 0.0 && gap <= prev + 1e-12, "上から単調に収束するはず");
        prev = gap;
    }
    assert!(prev.abs() < 0.005, "2時間後はほぼOCV: {prev}");
}

#[test]
fn gradient_slows_relaxation_compared_with_fixed_tau() {
    // 同じ状態から休止し、τを連動させた場合と基準値に固定した場合を比べる
    let mut c = Coupled::new();
    for _ in 0..1800 { c.step_1s(10.0); }
    let mut fixed = c.bat.clone();
    fixed.set_relaxation_tau_s(c.tau_base_s);
    for _ in 0..900 { // 15分休止
        c.step_1s(0.0);
        fixed.step(0.0, 1.0);
    }
    let gap_fixed = fixed.terminal_voltage_v(0.0) - fixed.ocv_v();
    assert!(c.gap_v() < gap_fixed, "濃度差が残る分だけ収束が遅いはず");
}
