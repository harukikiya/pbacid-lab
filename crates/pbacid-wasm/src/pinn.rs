//! PINN（`pbacid_core::pinn`）の学習を、ブラウザから1歩ずつ進める窓口。
//!
//! 配列の渡し方と、番地がいつまで有効かは、`lib.rs` の先頭と同じ。ここの数は全部 `f64`。
//!
//! 使う順番:
//!
//! 1. [`pinn_new`] — 乱数の種を選んで、まっさらなネットを作る
//! 2. [`pinn_step`]`(false)` を200回 — 式だけを覚える。[`pinn_profile`] で正解と並べて見る
//! 3. [`pinn_target`] — 見せるデータを選ぶ（正解の分かっている計算データか、正解のない実測）
//! 4. [`pinn_step`]`(true)` を30回 — `D` が動く。[`pinn_recovery`] で、見せたデータと並べて見る
//!
//! 正解は [`pinn_profile`] の中だけに出てくる。[`pinn_step`] には渡していない。

use pbacid_core::pinn::gap::{self, Clock, Table};
use pbacid_core::pinn::rest::{cycles, mean_volt, Recovery, FROM_S, ON_S};
use pbacid_core::pinn::train::Pinn;
use std::cell::RefCell;

/// 極板の間の図で、1つの層をいくつに分けるか。3つの層の境目にも必ず点を置く。境目では線が
/// 急に折れ曲がるので、点がないと、正解の図そのものが丸くなってしまう。
const PER_LAYER: usize = 14;
/// 極板の間の図を、分と mAh で描くときの拡散係数 (m²/s)。文献の値のまん中あたり。
const PROFILE_D: f64 = 2.8e-9;

/// 学習中のPINNと、答え合わせに使うもの。
struct Lesson {
    pinn: Pinn,
    /// 式だけを覚えたところの控え。見せるデータを替えるたびに、ここへ戻る。
    taught: Pinn,
    /// マスで解いた正解。計算データの電圧も、これから作る。
    table: Table,
    /// 実測と同じ時刻の並び。計算データを作るのに使う。
    times: Recovery,
    measured: Recovery,
    /// いま見せているデータ。
    target: Recovery,
    /// 1Aあたり1Ahの偏りが、電圧に直すと何Vか。
    volt: f64,
    /// 結果の置き場。
    out: Vec<f64>,
}

thread_local!(static LESSON: RefCell<Option<Lesson>> = const { RefCell::new(None) });

fn with_lesson<T>(f: impl FnOnce(&mut Lesson) -> T) -> T {
    LESSON.with_borrow_mut(|l| f(l.as_mut().expect("先に pinn_new を呼ぶ")))
}

/// まっさらなネットを作る。見せるデータは、始めは実測。
#[no_mangle]
pub extern "C" fn pinn_new(seed: u32) {
    let battery = cycles(2);
    let measured = Recovery::from_measured(&battery, FROM_S);
    let pinn = Pinn::new(seed.into(), 1e-9);
    LESSON.set(Some(Lesson {
        taught: pinn.clone(),
        pinn,
        table: Table::solve(gap::SETTLED),
        times: Recovery::from_measured(&battery, 0.0),
        target: measured.clone(),
        measured,
        volt: mean_volt(&battery),
        out: Vec::new(),
    }));
}

/// 見せるデータを選び、式だけを覚えたところへ戻る。`D` の見当も1e-9に戻る。
///
/// 前のデータに合わせて動いた重みが残らないので、どの順に試しても同じ答えになる。
///
/// `truth` が0なら実測。0より大きければ、それを正解の `D` (m²/s) として作った計算データ。
/// PINNが受け取るのは電圧の点だけで、`truth` そのものは渡らない。
#[no_mangle]
pub extern "C" fn pinn_target(truth: f64) {
    with_lesson(|l| {
        l.target = if truth > 0.0 {
            let shortage = |t: f64| Clock::new(truth).pulse(|s| l.table.at(s), ON_S, t);
            Recovery::made_up(&l.times, shortage, 0.0, 1)
        } else {
            l.measured.clone()
        };
        l.pinn = l.taught.clone();
        l.pinn.guess(1e-9);
    });
}

/// 1歩学習する。`with_data` が偽なら、式だけを覚える。
///
/// 返すのは4つの数の番地: いまの `D` (m²/s) と、動く前の、式・合計・見せたデータのずれ。
#[no_mangle]
pub extern "C" fn pinn_step(with_data: bool) -> *const f64 {
    with_lesson(|l| {
        let gap = l.pinn.step(with_data.then_some(&l.target));
        if !with_data { l.taught = l.pinn.clone(); }
        l.out = vec![l.pinn.d(), gap.equation, gap.balance, gap.data];
        l.out.as_ptr()
    })
}

/// 見せたデータの、点の数。
#[no_mangle]
pub extern "C" fn pinn_points() -> usize { with_lesson(|l| l.target.points.len()) }

/// 電圧の戻りの図。1点につき3つ: 止めてからの分、見せたデータ (mV)、PINNの答え (mV)。
/// どちらも、2時間後を0とした残り。
#[no_mangle]
pub extern "C" fn pinn_recovery() -> *const f64 {
    with_lesson(|l| {
        let clock = Clock::new(l.pinn.d());
        let shortage = |t: f64| clock.pulse(|s| l.pinn.plate(s), ON_S, ON_S + t);
        let end = shortage(l.target.end_s);
        let mv = l.volt * 1e3;
        l.out = l.target.points.iter()
            .flat_map(|&(t, y)| [t / 60.0, y * mv, (shortage(t) - end) * mv])
            .collect();
        l.out.as_ptr()
    })
}

/// 1Aを流し始めて `minutes` 分後の、極板の間の図。横に43か所（3つの層を14ずつに分けた端）。
///
/// 1か所につき3つ: 負極の真ん中からの距離 (mm)、正解、PINNの答え。答えはどちらも、硫酸が
/// 平均より何mAh分多いか。分とmAhに直すのに、[`PROFILE_D`] を使う。
#[no_mangle]
pub extern "C" fn pinn_profile(minutes: f64) -> *const f64 {
    with_lesson(|l| {
        let clock = Clock::new(PROFILE_D).per_s;
        let s = clock * 60.0 * minutes;
        // G は「余計に減った量」なので、「多い」にするには符号を逆にする。3600κで割るとAh
        let mah = -1000.0 / (3600.0 * clock);
        let correct = Table::solve(s);
        let [a, b] = gap::borders();
        let edges = [0.0, a, b, 1.0];
        l.out.clear();
        for i in 0..=3 * PER_LAYER {
            let layer = (i / PER_LAYER).min(2);
            let part = (i - layer * PER_LAYER) as f64 / PER_LAYER as f64;
            let z = edges[layer] + (edges[layer + 1] - edges[layer]) * part;
            l.out.extend([
                gap::millimeters(z),
                correct.last_at(z) * mah,
                l.pinn.shape(z, s)[0] * mah,
            ]);
        }
        l.out.as_ptr()
    })
}
