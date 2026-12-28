//! 公開データに合わせた係数と、実測とのずれを表示する。
//!
//! `cargo run --example measured`
//!
//! 係数を合わせるのに使ったデータと、使っていないデータを分けて出す。当てになるのは
//! 使っていないほうのずれ。合わせたデータに合うのは当たり前なので。

use pbacid_core::cell::{Battery, BatteryParams};
use pbacid_core::measured::crank::*;
use pbacid_core::measured::*;

fn main() {
    let before = automotive_scaled_to(VRLA_CAPACITY_AH);
    let after = vrla_17ah();

    println!("密閉型17Ah: 実測から求めた係数（丸める前）");
    let p = fitted_vrla_17ah();
    println!("  比重 満 {:.3} / 空 {:.3}", p.specific_gravity_full, p.specific_gravity_empty);
    println!("  オーム抵抗 {:.1}mΩ", p.resistance_base_ohm * 1e3);
    println!("  速い分極 {:.0}mΩ", p.polarization_fast_resistance_ohm * 1e3);
    println!("  遅い分極 {:.0}mΩ、時定数 {:.0}秒", p.polarization_resistance_ohm * 1e3, p.relaxation_tau_s);
    println!("  Peukert指数 {:.2}", peukert_from_runs(&constant_current_runs()));

    println!("\n電圧のずれ（RMS、mV）         既定値を換算 → 合わせた係数");
    let battery2 = parse(data::GITT_BATTERY2);
    // 終わりの1割は電圧が急に落ち、直線のOCVでは追えないので分けて見る
    show("[合わせた] 電池2 終わりの1割を除く", &before, &after, |p| {
        full_start(p, first_part(&battery2, 0.9))
    });
    show("[合わせた] 電池2 空まで", &before, &after, |p| full_start(p, &battery2));
    let battery1 = parse(data::GITT_BATTERY1);
    show("[使わず] 電池1 残量19%まで", &before, &after, |p| full_start(p, &battery1));
    // 始めの残量は最初の2時間だけで決め、そのあとを予測したずれを測る
    for run in constant_current_runs() {
        let name = format!("[使わず] 別の1個 {:.1}A 終わりの1割を除く", mean_current_a(&run));
        show(&name, &before, &after, |p| {
            let soc = initial_soc_from_start(p, &run, 7200.0);
            let part = first_part(&run, 0.9);
            rms_error_v(&replay(p, soc, part), part, 7200.0)
        });
    }

    println!("\n車載AGM 92Ah: 10秒流したときの電圧の下がり幅（V、残量80%）");
    println!("  電流    論文の表   100Aに合わせた係数   既定値を換算");
    let scaled = automotive_scaled_to(92.0);
    for r in pulse_rows().iter().filter(|r| r.soc == 0.8) {
        println!(
            "  {:>4.0}A   {:.3}      {:.3}                {:.3}",
            r.current_a,
            r.drop_v(10.0),
            pulse_drop_v(&agm_92ah_crank(), r.soc, r.current_a, 10.0),
            pulse_drop_v(&scaled, r.soc, r.current_a, 10.0),
        );
    }
    crank();
}

/// 始動用15Ahに200Aを3秒流したときの、3秒後の電圧。
fn crank() {
    let used = pulses_for_fitting();
    let shape = fit_shape(&used);
    let (ohm, slope) = fit_temperature(&used, &shape);
    println!("\n始動用15Ah: 200Aを3秒の測定から求めた係数（丸める前）");
    println!("  オーム抵抗（25℃） {:.1}mΩ、気温の傾き {slope:.4}（本体の式は0.034）", ohm * 1e3);
    println!("  速い分極 {:.1}mΩ、{:.2}秒", shape.fast_ohm * 1e3, shape.fast_tau_s);
    println!("  遅い分極 {:.1}mΩ、{:.0}秒", shape.slow_ohm * 1e3, shape.slow_tau_s);

    println!("\n  3秒後の電圧（V）    実測   合わせた係数   気温の効きだけ本体の式");
    for t in [25.0, 15.0, 5.0, -5.0, -15.0] {
        // 2〜11回目と、12回目より後に分ける。−15℃は11回で終わるので、後のほうがない
        for near_full in [true, false] {
            let part: Vec<Pulse> = pulses()
                .into_iter()
                .filter(|p| p.temperature_c == t && p.is_near_full() == near_full && p.count > 1)
                .collect();
            if part.is_empty() { continue; }
            let mean = |f: &dyn Fn(&Pulse) -> f64| part.iter().map(f).sum::<f64>() / part.len() as f64;
            let part_name = if near_full { "2〜11回目" } else { "12回目〜 " };
            let used = if near_full && FIT_TEMPS_C.contains(&t) { "[合わせた]" } else { "[使わず]  " };
            println!(
                "  {used} {t:>3.0}℃ {part_name} {:>5.2}   {:>5.2}          {:>5.2}",
                mean(&|p| p.load_v[9]),
                mean(&|p| predict_v(&sli_15ah_crank(t), p)[9]),
                mean(&|p| predict_v(&sli_15ah_crank_with_built_in_temperature(t), p)[9]),
            );
        }
    }

    println!("\n参考: 既定の45Ahに150Aを3秒流し、気温の傾きだけを替える（残量90%）");
    println!("  気温   今の式（0.034）   測定から（{TEMPERATURE_SLOPE_PER_C}）");
    for t in [25.0, 0.0, -15.0] {
        let now = BatteryParams { temperature_c: t, ..BatteryParams::automotive_12v() };
        // 2つの組は、オーム抵抗の土台だけが違う。その比が、傾きの違いの分にあたる
        let ratio = sli_15ah_crank(t).resistance_base_ohm
            / sli_15ah_crank_with_built_in_temperature(t).resistance_base_ohm;
        let after = |scale: f64| {
            let resistance_base_ohm = now.resistance_base_ohm * scale;
            let mut b = Battery::new(BatteryParams { resistance_base_ohm, ..now.clone() });
            b.step(150.0, 3.0);
            b.terminal_voltage_v(150.0)
        };
        println!("  {t:>3.0}℃   {:>5.2}V            {:>5.2}V", after(1.0), after(ratio));
    }
}

/// 満充電から始めて、全体のずれを測る。
fn full_start(p: &BatteryParams, samples: &[Sample]) -> f64 {
    rms_error_v(&replay(p, 1.0, samples), samples, 0.0)
}

fn show(name: &str, before: &BatteryParams, after: &BatteryParams, error: impl Fn(&BatteryParams) -> f64) {
    println!("  {name}: {:.0} → {:.0}", error(before) * 1e3, error(after) * 1e3);
}
