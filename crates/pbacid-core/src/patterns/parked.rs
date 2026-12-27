//! 暗電流の放置: 車を停めたまま、何日目まで始動できるか。
//!
//! 毎日、暗電流と自己放電のぶんだけ残量が減る。その日に始動したら電圧が
//! どこまで落ちるかを [`ColdCrank`] で計算し、合否の目安と比べる。
//! 始動は「もしその日にかけたら」の計算で、残量は使わない。
//!
//! 自己放電は「20℃で1か月に約3%、10℃上がるごとに約2倍」とした
//! （Battery University）。電池の種類や古さで大きく変わる。
//!
//! 省略: 気温の日ごとの変化、放置中に進むサルフェーション。

use super::{battery_at, cold_crank::ColdCrank};

/// 20℃での自己放電（1日あたりの残量の割合）。
const SELF_DISCHARGE_PER_DAY: f64 = 0.03 / 30.0;

/// 放置の条件。
#[derive(Debug, Clone, Copy)]
pub struct Parked {
    /// 暗電流 (A)。
    pub dark_a: f64,
    /// 気温 (℃)。
    pub temperature_c: f64,
    /// 停めたときの残量（0〜1）。
    pub initial_soc: f64,
    /// 始動の電流 (A)。
    pub crank_a: f64,
}

/// ある日の状態。
#[derive(Debug, Clone, Copy)]
pub struct ParkedDay {
    /// 停めてからの日数。
    pub day: u32,
    /// 残量（0〜1）。
    pub soc: f64,
    /// その日に始動したときの最低電圧 (V)。
    pub crank_v: f64,
    /// 合否の目安を満たすか。
    pub passes: bool,
}

/// 自己放電の速さ（1日あたりの残量の割合）。
pub fn self_discharge_per_day(temperature_c: f64) -> f64 {
    SELF_DISCHARGE_PER_DAY * 2f64.powf((temperature_c - 20.0) / 10.0)
}

impl Parked {
    /// 0日目から `days` 日目まで。
    pub fn run(&self, days: u32) -> Vec<ParkedDay> {
        let mut soc = self.initial_soc;
        (0..=days)
            .map(|day| {
                if day > 0 {
                    let mut b = battery_at(soc, self.temperature_c);
                    b.step(self.dark_a, 86_400.0);
                    soc = (b.soc() - self_discharge_per_day(self.temperature_c)).max(0.0);
                }
                let crank = ColdCrank {
                    temperature_c: self.temperature_c, soc, current_a: self.crank_a,
                };
                ParkedDay { day, soc, crank_v: crank.min_voltage_v(), passes: crank.passes() }
            })
            .collect()
    }

    /// 始動できる最後の日。初日からできなければ `None`。
    pub fn last_startable_day(&self, days: u32) -> Option<u32> {
        self.run(days).iter().take_while(|d| d.passes).last().map(|d| d.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parked(dark_a: f64, temperature_c: f64) -> Parked {
        Parked { dark_a, temperature_c, initial_soc: 0.9, crank_a: 150.0 }
    }

    #[test]
    fn soc_only_goes_down() {
        let run = parked(0.05, 20.0).run(120);
        assert!(run.windows(2).all(|w| w[1].soc <= w[0].soc));
        assert!(run.iter().all(|d| (0.0..=1.0).contains(&d.soc)));
    }

    #[test]
    fn larger_dark_current_shortens_the_wait() {
        let small = parked(0.03, 20.0).last_startable_day(365).unwrap();
        let large = parked(0.10, 20.0).last_startable_day(365).unwrap();
        assert!(large < small, "{large} < {small}");
    }

    #[test]
    fn once_it_fails_it_stays_failed() {
        let run = parked(0.05, 0.0).run(200);
        let first_fail = run.iter().position(|d| !d.passes).unwrap();
        assert!(run[first_fail..].iter().all(|d| !d.passes));
    }

    #[test]
    fn self_discharge_doubles_every_ten_degrees() {
        let ratio = self_discharge_per_day(30.0) / self_discharge_per_day(20.0);
        assert!((ratio - 2.0).abs() < 1e-12);
    }
}
