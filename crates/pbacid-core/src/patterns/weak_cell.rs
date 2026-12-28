//! 弱いセル: 6つのうち1つだけ容量が小さいと、いつ、どう見えるか。
//!
//! 直列なので電流は全部のセルで同じ。容量の小さいセルが先に空になり、
//! そのセルの電圧だけが崩れる。端子電圧は合計しか見えないので、
//! 崩れる直前まで健康な電池とほとんど区別がつかない。
//!
//! セルの電圧は本体の式を6で割ったものに、残量が尽きる直前の落ち込み
//! （[`super::exhaustion_drop_v`]）を足した。分極は落ち着いた値を使う。
//!
//! 省略: 弱いセルだけ内部抵抗が高いこと、セルごとの温度差、転極。
//! 空になったあとも流し続けると実際のセルは逆向きの電圧（転極）になるが、
//! ここでは0Vで止める。

use super::exhaustion_drop_v;
use crate::cell::{Battery, BatteryParams};

/// セル数。
pub const CELLS: usize = 6;
/// 放電を終える電圧 (V)。1セルあたり1.75V。
pub const CUTOFF_V: f64 = 10.5;
/// 時間刻み (秒)。
const DT_S: f64 = 60.0;

/// 放電の条件。満充電から始める。
#[derive(Debug, Clone, Copy)]
pub struct WeakCell {
    /// 弱いセルの容量（健康なセルを1とした割合）。
    pub weak_ratio: f64,
    /// 放電電流 (A)。
    pub current_a: f64,
}

/// ある時刻の状態。
#[derive(Debug, Clone, Copy)]
pub struct CellPoint {
    /// 放電を始めてからの時間 (分)。
    pub t_min: f64,
    /// 弱いセルの残量（0〜1）。
    pub weak_soc: f64,
    /// 健康なセルの残量（0〜1）。
    pub good_soc: f64,
    /// 弱いセルの電圧 (V)。
    pub weak_v: f64,
    /// 健康なセルの電圧 (V)。
    pub good_v: f64,
}

impl CellPoint {
    /// 弱いセルが1つあるときの端子電圧 (V)。
    pub fn pack_v(&self) -> f64 { self.weak_v + self.good_v * (CELLS - 1) as f64 }

    /// 全部が健康なときの端子電圧 (V)。
    pub fn healthy_v(&self) -> f64 { self.good_v * CELLS as f64 }
}

/// 残量 `soc` のセルに電流を流したときの電圧 (V)。
fn cell_voltage(soc: f64, current_a: f64) -> f64 {
    let p = BatteryParams { initial_soc: soc, ..BatteryParams::automotive_12v() };
    // 流し続けているので、速い分極も遅い分極も落ち着いたあとの値を使う
    let polarization = p.settled_polarization_v(
        current_a,
        p.polarization_fast_resistance_ohm + p.polarization_resistance_ohm,
    );
    let b = Battery::new(p);
    let pack = b.terminal_voltage_v(current_a) - polarization - exhaustion_drop_v(current_a, soc, 25.0);
    (pack / CELLS as f64).max(0.0)
}

impl WeakCell {
    /// 健康な電池が終止電圧に着くまでの経過。
    pub fn run(&self) -> Vec<CellPoint> {
        let capacity = Battery::new(BatteryParams::automotive_12v())
            .effective_capacity_ah(self.current_a);
        let per_step = self.current_a * DT_S / 3600.0 / capacity;
        let mut log = Vec::new();
        for i in 0.. {
            let good_soc = (1.0 - per_step * i as f64).max(0.0);
            let weak_soc = (1.0 - per_step * i as f64 / self.weak_ratio).max(0.0);
            let p = CellPoint {
                t_min: i as f64 * DT_S / 60.0,
                weak_soc,
                good_soc,
                weak_v: cell_voltage(weak_soc, self.current_a),
                good_v: cell_voltage(good_soc, self.current_a),
            };
            log.push(p);
            if p.healthy_v() <= CUTOFF_V { break; }
        }
        log
    }

    /// 端子電圧が終止電圧に着くまでの時間 (分)。
    pub fn minutes_to_cutoff(&self) -> f64 {
        let run = self.run();
        run.iter().find(|p| p.pack_v() <= CUTOFF_V).unwrap_or(&run[run.len() - 1]).t_min
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weak(weak_ratio: f64) -> WeakCell { WeakCell { weak_ratio, current_a: 10.0 } }

    #[test]
    fn equal_cells_behave_as_one_battery() {
        let run = weak(1.0).run();
        assert!(run.iter().all(|p| (p.pack_v() - p.healthy_v()).abs() < 1e-12));
    }

    #[test]
    fn one_weak_cell_ends_the_discharge_early() {
        assert!(weak(0.6).minutes_to_cutoff() < weak(1.0).minutes_to_cutoff() * 0.7);
    }

    #[test]
    fn healthy_cells_still_hold_charge_at_cutoff() {
        let w = weak(0.6);
        let end = w.minutes_to_cutoff();
        let p = *w.run().iter().find(|p| p.t_min == end).unwrap();
        assert!(p.good_soc > 0.3, "good={}", p.good_soc);
        assert!(p.weak_v < 1.0, "weak={}", p.weak_v);
    }

    #[test]
    fn terminal_voltage_hides_it_until_late() {
        // 終わりの30分前でも、健康な電池との差は0.1Vに届かない
        let w = weak(0.6);
        let before = w.minutes_to_cutoff() - 30.0;
        let p = *w.run().iter().find(|p| p.t_min >= before).unwrap();
        assert!(p.healthy_v() - p.pack_v() < 0.1, "差={}", p.healthy_v() - p.pack_v());
    }

    #[test]
    fn voltages_never_go_negative() {
        assert!(weak(0.4).run().iter().all(|p| p.weak_v >= 0.0 && p.good_v > 0.0));
    }
}
