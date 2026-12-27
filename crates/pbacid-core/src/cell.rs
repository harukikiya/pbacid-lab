//! バッテリー本体のモデル（車載12V、6セル直列）。
//!
//! ## 端子電圧の分解
//!
//! 端子電圧 `V` は次の3項に分解して考える（電流 `I` は放電を正とする）:
//!
//! ```text
//! V = OCV(SOC, T) − I·R(SOC, T) − V_pol
//! ```
//!
//! - `OCV`: 開回路電圧。十分に休止した（緩和が終わった）状態の電圧で、
//!   SOCの関数。車載ではSOC推定の基準になる。
//! - `I·R`: オーム損。電流を流した瞬間に現れ、止めた瞬間に消える。
//! - `V_pol`: 分極（過電圧）。電極表面の濃度勾配などに起因し、
//!   電流を止めてもすぐには消えず、時定数 `τ` で指数関数的に緩和する。
//!
//! したがって充放電を止めた直後の端子電圧はOCVではなく、
//! `V_pol` の緩和とともにOCVへ**漸近（収束）**する。本モデルでは分極を
//! 速い成分（秒オーダー、電荷移動など）と遅い成分（分〜時間、濃度分極）の
//! 2つの1次遅れで表す。クランキング直後は速い成分が数十秒で戻り、
//! 遅い成分が数十分かけて消える、という二段の回復が見える。
//! 「停止直後の電圧でSOCを判定してはいけない」のはこのためで、
//! 実務では数十分〜数時間の休止後の電圧をOCVとして読む。
//!
//! ## OCVと比重の関係
//!
//! 経験式として、セルあたり `OCV_cell (V) ≈ 比重 + 0.845` がよく使われる。
//! 比重は満充電で約1.265、放電終止付近で約1.10。
//! 本モデルでは比重をSOCの線形関数とし、そこからOCVを導く。
//!
//! ## Peukert効果
//!
//! 大電流で放電すると、取り出せる容量は定格（通常20時間率）より減る。
//! Peukert式 `C_eff = C_rated · (I_rated / I)^(k−1)`（k: Peukert指数、
//! 鉛蓄電池で典型的に1.1〜1.3）で実効容量を補正する。
//! クランキングのような大電流短時間放電で効いてくる。

use crate::acid::resistivity_ratio;

/// 寒さでオーム抵抗が増える式。どれも25℃で1倍になる。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColdLaw {
    /// 1℃冷えるごとに、同じ割合で増える: `exp(傾き × (25 − T))`。かっこの中は傾き (1/℃)。
    SameRate(f64),
    /// 液（硫酸）が受け持つ割合だけが、測った抵抗率のとおりに増える。残りの、格子や
    /// つなぎ目の鉛は変わらないとみなす。かっこの中は、25℃で液が受け持つ割合（0〜1）。
    ///
    /// ```text
    /// R(T) = R(25℃) × ( (1 − 割合)  +  割合 × ρ(T)/ρ(25℃) )
    ///                    鉛の部分       硫酸の部分
    /// ```
    ///
    /// `ρ` は [`crate::acid`]。寒くなるほど増え方が急になる。
    AcidShare(f64),
}

impl ColdLaw {
    /// 25℃のときの何倍か。
    pub fn factor(self, temperature_c: f64) -> f64 {
        match self {
            ColdLaw::SameRate(slope) => (slope * (25.0 - temperature_c)).exp(),
            ColdLaw::AcidShare(share) => 1.0 - share + share * resistivity_ratio(temperature_c),
        }
    }
}

