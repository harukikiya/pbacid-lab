//! PINNで硫酸の広がる速さを当て、普通の合わせ方と比べる。
//!
//! `cargo run --release --example pinn`
//!
//! `--release` をつけると、4つの芯がある計算機で20秒ほど。つけないと何十倍も遅い。

use pbacid_core::measured::VRLA_CAPACITY_AH;
use pbacid_core::pinn::{gap::*, rest::*, search::*, train::*};
use std::time::Instant;

/// 乱数の種を変えて学習する回数。ネットは始めの重みで結果が少し変わるため。
const SEEDS: u64 = 6;

fn main() {
    let begin = Instant::now();
    let table = Table::solve(SETTLED);
    let solve_time = begin.elapsed();
    // 時間は、ほかに何も動いていないときに1回だけ測る
    let begin = Instant::now();
    let first = taught(1);
    let teach_time = begin.elapsed();

    let (one, two) = (cycles(1), cycles(2));
    // 1Aあたり1Ahの偏りが、電圧に直すと何Vか（約0.07V）
    let volt = mean_volt(&two);
    let shortage = |d: f64| { let t = &table; move |time: f64| Clock::new(d).pulse(|s| t.at(s), ON_S, time) };

    let target = Recovery::from_measured(&two, FROM_S);
    let begin = Instant::now();
    learn_d(&first, &target);
    let learn_time = begin.elapsed();
    // 残りの種は、芯の数だけ同時に学習する
    let pinns: Vec<Pinn> = std::iter::once(first).chain(at_once(2..=SEEDS, taught)).collect();

    println!("1. 答えの分かっている計算データ（休止の始めから。答えの何倍になったか）");
    println!("   正解の D     雑音    普通の合わせ方   PINN（種{SEEDS}つの最小〜最大）");
    let times = Recovery::from_measured(&two, 0.0);
    for d in [1e-10, 3e-10, 1e-9, literature_d(4.0)] {
        for (name, noise) in [("なし  ", 0.0), ("0.5mV ", 0.0005 / volt)] {
            let made: Vec<Recovery> = (0..SEEDS).map(|seed| Recovery::made_up(&times, shortage(d), noise, seed)).collect();
            let plain: Vec<f64> = made.iter().map(|m| best_d(&table, m) / d).collect();
            let learned = at_once(pinns.iter().zip(&made), |(pinn, m)| learn_d(pinn, m) / d);
            println!("   {d:.1e}    {name}  {}      {}", span(&plain), span(&learned));
        }
    }

    println!("\n2. 実測（電池2の休止、5分後から2時間後）");
    let begin = Instant::now();
    let d = best_d(&table, &target);
    let search_time = begin.elapsed();
    let learned = at_once(&pinns, |p| learn_d(p, &target));
    println!("   普通の合わせ方 {d:.2e} m²/s");
    println!("   PINN          {} m²/s", learned.iter().map(|d| format!("{d:.2e}")).collect::<Vec<_>>().join("  "));
    println!("   文献の値      {:.1e}〜{:.1e} m²/s（濃さによる）", literature_d(0.0), literature_d(5.6));

    println!("\n3. 確かめ（mV）               休止で当てた D   文献の D（4mol/L）   実測");
    let paper = literature_d(4.0);
    for (name, cycles) in [("電池2（合わせた）", &two), ("電池1（使っていない）", &one)] {
        let rest = |d: f64| rest_gap_v(cycles, shortage(d), FROM_S) * 1e3;
        println!("   {name} 休止のずれ     {:>5.1}            {:>5.1}", rest(d), rest(paper));
        let (a, measured) = discharge_drop_v(cycles, shortage(d));
        let (b, _) = discharge_drop_v(cycles, shortage(paper));
        println!("   {name} 放電中の下がり {:>5.1}            {:>5.1}             {:.1}", a * 1e3, b * 1e3, measured * 1e3);
    }

    println!("\n4. 切り替えてから、落ち着くまでの残り（mV、電池2）。拡散なら2つは同じになる");
    println!("   秒後      流し始め   止めたあと");
    for (t, starting, stopping) in mirror(&two) {
        println!("   {t:>5.0}     {:>5.0}      {:>5.0}", starting * 1e3, stopping * 1e3);
    }
    let acid = |d: f64| volt * (shortage(d)(ON_S + 10.0) - shortage(d)(ON_S + target.end_s)) * 1e3;
    println!("   10秒後から2時間後までに戻る電圧のうち、硫酸の分は、文献の D なら {:.1}mV", acid(paper));

    println!("\n5. かかった時間（この計算機で1回）");
    println!("   普通の合わせ方  マスで解く {solve_time:.1?} ＋ 探す {search_time:.1?}");
    println!("   PINN           式を覚える {teach_time:.1?} ＋ 実測を見せる {learn_time:.1?}");

    println!("\n6. 比重を直接測るなら（計算）。20分流して止め、10分後のセパレーターの真ん中のずれ");
    // 比重と残量の関係は、休止後の電圧から逆算した見かけの値
    let per_ah = (1.340 - 1.046) / VRLA_CAPACITY_AH;
    for current_a in [0.85, 5.0, 17.0] {
        let test = GravityTest { current_a, on_s: 1200.0, noise: 0.001 };
        let left = |d: f64| gravity_left(&table, d, &test, per_ah, 600.0);
        let mut found: Vec<f64> = (0..200).map(|s| d_from_gravity(&table, paper, &test, per_ah, s)).collect();
        found.sort_by(f64::total_cmp);
        println!(
            "   {current_a:>4}A  休止で当てた D {:.4}  文献の D {:.4}  文献の D を当て直すと {:.2}〜{:.2}倍（3回に2回）",
            left(d), left(paper), found[33], found[166],
        );
    }
}

/// 1つずつ別のスレッドで計算し、順番どおりに並べて返す。
fn at_once<T: Send, R: Send>(items: impl IntoIterator<Item = T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let work = &work;
    std::thread::scope(|scope| {
        let running: Vec<_> = items.into_iter().map(|x| scope.spawn(move || work(x))).collect();
        running.into_iter().map(|r| r.join().expect("計算が途中で止まった")).collect()
    })
}

/// いちばん小さい値と大きい値。
fn span(values: &[f64]) -> String {
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(0.0, f64::max);
    format!("{low:.3}〜{high:.3}")
}
