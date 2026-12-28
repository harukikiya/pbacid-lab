//! 正解役: ほんとうの残量を知っている電池。
//!
//! 本体（[`crate::cell::Battery`]）と同じ式で、残量、端子の電流と電圧を計算する。
//! 推定器（[`super::coulomb`] など4つ）が見られるのは、センサーを通した電流と電圧だけ。
//! ここで計算した残量は、答え合わせにしか使わない。
//!
//! ## 本体に足したもの
//!
//! 正解役と推定器が同じ式だと、推定は当たって当たり前になる。そこで、実際の電池で
//! 推定を難しくしている事情を4つ足し、推定器には教えないことにした。
//!
//! 1. **充電中の電圧は発電機が決める。** 走っているあいだ、端子の電圧は発電機の設定
//!    （ここでは14.4V）に張りつき、残量を映さない。
//! 2. **表面電荷。** 充電のあと、電圧が何時間も高めに残る。極板の表面だけが先に
//!    充電された状態で、残量が増えたわけではない。
//! 3. **自己放電。** 電池の中で減るので、電流計には映らない。
//! 4. **個体差。** 容量、内部抵抗、充電で入る割合が、設計値と違う（[`Case`]）。
//!
//! ## 本体から外したもの
//!
//! 本体のPeukert効果は、大電流のとき残量そのものを余分に減らす。実際には、
//! 大電流で「取り出しにくくなる」だけで、休ませると戻る分が大きい。推定の正解に
//! 入れると、電流の積算だけが不当に悪く見えるので外した（指数を1にしたのと同じ）。
//!
//! ## 仮定の値
//!
//! 発電機の電圧、表面電荷がたまる速さと消える速さは、典型的な大きさに置いた仮定。
//! 表面電荷は4時間で約3分の1、24時間で約0.2%まで減る。Battery Universityの「電圧で残量を
//! 読むには4時間以上、鉛蓄電池では24時間休ませる」という目安（BU-903）と、かけ離れていない。
//! 放電すると表面電荷が早く消えることは省略した。

use super::usage::{Moment, TEMPERATURE_C};
use super::Case;
use crate::cell::BatteryParams;
use crate::patterns::battery_at;

/// 発電機が動いているあいだの端子電圧 (V)。仮定値。
const ALTERNATOR_V: f64 = 14.4;
/// 表面電荷がたまる時定数 (秒)。10分。仮定値。
pub(super) const SURFACE_BUILD_S: f64 = 600.0;
/// 表面電荷が消える時定数 (秒)。4時間。仮定値。
pub(super) const SURFACE_FADE_S: f64 = 4.0 * 3600.0;

/// 正解役の係数。全部の電池で共通。`truth.wgsl` の `Real` と同じ順番。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Real {
    /// 新品のときの容量 (Ah)。
    pub capacity_ah: f32,
    /// 残量0のOCV (V)。
    pub ocv_empty_v: f32,
    /// 残量0から満充電までのOCVの差 (V)。残量が1ポイント（1%）違うと、電圧は約0.01V違う。
    pub ocv_span_v: f32,
    /// 満充電の内部抵抗 (Ω)。
    pub ohm_full: f32,
    /// 残量が減ると足される内部抵抗 (Ω)。`(1 − 残量)²` を掛けて使う。
    pub ohm_low: f32,
    /// 速い分極の抵抗 (Ω)。小さい電流での値。
    pub fast_ohm: f32,
    /// 遅い分極の抵抗 (Ω)。小さい電流での値。
    pub slow_ohm: f32,
    /// 分極の伸びが鈍り始める電流 (A)。
    pub knee_a: f32,
    /// 発電機が動いているあいだの端子電圧 (V)。
    pub alternator_v: f32,
}

impl Real {
    /// 本体の電池から読み取る。本体の係数を変えると、ここも自動で変わる。
    pub fn new() -> Self {
        let p = BatteryParams::automotive_12v();
        let (empty, full) = (battery_at(0.0, TEMPERATURE_C), battery_at(1.0, TEMPERATURE_C));
        let (low, high) = (full.internal_resistance_ohm(), empty.internal_resistance_ohm());
        Self {
            capacity_ah: p.capacity_ah as f32,
            ocv_empty_v: empty.ocv_v() as f32,
            ocv_span_v: (full.ocv_v() - empty.ocv_v()) as f32,
            ohm_full: low as f32,
            ohm_low: (high - low) as f32,
            fast_ohm: p.polarization_fast_resistance_ohm as f32,
            slow_ohm: p.polarization_resistance_ohm as f32,
            knee_a: p.polarization_knee_a as f32,
            alternator_v: ALTERNATOR_V as f32,
        }
    }
}

/// ほんとうの状態。推定器には見えない。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Truth {
    /// 残量（0〜1）。
    pub soc: f32,
    /// 速い分極 (V)。
    pub fast_v: f32,
    /// 遅い分極 (V)。
    pub slow_v: f32,
    /// 表面電荷で上がっている分 (V)。
    pub surface_v: f32,
}

/// 端子でほんとうに起きたこと。センサーのずれとノイズが乗る前の値。
#[derive(Debug, Clone, Copy)]
pub struct Terminal {
    /// 電流 (A)。放電が正。
    pub current_a: f32,
    /// 電圧 (V)。
    pub voltage_v: f32,
}