/// バッテリーのパラメータ。既定値は車載12Vスターターバッテリーの典型オーダー。
#[derive(Debug, Clone)]
pub struct BatteryParams {
    /// 直列セル数。車載12V系は6。
    pub cells: u32,
    /// 定格容量 (Ah)（20時間率）。
    pub capacity_ah: f64,
    /// Peukert指数 k（無次元、1.0で効果なし）。
    pub peukert_k: f64,
    /// 満充電時の電解液比重（無次元、典型1.265）。
    pub specific_gravity_full: f64,
    /// 放電終止付近（SOC=0）の比重（典型1.10）。
    pub specific_gravity_empty: f64,
    /// 基準内部抵抗 (Ω)（SOC=1、25℃でのバッテリー全体）。
    pub resistance_base_ohm: f64,
    /// 寒さで内部抵抗が増える式。
    pub cold: ColdLaw,
    /// 分極の伸びが鈍り始める電流 (A)。
    ///
    /// これよりずっと小さい電流では、分極は電流に比例する。大きい電流では、電流を2倍に
    /// しても少ししか増えない。式と理由は [`BatteryParams::settled_polarization_v`]。
    /// `f64::INFINITY` にすると、どこまでも比例する。
    pub polarization_knee_a: f64,
    /// 速い分極成分の抵抗 (Ω)（電荷移動など、秒オーダーで緩和）。
    /// [`polarization_knee_a`](Self::polarization_knee_a) より小さい電流での値。
    pub polarization_fast_resistance_ohm: f64,
    /// 速い分極成分の時定数 (秒)。
    pub polarization_fast_tau_s: f64,
    /// 遅い分極成分の抵抗 (Ω)（濃度分極）。速い成分と同じく、小さい電流での値。
    pub polarization_resistance_ohm: f64,
    /// 遅い分極緩和の時定数 τ (秒)。分〜時間オーダー。
    /// 拡散グリッドと連動させる場合は濃度勾配から実効τを補正できる
    /// （[`Battery::set_relaxation_tau_s`]）。
    pub relaxation_tau_s: f64,
    /// 充電効率（0〜1）。充電時にSOCへ入る割合。
    pub charge_efficiency: f64,
    /// 初期SOC（0〜1）。
    pub initial_soc: f64,
    /// 温度 (℃)。
    pub temperature_c: f64,
}

impl BatteryParams {
    /// 車載12Vスターターバッテリー（45Ah級）の典型パラメータ。
    ///
    /// 大きさは典型的な値で、測ったものではない。次の2つの「形」だけは、別の電池の測定で決めた。
    ///
    /// - 寒さで増える形: 始動用15Ahの、液が受け持つ割合
    ///   （[`crate::measured::crank::ACID_SHARE`]）。
    /// - 分極の伸びが鈍る形: 車載AGM 92Ahの、鈍り始める電流を容量で換算した値
    ///   （[`crate::measured::KNEE_PER_AH`] × 45Ah ＝ 5.6A）。
    ///
    /// 分極の抵抗は、始動の150Aを流し続けたときの電圧が、直す前（速い0.30V、遅い0.60V）と
    /// 同じになるように置いた。前の値は始動を思い描いて決めたものだったため。小さい電流での
    /// 抵抗として見ると、前の6.7倍になる。
    pub fn automotive_12v() -> Self {
        Self {
            cold: ColdLaw::AcidShare(0.43),
            polarization_knee_a: 5.6,
            polarization_fast_resistance_ohm: 0.0135,
            polarization_resistance_ohm: 0.027,
            ..Self::automotive_12v_before()
        }
    }

    /// 2026年12月に式を直す前の既定値。直した効果を比べるためだけに残してある。
    ///
    /// 寒さでは「10℃下がるごとに約1.4倍」、分極は「電流×抵抗」。
    pub fn automotive_12v_before() -> Self {
        Self {
            cells: 6,
            capacity_ah: 45.0,
            peukert_k: 1.20,
            specific_gravity_full: 1.265,
            specific_gravity_empty: 1.100,
            resistance_base_ohm: 0.006,
            cold: ColdLaw::SameRate(0.034),
            polarization_knee_a: f64::INFINITY,
            polarization_fast_resistance_ohm: 0.002,
            polarization_fast_tau_s: 5.0,
            polarization_resistance_ohm: 0.004,
            relaxation_tau_s: 900.0,
            charge_efficiency: 0.90,
            initial_soc: 0.90,
            temperature_c: 25.0,
        }
    }

