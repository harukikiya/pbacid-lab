//! 条件を2000通り振って、始動の計算と実測を統計で比べた表を出す。
//!
//! `cargo run --release --example spread`
//!
//! 何を振るか、その幅の根拠は `measured/spread.rs` の先頭。

use pbacid_core::measured::crank::{pulses, Pulse, FIT_TEMPS_C};
use pbacid_core::measured::spread::*;

fn main() {
    let p = pulses();

    println!("振る幅");
    println!("  始めの残量  計算より最大で {} 少ない（25、15、5、−5、−15℃）",
        TEMPS_C.map(|t| format!("{:.1}%", missing_limit(&p, t) * 100.0)).join("、"));
    let (weak, strong) = COOLING_W_PER_M2K;
    let most = |cooling: f64| warming_k(&p, cooling).into_iter().fold(0.0, f64::max);
    println!("  液の温度    気温より最大で {:.1}〜{:.1}℃高い", most(strong), most(weak));
    println!("  容量        15Ahの±{:.0}%（仮定）", CAPACITY_SPREAD * 100.0);

    let now = simulate(&p, Formula::Now, Vary::ALL, RUNS, SEED);
    show("いまの式", &p, &now);
    show("直す前の式", &p, &simulate(&p, Formula::Before, Vary::ALL, RUNS, SEED));

    println!("\n1つだけ振ったときの、差の幅の広さ（2〜11回目、V）");
    println!("              25℃   15℃    5℃   −5℃  −15℃");
    for (name, runs) in one_at_a_time(&p) {
        let widths = TEMPS_C.map(|t| {
            let gap = compare(&p, &runs, near_full_at(t)).gap_v;
            format!("{:6.2}", gap.high - gap.low)
        });
        println!("  {name}\t{}", widths.join(""));
    }

    println!("\n式が正しいとしたら");
    println!("  差の大きさが実測と同じ {:.2}V 以上になる割合: {:.1}%（5000組のうち）",
        gap_size_v(&p), chance_if_right(5000, SEED) * 100.0);
    let error = left_out_error_v(&p);
    println!("  5℃を抜いて合わせ、5℃を当てたときの外れ: {error:+.2}V");
    let wider = Vary { formula_error_v: error.abs(), ..Vary::ALL };
    let c = compare(&p, &simulate(&p, Formula::Now, wider, RUNS, SEED), |p| {
        p.count > 1 && !FIT_TEMPS_C.contains(&p.temperature_c)
    });
    println!("  その外れも足すと、使っていない15℃と−5℃は {}回中{}回が幅に入る", c.count, c.inside);
}

/// 気温ごとの表を1つ出す。
fn show(name: &str, p: &[Pulse], runs: &[Run]) {
    println!("\n{name}: 3秒後の電圧、計算−実測 (V)");
    println!("  気温          差の平均 [95%の幅]        低かった割合  幅に入った   ばらつき 実測 → 計算");
    for t in TEMPS_C {
        for part in PARTS {
            let c = compare(p, runs, |p| p.temperature_c == t && part.holds(p));
            if c.count == 0 { continue; } // −15℃は、11回目までしか3秒流せていない
            println!(
                "  {t:>3}℃ {:<8}\t{:+.2} [{:+.2}, {:+.2}]\t{:>5.0}%\t{:>3}/{}\t{:.2} → {:.2}",
                part.name(), c.gap_v.middle, c.gap_v.low, c.gap_v.high, c.lower_share * 100.0,
                c.inside, c.count, c.measured_sd_v, c.calculated_sd_v.middle,
            );
        }
    }
    let all = compare(p, runs, |p| Part::All.holds(p));
    println!("  全部で {}回中{}回が、95%の幅に入った", all.count, all.inside);
}
