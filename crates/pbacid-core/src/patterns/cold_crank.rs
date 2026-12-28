//! 寒い朝の始動: 同じ電池でも、冷えると電圧がどこまで落ちるか。
//!
//! 使うのは本体の式そのまま。低温で内部抵抗が増えるので、同じ電流でも
//! `I·R` が大きくなる。減っている電池ほど、寒さの分も大きく出る（[`exhaustion_drop_v`]）。
//! エンジン側が重くなって電流が増える効果は、
//! 電流を自分で動かして確かめる。
//!
//! 省略: 始動の瞬間の突入電流、回転にともなう脈動、放電による発熱。

use super::{battery_at, crank_pass_v, exhaustion_drop_v};

/// 始動の条件。
#[derive(Debug, Clone, Copy)]
pub struct ColdCrank {
    /// 温度 (℃)。
    pub temperature_c: f64,
    /// 始動する前の残量（0〜1）。
    pub soc: f64,
    /// 始動の電流 (A)。
    pub current_a: f64,
}

/// ある時刻の状態。
#[derive(Debug, Clone, Copy)]
pub struct CrankPoint {
    /// 始動を始めてからの時間 (秒)。負は始動の前。
    pub t_s: f64,
    /// 端子電圧 (V)。
    pub voltage_v: f64,
}

/// 始動を続ける時間 (秒)。本体のプリセットと同じ。
pub const CRANK_S: f64 = 3.0;
/// 前後も含めて記録する範囲 (秒)。
const BEFORE_S: f64 = 1.0;
const AFTER_S: f64 = 8.0;
/// 刻み (秒)。
const DT_S: f64 = 0.05;

impl ColdCrank {
    /// 始動の1秒前から、止めて8秒後までの端子電圧。
    pub fn run(&self) -> Vec<CrankPoint> {
        let mut b = battery_at(self.soc, self.temperature_c);
        let steps = |s: f64| (s / DT_S).round() as i32;
        (-steps(BEFORE_S)..=steps(CRANK_S + AFTER_S))
            .map(|i| {
                let t_s = i as f64 * DT_S;
                // i番目の点は、直前の刻みを進めたあとの状態
                let on = i > 0 && i <= steps(CRANK_S);
                let current = if on { self.current_a } else { 0.0 };
                if i > 0 { b.step(current, DT_S); }
                let voltage_v = b.terminal_voltage_v(current)
                    - exhaustion_drop_v(current, b.soc(), self.temperature_c);
                CrankPoint { t_s, voltage_v }
            })
            .collect()
    }

    /// 始動中のいちばん低い電圧 (V)。始動の終わりに出る。
    pub fn min_voltage_v(&self) -> f64 {
        let mut b = battery_at(self.soc, self.temperature_c);
        b.step(self.current_a, CRANK_S);
        b.terminal_voltage_v(self.current_a)
            - exhaustion_drop_v(self.current_a, b.soc(), self.temperature_c)
    }

    /// 負荷試験の合格電圧を下回らずに始動できるか。
    pub fn passes(&self) -> bool { self.min_voltage_v() >= crank_pass_v(self.temperature_c) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(temperature_c: f64, soc: f64) -> ColdCrank {
        ColdCrank { temperature_c, soc, current_a: 150.0 }
    }

    #[test]
    fn colder_or_emptier_drops_deeper() {
        assert!(at(-20.0, 0.9).min_voltage_v() < at(0.0, 0.9).min_voltage_v());
        assert!(at(0.0, 0.9).min_voltage_v() < at(25.0, 0.9).min_voltage_v());
        assert!(at(0.0, 0.5).min_voltage_v() < at(0.0, 0.9).min_voltage_v());
    }

    #[test]
    fn min_matches_lowest_point_of_run() {
        // 分極もSOCも厳密解で進むので、刻みを変えても最低電圧は変わらない
        let c = at(-10.0, 0.7);
        let low = c.run().iter().map(|p| p.voltage_v).fold(f64::MAX, f64::min);
        assert!((low - c.min_voltage_v()).abs() < 1e-3, "{low} vs {}", c.min_voltage_v());
    }

    #[test]
    fn recovers_after_cranking() {
        let run = at(-10.0, 0.9).run();
        let last = run[run.len() - 1].voltage_v;
        assert!(last > at(-10.0, 0.9).min_voltage_v() + 1.0);
        assert!(last < run[0].voltage_v, "遅い分極が残るので、すぐには元に戻らない");
    }

    #[test]
    fn full_battery_passes_when_warm_and_empty_one_does_not() {
        assert!(at(25.0, 0.9).passes());
        assert!(!at(25.0, 0.1).passes());
    }
}