    /// 電流 `current_a` を流し続けたときに、分極が落ち着く電圧 (V)。
    ///
    /// ```text
    /// V = R × I_knee × asinh(I / I_knee)
    ///
    /// 電流が小さい  V ≈ R × I                   （比例）
    /// 電流が大きい  V ≈ R × I_knee × ln(2I / I_knee)  （電流が10倍でも、同じ幅だけ増える）
    /// ```
    ///
    /// `asinh` は、電極反応の速さを表すButler–Volmerの式を、電圧について解くと出てくる形
    /// （行きと帰りの反応が同じだけ起こりやすい、とした場合）。反応は、少し電圧をかけるだけで
    /// 指数関数的に速くなる。だから、大きい電流を流すのに、電流ほどには電圧が要らない。
    ///
    /// ここでは濃度分極にも同じ形を使う。物理としては別の現象だが、車載AGMの測定では、
    /// 数秒で育つ分極も、10秒近くかけて育つ分極も、同じ曲がり方をしていた
    /// （[`crate::measured`]）。
    pub fn settled_polarization_v(&self, current_a: f64, resistance_ohm: f64) -> f64 {
        let knee = self.polarization_knee_a;
        if knee.is_infinite() { return resistance_ohm * current_a; }
        resistance_ohm * knee * (current_a / knee).asinh()
    }
}

/// バッテリーの状態と時間発展。
#[derive(Debug, Clone)]
pub struct Battery {
    params: BatteryParams,
    /// 充電状態 SOC（0〜1）。
    soc: f64,
    /// 速い分極成分 (V)。
    polarization_fast_v: f64,
    /// 遅い分極成分 (V)（濃度分極）。
    polarization_v: f64,
    /// 経過時間 (秒)。
    elapsed_s: f64,
}

impl Battery {
    /// パラメータからバッテリーを生成する。
    pub fn new(params: BatteryParams) -> Self {
        let soc = params.initial_soc.clamp(0.0, 1.0);
        Self { params, soc, polarization_fast_v: 0.0, polarization_v: 0.0, elapsed_s: 0.0 }
    }

    /// 現在のSOC（0〜1）。
    pub fn soc(&self) -> f64 { self.soc }

    /// 経過時間 (秒)。
    pub fn elapsed_s(&self) -> f64 { self.elapsed_s }

    /// 現在の分極電圧合計 (V)（速い成分＋遅い成分）。
    pub fn polarization_v(&self) -> f64 { self.polarization_fast_v + self.polarization_v }

    /// 電解液比重（SOCの線形関数として近似）。
    pub fn specific_gravity(&self) -> f64 {
        let p = &self.params;
        p.specific_gravity_empty
            + (p.specific_gravity_full - p.specific_gravity_empty) * self.soc
    }

    /// セルあたりOCV (V)。経験式 OCV_cell ≈ 比重 + 0.845。
    pub fn ocv_per_cell_v(&self) -> f64 { self.specific_gravity() + 0.845 }

    /// バッテリー全体のOCV (V)（12V系表示の基本値）。
    pub fn ocv_v(&self) -> f64 { self.ocv_per_cell_v() * self.params.cells as f64 }

    /// 内部抵抗 (Ω)。低SOC・低温で増える簡易モデル。
    ///
    /// 温度依存は [`ColdLaw`] で選ぶ。冬季クランキングで電圧降下が大きい理由の一つ。
    pub fn internal_resistance_ohm(&self) -> f64 {
        let p = &self.params;
        let soc_factor = 1.0 + 1.5 * (1.0 - self.soc).powi(2);
        p.resistance_base_ohm * soc_factor * p.cold.factor(p.temperature_c)
    }

    /// Peukert補正後の実効容量 (Ah)（放電電流 `current_a` > 0 のとき）。
    pub fn effective_capacity_ah(&self, current_a: f64) -> f64 {
        let p = &self.params;
        if current_a <= 0.0 { return p.capacity_ah; }
        let i_rated = p.capacity_ah / 20.0; // 20時間率電流
        // Peukert式は定格より大電流側の補正。低電流側では容量増を
        // 頭打ちにする（暗電流で容量が無限に増える非物理を避ける）。
        let eff = p.capacity_ah * (i_rated / current_a).powf(p.peukert_k - 1.0);
        eff.min(p.capacity_ah * 1.15)
    }

    /// 端子電圧 (V)。`current_a` は放電を正、充電を負とする。
    pub fn terminal_voltage_v(&self, current_a: f64) -> f64 {
        self.ocv_v() - current_a * self.internal_resistance_ohm() - self.polarization_v()
    }

