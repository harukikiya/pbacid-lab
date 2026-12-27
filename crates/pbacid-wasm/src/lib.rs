//! `pbacid-core` をブラウザから呼ぶ窓口。計算はここには書かない。
//!
//! WebAssembly（WASM）は、ブラウザの中で動く小さな機械語。Rustをこの形にすると、
//! 参照実装をJavaScriptに書き写さなくても、そのままブラウザで動かせる。
//!
//! ## 配列の渡し方
//!
//! WebAssemblyの関数が受け渡しできるのは数だけなので、配列は「メモリの何番地に
//! あるか」を返し、TypeScript側（`app/src/core.ts`）がその番地を読む。
//! 道具（wasm-bindgen）を使わず手で書いているのは、この仕組みが見えるようにするため。
//!
//! ```text
//!   Rust                              WASMのメモリ            TypeScript
//!   Vec<f32> の先頭の番地を返す  →  [ …… | 0.2 | 0.2 | …… ]  →  new Float32Array(メモリ, 番地, 個数)
//! ```
//!
//! WASMのメモリは1本の長いバイト列で、JavaScriptからも読み書きできる。
//! 写しを作らずに読めるので速いが、Cでポインターを返すのと同じ注意が要る。
//!
//! - 番地は次に同じ種類の関数を呼ぶまで有効。TypeScript側は読んだらすぐ使う。
//! - 何個ぶん読めるかは番地だけでは分からない。個数は両側の約束で決める。
//! - 何が並んでいるかも分からない。構造体は `repr(C)` で並びを固定してある。
//!
//! ## 状態の持ち方
//!
//! 呼び出しのあいだ電解液や地図を覚えておくため、このファイルに1つずつしまってある。
//! 2つ持ちたいときは、TypeScript側でWASMごと2つ作る（メモリが別々になる）。

use pbacid_core::fleet::{self, Climate, Common, Habit, Map};
use pbacid_core::volume::{self, Rates, Shape, Volume};
use std::cell::RefCell;

/// 大群の地図と、いまの使い方から決まる値。
struct Fleet {
    map: Map,
    habit: Habit,
    common: Common,
    climates: Vec<Climate>,
    // 下の2つは結果の置き場。関数の中だけの変数にすると、番地を返したとたんに
    // 中身が片づけられてしまうので、ここに残しておく
    days: Vec<u32>,
    history: Vec<f32>,
}

// 書きかえられるグローバル変数は、Rustではそのままでは作れない（同時に触る危険があるため）。
// thread_local! と RefCell は「1つのスレッドだけが使い、借りているあいだは重ねて触れない」
// ことを実行時に確かめる入れ物。このWASMは1スレッドなので、これで足りる。
// Option なのは、*_new が呼ばれるまで中身がないため
thread_local! {
    static VOLUME: RefCell<Option<Volume>> = const { RefCell::new(None) };
    static RATES: RefCell<Option<Rates>> = const { RefCell::new(None) };
    static FLEET: RefCell<Option<Fleet>> = const { RefCell::new(None) };
}

/// しまってある電解液を取り出して `f` に貸す。
fn with_volume<T>(f: impl FnOnce(&mut Volume) -> T) -> T {
    VOLUME.with_borrow_mut(|v| f(v.as_mut().expect("先に volume_new を呼ぶ")))
}

/// しまってある大群を取り出して `f` に貸す。
fn with_fleet<T>(f: impl FnOnce(&mut Fleet) -> T) -> T {
    FLEET.with_borrow_mut(|v| f(v.as_mut().expect("先に fleet_new を呼ぶ")))
}

// ここから下が、ブラウザから見える関数。
//
//   #[no_mangle]  関数の名前を変えずに残す（ふつうはRustが重ならない名前に変える）
//   extern "C"    引数と戻り値の渡し方を、Cと同じ決まった形にする
//
// JavaScriptのふつうの数は64ビットの小数だけ。呼ぶときに、引数の型（f32、u32、bool など）へ
// ブラウザが直してくれる。usize はWASMでは32ビット。

// ===== 立体の電解液（volume.rs） =====

/// 均一な電解液を作り直す。前の電解液は片づける。
#[no_mangle]
pub extern "C" fn volume_new(nx: usize, ny: usize, nz: usize, soc: f64, lug_bias: f32) {
    VOLUME.set(Some(Volume::new(Shape { nx, ny, nz }, soc, lug_bias)));
}

/// 1刻みの係数5つ（`Rates` の並び順）の番地。
///
/// `Rates` は全部 `f32` なので、構造体の先頭の番地を「f32が5つ並んだ配列」の番地として返す。
#[no_mangle]
pub extern "C" fn volume_rates(mixing: bool) -> *const f32 {
    let rates = with_volume(|v| Rates::new(v.shape, mixing));
    RATES.with_borrow_mut(|r| r.insert(rates) as *const Rates as *const f32)
}

/// `count` 刻み進める。1刻みごとに呼ばせないのは、窓口を行き来する手間を減らすため。
#[no_mangle]
pub extern "C" fn volume_step(supply: f32, mixing: bool, count: u32) {
    with_volume(|v| {
        let rates = Rates::new(v.shape, mixing);
        for _ in 0..count { v.step(supply, &rates); }
    });
}

