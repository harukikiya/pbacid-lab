//! PINNの答えを、正解と並べて表示する。
//!
//! `cargo run --release --example pinn`
//!
//! 1と2には正解がある。3の実測には、拡散係数の正解がない。`--release` をつけると、4つの芯が
//! ある計算機で20秒ほど。つけないと何十倍も遅い。

use pbacid_core::measured::VRLA_CAPACITY_AH;
use pbacid_core::pinn::{gap::*, rest::*, search::*, train::*};

/// 乱数の種を変えて学習する回数。ネットは始めの重みで結果が少し変わるため。
const SEEDS: u64 = 6;

fn main() {
    let table = Table::solve(SETTLED);
    // 種ごとに別のネットを、芯の数だけ同時に学習する。見せるのは式だけ
    let pinns: Vec<Pinn> = at_once(1..=SEEDS, taught);
    let (one, two) = (cycles(1), cycles(2));
    // 1Aあたり1Ahの偏りが、電圧に直すと何Vか（約0.07V）
    let volt = mean_volt(&two);
    let shortage = |d: f64| { let t = &table; move |time: f64| Clock::new(d).pulse(|s| t.at(s), ON_S, time) };
    let paper = literature_d(4.0);

    println!("1. 式だけで、極板の間の濃さを解く");
    println!("   見せたもの: 式だけ。正解: 同じ式をマスに分けて解いた値（PINNには見せていない）");
    println!("   数字は、1Aを流したとき、硫酸が平均より何mAh分多いか");
    let clock = Clock::new(paper).per_s;
    let [a, b] = borders();
    let places = [("負極の真ん中", 0.0), ("負極の端", a), ("間の真ん中", (a + b) / 2.0), ("正極の端", b), ("正極の真ん中", 1.0)];
    for minutes in [1.0, 5.0, 60.0] {
        let s = clock * 60.0 * minutes;
        let (correct, mah) = (Table::solve(s), -1000.0 / (3600.0 * clock));
        println!("   {minutes}分後      正解     PINN（種1）");
        for (name, z) in places {
            println!("     {name}  {:>7.1}  {:>7.1}", correct.last_at(z) * mah, pinns[0].shape(z, s)[0] * mah);
        }
    }

    println!("\n2. 電圧の点から、拡散係数を当てる");
    println!("   見せたもの: 式と、正解の D から作った電圧の点。正解: 作るときに決めた D（見せていない）");
    println!("   正解の D     点の雑音   PINNの答え ÷ 正解（種{SEEDS}つの最小〜最大）   普通の合わせ方 ÷ 正解");
    let times = Recovery::from_measured(&two, 0.0);
    for d in [1e-10, 3e-10, 1e-9, paper] {
        for (name, noise) in [("なし  ", 0.0), ("0.5mV ", 0.0005 / volt)] {
            let made: Vec<Recovery> = (0..SEEDS).map(|seed| Recovery::made_up(&times, shortage(d), noise, seed)).collect();
            let plain: Vec<f64> = made.iter().map(|m| best_d(&table, m) / d).collect();
            let learned = at_once(pinns.iter().zip(&made), |(pinn, m)| learn_d(pinn, m) / d);
            println!("   {d:.1e}    {name}    {}                        {}", span(&learned), span(&plain));
        }
    }

    println!("\n3. 実測の電圧から、拡散係数を当てる（電池2の休止、5分後から2時間後）");
    println!("   見せたもの: 式と、測った電圧の点。正解: ない。この電池の D を直接測った値は見つかっていない");
    let target = Recovery::from_measured(&two, FROM_S);
    let d = best_d(&table, &target);
    let learned = at_once(&pinns, |p| learn_d(p, &target));
    println!("   PINNの答え      {} m²/s", learned.iter().map(|d| format!("{d:.2e}")).collect::<Vec<_>>().join("  "));
    println!("   普通の合わせ方  {d:.2e} m²/s（同じ式を使うので、同じ答えになる。正解の証拠にはならない）");
    println!("   文献の範囲      {:.1e}〜{:.1e} m²/s（自由な液で測った値。濃さによる）", literature_d(0.0), literature_d(5.6));

    println!("\n4. 正解がないので、見せていない測定で確かめる（mV）");
    println!("                                     PINNの答え   文献の D（4mol/L）   測定");
    for (name, cycles) in [("電池2", &two), ("電池1（見せていない）", &one)] {
        let rest = |d: f64| rest_gap_v(cycles, shortage(d), FROM_S) * 1e3;
        println!("   {name} 休止のずれ           {:>5.1}         {:>5.1}", rest(d), rest(paper));
        let (a, measured) = discharge_drop_v(cycles, shortage(d));
        let (b, _) = discharge_drop_v(cycles, shortage(paper));
        println!("   {name} 放電中の下がり幅     {:>5.1}         {:>5.1}              {:.1}", a * 1e3, b * 1e3, measured * 1e3);
    }

    println!("\n5. 式そのものを疑う。切り替えてから、落ち着くまでの残り（mV、電池2の測定）");
    println!("   秒後      流し始め   止めたあと     拡散が原因なら、2つは同じになる");
    for (t, starting, stopping) in mirror(&two) {
        println!("   {t:>5.0}     {:>5.0}      {:>5.0}", starting * 1e3, stopping * 1e3);
    }
    let acid = |d: f64| volt * (shortage(d)(ON_S + 10.0) - shortage(d)(ON_S + target.end_s)) * 1e3;
    println!("   10秒後から2時間後までに戻る電圧のうち、硫酸の分は、文献の D なら {:.1}mV", acid(paper));

    println!("\n6. 正解を手に入れるには: 比重を直接測る（計算）。20分流して止め、10分後の間の真ん中のずれ");
    // 比重と残量の関係は、休止後の電圧から逆算した見かけの値
    let per_ah = (1.340 - 1.046) / VRLA_CAPACITY_AH;
    for current_a in [0.85, 5.0, 17.0] {
        let test = GravityTest { current_a, on_s: 1200.0, noise: 0.001 };
        let left = |d: f64| gravity_left(&table, d, &test, per_ah, 600.0);
        let mut found: Vec<f64> = (0..200).map(|s| d_from_gravity(&table, paper, &test, per_ah, s)).collect();
        found.sort_by(f64::total_cmp);
        println!(
            "   {current_a:>4}A  PINNの答えなら {:.4}  文献の D なら {:.4}  文献の D を当て直すと {:.2}〜{:.2}倍（3回に2回）",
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