    /// 緩和時定数を外部から差し替える（拡散グリッドの濃度勾配との連動用）。
    ///
    /// 濃度勾配から τ を求めるには
    /// [`crate::diffusion::DiffusionGrid::relaxation_tau_s`] を使う。
    pub fn set_relaxation_tau_s(&mut self, tau_s: f64) {
        self.params.relaxation_tau_s = tau_s.max(1.0);
    }

    /// 温度を設定する (℃)。
    pub fn set_temperature_c(&mut self, temperature_c: f64) {
        self.params.temperature_c = temperature_c;
    }

    /// 電流 `current_a`（放電正）で `dt_s` 秒進める。
    ///
    /// - SOC: Peukert実効容量で割って積算。充電時は充電効率を掛ける。
    /// - 分極: `dV_pol/dt = (落ち着く電圧 − V_pol)/τ` の厳密解で更新するので、
    ///   大きな `dt` でも安定。落ち着く電圧は [`BatteryParams::settled_polarization_v`]。`I=0` では `V_pol` が指数減衰し、
    ///   端子電圧はOCVへ漸近する（これがOCV収束）。
    pub fn step(&mut self, current_a: f64, dt_s: f64) {
        if dt_s <= 0.0 { return; }
        // SOC更新
        let dq_ah = if current_a >= 0.0 {
            current_a * dt_s / 3600.0 / self.effective_capacity_ah(current_a)
                * self.params.capacity_ah
        } else {
            current_a * dt_s / 3600.0 * self.params.charge_efficiency
        };
        self.soc = (self.soc - dq_ah / self.params.capacity_ah).clamp(0.0, 1.0);
        // 分極の緩和（速い成分・遅い成分とも1次遅れの厳密解）
        let relax = |v: f64, r: f64, tau: f64| {
            let target = self.params.settled_polarization_v(current_a, r);
            target + (v - target) * (-dt_s / tau).exp()
        };
        self.polarization_fast_v = relax(
            self.polarization_fast_v,
            self.params.polarization_fast_resistance_ohm,
            self.params.polarization_fast_tau_s,
        );
        self.polarization_v = relax(
            self.polarization_v,
            self.params.polarization_resistance_ohm,
            self.params.relaxation_tau_s,
        );
        self.elapsed_s += dt_s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bat() -> Battery { Battery::new(BatteryParams::automotive_12v()) }

    #[test]
    fn ocv_full_charge_is_about_12_7v() {
        let mut p = BatteryParams::automotive_12v();
        p.initial_soc = 1.0;
        let b = Battery::new(p);
        assert!((b.ocv_v() - 12.66).abs() < 0.1, "OCV={}", b.ocv_v());
        assert!((b.ocv_per_cell_v() - 2.11).abs() < 0.02);
    }

    #[test]
    fn ocv_increases_monotonically_with_soc() {
        let mut prev = 0.0;
        for i in 0..=10 {
            let mut p = BatteryParams::automotive_12v();
            p.initial_soc = i as f64 / 10.0;
            let v = Battery::new(p).ocv_v();
            assert!(v > prev);
            prev = v;
        }
    }

    #[test]
    fn terminal_voltage_converges_to_ocv_after_stop() {
        // 本クレートの主題: 停止後に端子電圧がOCVへ漸近する
        let mut b = bat();
        for _ in 0..30 { b.step(150.0, 0.1); } // クランキング3秒
        let v_stop = b.terminal_voltage_v(0.0);
        assert!(v_stop < b.ocv_v() - 0.1, "停止直後はOCVより低いはず: {v_stop}");
        let mut prev_gap = b.ocv_v() - v_stop;
        for _ in 0..60 {
            b.step(0.0, 60.0); // 1分刻みで60分
            let gap = b.ocv_v() - b.terminal_voltage_v(0.0);
            assert!(gap >= 0.0 && gap <= prev_gap + 1e-12, "単調に収束するはず");
            prev_gap = gap;
        }
        assert!(prev_gap < 0.01, "60分後はほぼOCV: gap={prev_gap}");
    }

    #[test]
    fn charge_then_stop_converges_from_above() {
        // 充電停止直後はOCVより高く、上から収束する（表面電荷）
        let mut b = bat();
        for _ in 0..3600 { b.step(-5.0, 1.0); }
        assert!(b.terminal_voltage_v(0.0) > b.ocv_v() + 0.005);
        for _ in 0..3600 { b.step(0.0, 1.0); }
        assert!((b.terminal_voltage_v(0.0) - b.ocv_v()).abs() < 0.01);
    }

    #[test]
    fn peukert_reduces_effective_capacity_at_high_current() {
        let b = bat();
        assert!(b.effective_capacity_ah(150.0) < b.effective_capacity_ah(2.25));
        assert!((b.effective_capacity_ah(2.25) - 45.0).abs() < 1e-9);
    }

    #[test]
    fn cold_increases_internal_resistance() {
        let mut b = bat();
        let r25 = b.internal_resistance_ohm();
        b.set_temperature_c(-10.0);
        // 直す前の式では3.3倍だった。測定に合わせた式では1.5倍ほど（crank.rs）
        let times = b.internal_resistance_ohm() / r25;
        assert!((1.4..1.6).contains(&times), "{times}");
    }

    #[test]
    fn cold_laws_agree_at_25_and_bend_differently() {
        let (same, acid) = (ColdLaw::SameRate(0.0134), ColdLaw::AcidShare(0.43));
        assert!((same.factor(25.0) - 1.0).abs() < 1e-12 && (acid.factor(25.0) - 1.0).abs() < 1e-12);
        // 液が受け持つ分がなければ、寒くても変わらない
        assert_eq!(ColdLaw::AcidShare(0.0).factor(-30.0), 1.0);
        // −5℃までは硫酸の式のほうが小さく、−30℃では追いこす
        assert!(acid.factor(-5.0) < same.factor(-5.0) && acid.factor(-30.0) > same.factor(-30.0));
    }

    #[test]
    fn polarization_bends_at_the_knee() {
        let p = BatteryParams { polarization_knee_a: 6.0, ..BatteryParams::automotive_12v() };
        let v = |a: f64| p.settled_polarization_v(a, 0.01);
        // 小さい電流では比例する。充電（負の電流）では、符号だけが変わる
        assert!((v(0.1) / (0.1 * 0.01) - 1.0).abs() < 1e-3);
        assert_eq!(v(-20.0), -v(20.0));
        // 大きい電流では、10倍にするたびに増える幅がそろう（比例なら幅も10倍になる）
        let (first, second) = (v(600.0) - v(60.0), v(6000.0) - v(600.0));
        assert!((first / second - 1.0).abs() < 0.01, "{first} {second}");
        // 折れ曲がりを無限に遠ざけると、比例に戻る
        let straight = BatteryParams { polarization_knee_a: f64::INFINITY, ..p.clone() };
        assert_eq!(straight.settled_polarization_v(150.0, 0.002), 0.3);
    }

    #[test]
    fn new_defaults_keep_cranking_and_lift_small_currents() {
        let (new, old) = (BatteryParams::automotive_12v(), BatteryParams::automotive_12v_before());
        let total = |p: &BatteryParams, a: f64| {
            p.settled_polarization_v(a, p.polarization_fast_resistance_ohm + p.polarization_resistance_ohm)
        };
        // 150Aの始動では、直す前と同じ
        assert!((total(&new, 150.0) / total(&old, 150.0) - 1.0).abs() < 0.01);
        // 2Aでは6倍以上。小さい電流で大きすぎないかは measured.rs で測定と比べている
        assert!((6.0..7.0).contains(&(total(&new, 2.0) / total(&old, 2.0))));
    }

    #[test]
    fn dark_current_drains_slowly() {
        // 暗電流30mAで2週間放置 → SOCが目に見えて下がる
        let mut b = bat();
        let soc0 = b.soc();
        for _ in 0..14 * 24 { b.step(0.03, 3600.0); }
        assert!(b.soc() < soc0 - 0.15, "soc={}", b.soc());
    }

    #[test]
    fn soc_stays_in_range() {
        let mut b = bat();
        for _ in 0..10000 { b.step(200.0, 10.0); }
        assert_eq!(b.soc(), 0.0);
        for _ in 0..10000 { b.step(-50.0, 10.0); }
        assert_eq!(b.soc(), 1.0);
    }
}
