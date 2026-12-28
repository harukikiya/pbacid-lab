//! PINN（`pbacid_core::pinn`）の学習を、ブラウザから1歩ずつ進める窓口。
//!
//! 配列の渡し方と、番地がいつまで有効かは、`lib.rs` の先頭と同じ。ここの数は全部 `f64`。
//!
//! 使う順番:
//!
//! 1. [`pinn_new`]: 乱数の種を選んで、まっさらなネットを作る
//! 2. [`pinn_step`]`(false)` を200回: 式だけを覚える
//! 3. [`pinn_target`]: 当てる相手を選ぶ（実測か、答えの分かっている計算データ）
//! 4. [`pinn_step`]`(true)` を30回: `D` が動く

use pbacid_core::pinn::gap::{self, Clock, Table};
use pbacid_core::pinn::rest::{cycles, mean_volt, Recovery, FROM_S, ON_S};
use pbacid_core::pinn::search::best_d;
use pbacid_core::pinn::train::Pinn;
use std::cell::RefCell;

/// 図にする時計。流し始めてすぐ、途中、ほぼ落ち着いた後。
const CLOCKS: [f64; 3] = [0.01, 0.05, 0.5];
/// 極板の間の図の、横の点の数。
const PLACES: usize = 41;

/// 学習中のPINNと、比べる相手。
struct Lesson {
    pinn: Pinn,
    /// マスで解いた答え。
    table: Table,
    /// [`CLOCKS`] ごとの、マスで解いた `(z, G)`。
    solved: [Vec<(f64, f64)>; 3],
    /// 実測と同じ時刻の並び。計算データを作るのに使う。
    times: Recovery,
    measured: Recovery,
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

/// まっさらなネットを作る。相手は、始めは実測。
#[no_mangle]
pub extern "C" fn pinn_new(seed: u32) {
    let battery = cycles(2);
    let measured = Recovery::from_measured(&battery, FROM_S);
    LESSON.set(Some(Lesson {
        pinn: Pinn::new(seed.into(), 1e-9),
        table: Table::solve(gap::SETTLED),
        solved: CLOCKS.map(|s| Table::solve(s).last),
        times: Recovery::from_measured(&battery, 0.0),
        target: measured.clone(),
        measured,
        volt: mean_volt(&battery),
        out: Vec::new(),
    }));
}

/// 当てる相手を選び、`D` の見当を1e-9に戻す。ネットが覚えた式は残る。
///
/// `truth` が0なら実測。0より大きければ、それを正解の `D` (m²/s) とする計算データ。
#[no_mangle]
pub extern "C" fn pinn_target(truth: f64) {
    with_lesson(|l| {
        l.target = if truth > 0.0 {
            let shortage = |t: f64| Clock::new(truth).pulse(|s| l.table.at(s), ON_S, t);
            Recovery::made_up(&l.times, shortage, 0.0, 1)
        } else {
            l.measured.clone()
        };
        l.pinn.guess(1e-9);
    });
}

/// 1歩学習する。`with_data` が偽なら、式だけを覚える。
///
/// 返すのは4つの数の番地: いまの `D` (m²/s) と、動く前の、式・合計・実測のずれ。
#[no_mangle]
pub extern "C" fn pinn_step(with_data: bool) -> *const f64 {
    with_lesson(|l| {
        let gap = l.pinn.step(with_data.then_some(&l.target));
        l.out = vec![l.pinn.d(), gap.equation, gap.balance, gap.data];
        l.out.as_ptr()
    })
}

/// 戻りの図の、点の数。
#[no_mangle]
pub extern "C" fn pinn_points() -> usize { with_lesson(|l| l.target.points.len()) }

/// 戻りの図。1点につき3つ: 止めてからの分、相手の残り (mV)、PINNの残り (mV)。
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

/// 極板の間の図。横に41か所。1か所につき7つ: 負極の真ん中からの距離 (mm)、
/// PINNの `G` が3つ（始め・途中・落ち着いた後）、マスで解いた `G` が3つ。
#[no_mangle]
pub extern "C" fn pinn_profile() -> *const f64 {
    with_lesson(|l| {
        l.out.clear();
        for i in 0..PLACES {
            let z = i as f64 / (PLACES - 1) as f64;
            l.out.push(gap::millimeters(z));
            l.out.extend(CLOCKS.map(|s| l.pinn.shape(z, s)[0]));
            // いちばん近いマスの値
            l.out.extend(l.solved.iter().map(|cells| {
                cells.iter().min_by(|a, b| (a.0 - z).abs().total_cmp(&(b.0 - z).abs())).unwrap().1
            }));
        }
        l.out.as_ptr()
    })
}

/// 普通の合わせ方で `D` を当てる。時間を比べられるように、マスで解く所から毎回やり直す。
#[no_mangle]
pub extern "C" fn plain_d() -> f64 {
    with_lesson(|l| best_d(&Table::solve(gap::SETTLED), &l.target))
}