/// 耳のそばに電流が偏る強さを変える。
#[no_mangle]
pub extern "C" fn volume_lug(lug_bias: f32) { with_volume(|v| v.set_lug_bias(lug_bias)); }

/// 極板の丸い範囲の働きを変える。`alive` が偽なら働かない所にする。
#[no_mangle]
pub extern "C" fn volume_paint(side: usize, y: f32, z: f32, radius: f32, alive: bool) {
    with_volume(|v| v.paint(side, y, z, radius, if alive { 1.0 } else { volume::DEAD }));
}

/// 各マスの「比重 − 1」の番地。
#[no_mangle]
pub extern "C" fn volume_acid() -> *const f32 { with_volume(|v| v.acid.as_ptr()) }

/// 極板の番地。1か所につき `reach` と `alive` の2つずつ。
/// 個数は 2枚 × ny × nz か所 × 2つ。
#[no_mangle]
pub extern "C" fn volume_plate() -> *const f32 { with_volume(|v| v.plate.as_ptr().cast()) }

/// 残量が変わるとき、極板1枚が出し入れする硫酸の量。
#[no_mangle]
pub extern "C" fn volume_supply(soc_change: f64) -> f64 {
    with_volume(|v| volume::plate_supply(v.shape, soc_change))
}

/// `dt_s` 秒後の残量。
#[no_mangle]
pub extern "C" fn next_soc(soc: f64, current_a: f64, dt_s: f64) -> f64 {
    volume::next_soc(soc, current_a, dt_s)
}

/// 残量から「比重 − 1」の平均を求める。
#[no_mangle]
pub extern "C" fn mean_acid(soc: f64) -> f64 { volume::mean_acid(soc) }

/// 「比重 − 1」の平均から残量を求める。
#[no_mangle]
pub extern "C" fn soc_of(mean: f64) -> f64 { volume::soc_of(mean) }

// ===== 電池の大群（fleet.rs） =====

/// 地図の範囲を決める。気温は℃、残量は0〜1。使い方は仮の値なので、
/// 続けて [`fleet_habit`] を呼んで決める。
#[no_mangle]
pub extern "C" fn fleet_new(size: usize, cold_c: f64, hot_c: f64, low_soc: f64, high_soc: f64) {
    let map = Map { size, temperature_c: (cold_c, hot_c), soc: (low_soc, high_soc) };
    let habit = Habit { dark_a: 0.03, crank_a: 150.0, drive_min: 0.0, days_per_week: 0 };
    let common = Common::new(&habit);
    FLEET.set(Some(Fleet { map, habit, common, climates: vec![], days: vec![], history: vec![] }));
}

/// 使い方を変える。指数関数の要る係数を、ここで全部の気温について求めておく。
#[no_mangle]
pub extern "C" fn fleet_habit(dark_a: f64, crank_a: f64, drive_min: f64, days_per_week: u32) {
    with_fleet(|f| {
        f.habit = Habit { dark_a, crank_a, drive_min, days_per_week };
        f.common = Common::new(&f.habit);
        f.climates = (0..f.map.size)
            .map(|x| Climate::new(&f.habit, f.map.temperature_at(x)))
            .collect();
    });
}

/// 全部で共通の値7つ（`Common` の並び順）の番地。
#[no_mangle]
pub extern "C" fn fleet_common() -> *const f32 {
    with_fleet(|f| (&raw const f.common).cast())
}

/// 気温ごとの値の番地。1列につき5つずつ（`Climate` の並び順）。
#[no_mangle]
pub extern "C" fn fleet_climates() -> *const f32 { with_fleet(|f| f.climates.as_ptr().cast()) }

/// 全部の電池を計算し、「何日目に始動できなくなるか」の番地を返す。
#[no_mangle]
pub extern "C" fn fleet_run() -> *const u32 {
    with_fleet(|f| {
        f.days = f.map.run(&f.habit);
        f.days.as_ptr()
    })
}

/// 1台だけ計算する。地図をさわったときや、等高線の数字の置き場所を探すときに使う。
#[no_mangle]
pub extern "C" fn fleet_one(x: usize, y: usize) -> u32 {
    with_fleet(|f| fleet::first_fail_day(&f.common, &f.climates[x], f.map.soc_at(y) as f32))
}

/// 1台の `days` 日ぶんの経過の番地。1日につき、朝の残量と始動の電圧の2つずつ。
#[no_mangle]
pub extern "C" fn fleet_history(x: usize, y: usize, days: u32) -> *const f32 {
    with_fleet(|f| {
        let (c, w) = (&f.common, &f.climates[x]);
        let mut soc = f.map.soc_at(y) as f32;
        f.history.clear(); // 中身だけ捨てて、確保したメモリは使い回す
        for day in 0..days {
            f.history.extend([soc, fleet::crank_v(c, w, soc)]);
            soc = fleet::next_morning(c, w, soc, day);
        }
        f.history.as_ptr()
    })
}
