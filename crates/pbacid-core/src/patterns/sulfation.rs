//! サルフェーション: 減らしたまま放置すると、充電しても戻らなくなる。
//!
//! 極板の活物質を、合計が1になる3つに分けて数える。
//!
//! ```text
//! s: 充電された状態（放電に使える）
//! a: 放電でできた、まだ細かい硫酸鉛（充電で s に戻る）
//! h: 粗く育って硬くなった硫酸鉛（充電しても戻らない）
//!
//! 放置中:  da/dt = −a/τ,  dh/dt = +a/τ
//! ```
//!
//! 戻らない `h` のぶんだけ容量が減る。硫酸も結晶に取られたままなので、
//! 充電し終えても比重が元の値まで上がらない。
//!
//! 硬くなる時定数 `τ` には合う出典がなく、画面で動かせる仮定にしてある。
//! 「低い残量で数週間から数か月置くと戻らなくなる」（Battery University）
//! という桁に合わせた。温度は「10℃上がるごとに2倍速い」と仮定した。
//!
//! 省略: 放置中の自己放電、弱い電流での回復充電、極板の脱落や腐食。

/// 放置の条件。
#[derive(Debug, Clone, Copy)]
pub struct Sulfation {
    /// 放置を始めるときの残量（0〜1）。
    pub soc_left: f64,
    /// 放置する週数。
    pub weeks: u32,
    /// 気温 (℃)。
    pub temperature_c: f64,
    /// 25℃で硬くなる時定数 (日)。仮定値。
    pub harden_days: f64,
}

/// 極板の状態。3つの合計は常に1。
#[derive(Debug, Clone, Copy)]
pub struct Plate {
    /// 充電された割合。
    pub charged: f64,
    /// 充電で戻せる硫酸鉛の割合。
    pub soft: f64,
    /// 戻らない硫酸鉛の割合。
    pub hard: f64,
}

impl Plate {
    /// 満充電の比重 (1.265) と空の比重 (1.100) の間を、充電された割合で結ぶ。
    pub fn specific_gravity(&self) -> f64 { 1.100 + (1.265 - 1.100) * self.charged }

    /// 満充電にする。戻せるぶんだけが戻る。
    pub fn recharge(self) -> Plate {
        Plate { charged: self.charged + self.soft, soft: 0.0, hard: self.hard }
    }
}

impl Sulfation {
    /// 放置を始めてからの1日ごとの状態。最後の点の次に [`Plate::recharge`] を
    /// すれば、充電後の状態になる。
    pub fn run(&self) -> Vec<Plate> {
        let speed = 2f64.powf((self.temperature_c - 25.0) / 10.0);
        let keep = (-speed / self.harden_days).exp(); // 1日で細かいまま残る割合
        let mut p = Plate { charged: self.soc_left, soft: 1.0 - self.soc_left, hard: 0.0 };
        let mut log = vec![p];
        for _ in 0..self.weeks * 7 {
            let hardened = p.soft * (1.0 - keep);
            p = Plate { charged: p.charged, soft: p.soft - hardened, hard: p.hard + hardened };
            log.push(p);
        }
        log
    }

    /// 放置のあと満充電にしたときに使える容量の割合。
    pub fn capacity_after(&self) -> f64 {
        let run = self.run();
        run[run.len() - 1].recharge().charged
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(soc_left: f64, weeks: u32) -> Sulfation {
        Sulfation { soc_left, weeks, temperature_c: 25.0, harden_days: 90.0 }
    }

    #[test]
    fn parts_always_add_up_to_one() {
        for p in left(0.3, 26).run() {
            assert!((p.charged + p.soft + p.hard - 1.0).abs() < 1e-12);
        }
        let run = left(0.3, 26).run();
        let after = run[run.len() - 1].recharge();
        assert!((after.charged + after.soft + after.hard - 1.0).abs() < 1e-12);
    }

    #[test]
    fn immediate_recharge_loses_nothing() {
        assert!((left(0.3, 0).capacity_after() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn longer_deeper_hotter_loses_more() {
        assert!(left(0.3, 12).capacity_after() < left(0.3, 4).capacity_after());
        assert!(left(0.2, 8).capacity_after() < left(0.8, 8).capacity_after());
        let hot = Sulfation { temperature_c: 35.0, ..left(0.3, 8) };
        assert!(hot.capacity_after() < left(0.3, 8).capacity_after());
    }

    #[test]
    fn full_battery_does_not_sulfate() {
        assert!((left(1.0, 52).capacity_after() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn gravity_stays_low_after_recharge() {
        let run = left(0.3, 12).run();
        let after = run[run.len() - 1].recharge();
        assert!(after.specific_gravity() < 1.265 - 0.01);
    }
}