/// 分極から見た電流 (A)。これに抵抗を掛けると、分極が落ち着く電圧になる。
///
/// 小さい電流ではもとの電流とほぼ同じで、大きくなるほど頭打ちに近づく（150Aが22Aほどになる）。
/// 本体の [`BatteryParams::settled_polarization_v`] から、抵抗を外に出した形。こうしておくと、
/// 速い分極と遅い分極で `asinh` を1回ずつ計算しなくて済む。
pub fn bent_a(current_a: f32, knee_a: f32) -> f32 { knee_a * (current_a / knee_a).asinh() }

impl Truth {
    /// 十分に休んだ、残量 `soc` の電池。
    pub fn rested(soc: f32) -> Self { Self { soc, fast_v: 0.0, slow_v: 0.0, surface_v: 0.0 } }
}

/// 1刻み進め、新しい状態と、端子の電流と電圧を返す。
pub fn step(r: &Real, k: &Case, t: Truth, m: &Moment) -> (Truth, Terminal) {
    let capacity_ah = r.capacity_ah * k.health;
    let engine = m.engine > 0.0;

    // 電流。充電中は、満充電までに足りない量 (Ah) と同じ大きさの電流 (A) が入る
    // （ちょい乗りの計算と同じ、アンペアアワー則）。放電が正なので、充電は負になる
    let current_a = if engine { (t.soc - 1.0) * capacity_ah } else { m.load_a };

    // 残量。充電では、流した量の一部がガスや熱になって入らない
    let ah = current_a * m.dt_s / 3600.0;
    let used_ah = if engine { ah * k.charge_in } else { ah };
    let soc = (t.soc - used_ah / capacity_ah - m.leak).clamp(0.0, 1.0);

    // 分極は、いまの電流で決まる行き先へ少しずつ近づく（1次遅れ）。
    // keep は、行き先までの差が何割残るか
    let toward = |now: f32, goal: f32, keep: f32| goal + (now - goal) * keep;
    let bent = bent_a(current_a, r.knee_a);
    let fast_v = toward(t.fast_v, bent * r.fast_ohm, m.keep_fast);
    let slow_v = toward(t.slow_v, bent * r.slow_ohm, m.keep_slow);
    // 表面電荷は、充電中にたまり、それ以外では消えていく
    let surface_v = toward(t.surface_v, if engine { k.surface_v } else { 0.0 }, m.keep_surface);

    // 端子電圧 = OCV − I·R − 分極 ＋ 表面電荷。発電機が動いていれば、その設定の電圧
    let used = 1.0 - soc;
    let ohm = (r.ohm_full + r.ohm_low * used * used) * k.resistance;
    let own_v = r.ocv_empty_v + r.ocv_span_v * soc - current_a * ohm - fast_v - slow_v + surface_v;
    let voltage_v = if engine { r.alternator_v } else { own_v };

    (Truth { soc, fast_v, slow_v, surface_v }, Terminal { current_a, voltage_v })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::Battery;
    use crate::estimate::usage::Usage;

    #[test]
    fn matches_the_main_model_while_discharging() {
        // 足したものを全部なくせば、本体の電池と同じ動きになるはず
        let params = BatteryParams { peukert_k: 1.0, initial_soc: 0.8, ..BatteryParams::automotive_12v() };
        let mut main = Battery::new(params);
        let (r, k) = (Real::new(), Case::design());
        let mut t = Truth::rested(0.8);
        for m in Usage::Commute.diary().moments.iter().filter(|m| m.engine == 0.0).take(3000) {
            let m = Moment { leak: 0.0, ..*m };
            main.step(m.load_a as f64, m.dt_s as f64);
            let (next, end) = step(&r, &k, t, &m);
            t = next;
            // 32ビットの小数は、小さな数を何千回も足すと下の桁がずれる。0.01ポイントまでは許す
            assert!((main.soc() - t.soc as f64).abs() < 1e-4);
            let gap_v = main.terminal_voltage_v(m.load_a as f64) - end.voltage_v as f64;
            assert!(gap_v.abs() < 2e-4, "電圧の差 {gap_v}");
        }
        assert!(t.soc < 0.75, "放電して減っている");
    }

    #[test]
    fn surface_charge_lifts_voltage_but_not_charge() {
        let (r, plain) = (Real::new(), Case::design());
        let shiny = Case { surface_v: 0.1, ..plain };
        let (mut a, mut b) = (Truth::rested(0.7), Truth::rested(0.7));
        let mut lift = 0.0f32;
        for m in &Usage::Commute.diary().moments {
            let ((na, ea), (nb, eb)) = (step(&r, &plain, a, m), step(&r, &shiny, b, m));
            (a, b) = (na, nb);
            assert_eq!(a.soc, b.soc, "残量は変わらない");
            lift = lift.max(eb.voltage_v - ea.voltage_v);
        }
        assert!((0.05..0.1).contains(&lift), "停めた直後に高めに出る: {lift}");
    }

    #[test]
    fn voltage_tells_nothing_while_the_engine_runs() {
        let r = Real::new();
        let drive = Usage::Commute.diary().moments.into_iter().find(|m| m.engine > 0.0).unwrap();
        let volt = |soc| step(&r, &Case::design(), Truth::rested(soc), &drive).1.voltage_v;
        assert_eq!(volt(0.3), volt(0.9));
    }
}
