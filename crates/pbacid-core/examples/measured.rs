//! 公開データに合わせた係数と、実測とのずれを表示する。
//!
//! `cargo run --example measured`
//!
//! 係数を合わせるのに使ったデータと、使っていないデータを分けて出す。当てになるのは
//! 使っていないほうのずれ。合わせたデータに合うのは当たり前なので。

use pbacid_core::cell::BatteryParams;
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
}

/// 満充電から始めて、全体のずれを測る。
fn full_start(p: &BatteryParams, samples: &[Sample]) -> f64 {
    rms_error_v(&replay(p, 1.0, samples), samples, 0.0)
}

fn show(name: &str, before: &BatteryParams, after: &BatteryParams, error: impl Fn(&BatteryParams) -> f64) {
    println!("  {name}: {:.0} → {:.0}", error(before) * 1e3, error(after) * 1e3);
}
