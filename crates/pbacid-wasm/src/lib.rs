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
//!  Rust
//!    Vec<f32> の先頭の番地を返す
//!  WASMのメモリ（1本のバイト列）
//!    [ … | 0.2 | 0.2 | 0.2 | … ]
//!  TypeScript
//!    new Float32Array(メモリ, 番地, 個数)
//! ```
//!
//! WASMのメモリは、JavaScriptからも読み書きできる。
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

use pbacid_core::estimate::{self, usage::{Diary, Usage}, Case, Field, Racer, Rules, Tuning, METHODS, RANGES};
use pbacid_core::fleet::winters::{self, Life, Week};
use pbacid_core::fleet::{self, Climate, Common, Habit, Map};
use pbacid_core::volume::{self, Rates, Shape, Volume};
use std::cell::RefCell;

mod pinn;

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

/// 何年目の冬かの地図と、いまの暮らし方から決まる値。
struct Winters {
    map: winters::Map,
    life: Life,
    common: Common,
    /// 場所と週の表。`週 × 横のマス数 + 横の番号` の順。
    weeks: Vec<Week>,
    // ここから下は結果の置き場
    days: Vec<u32>,
    history: Vec<[f32; 2]>,
}

impl Winters {
    /// 地図の1マスの電池を計算する。週の初めごとに `each_week` を呼ぶ。
    fn one(&self, x: usize, y: usize, each_week: impl FnMut(winters::Plate, &Week)) -> u32 {
        // 表は週ごとに横1列ずつ並んでいるので、同じ場所の値は「横のマス数」おきにある
        let year: Vec<_> = self.weeks.iter().skip(x).step_by(self.map.size).copied().collect();
        let c = Common { drive_h: self.map.drive_h_at(y), ..self.common };
        winters::first_fail_day(&c, &year, each_week)
    }
}

/// 残量の推定くらべ。条件と、計算の途中の状態。
struct Race {
    diary: Diary,
    rules: Rules,
    /// 地図の軸に選ばなかったずれ。
    base: Case,
    /// 横軸と縦軸の、ずれの番号。
    axes: (usize, usize),
    size: usize,
    field: Field,
    /// CPUで計算するときの、1台ずつの途中の状態。
    racers: Vec<Racer>,
    // ここから下は結果の置き場
    worst: Vec<[f32; METHODS]>,
    trace: Vec<[f32; METHODS + 2]>,
    one_worst: Vec<[f32; METHODS]>,
}

// 書きかえられるグローバル変数は、Rustではそのままでは作れない（同時に触る危険があるため）。
// thread_local! と RefCell は「1つのスレッドだけが使い、借りているあいだは重ねて触れない」
// ことを実行時に確かめる入れ物。このWASMは1スレッドなので、これで足りる。
// Option なのは、*_new が呼ばれるまで中身がないため
thread_local! {
    static VOLUME: RefCell<Option<Volume>> = const { RefCell::new(None) };
    static RATES: RefCell<Option<Rates>> = const { RefCell::new(None) };
    static FLEET: RefCell<Option<Fleet>> = const { RefCell::new(None) };
    static WINTERS: RefCell<Option<Winters>> = const { RefCell::new(None) };
    static RACE: RefCell<Option<Race>> = const { RefCell::new(None) };
}

/// しまってある電解液を取り出して `f` に貸す。
fn with_volume<T>(f: impl FnOnce(&mut Volume) -> T) -> T {
    VOLUME.with_borrow_mut(|v| f(v.as_mut().expect("先に volume_new を呼ぶ")))
}

/// しまってある大群を取り出して `f` に貸す。
fn with_fleet<T>(f: impl FnOnce(&mut Fleet) -> T) -> T {
    FLEET.with_borrow_mut(|v| f(v.as_mut().expect("先に fleet_new を呼ぶ")))
}

/// しまってある「何年目の冬か」の地図を取り出して `f` に貸す。
fn with_winters<T>(f: impl FnOnce(&mut Winters) -> T) -> T {
    WINTERS.with_borrow_mut(|v| f(v.as_mut().expect("先に winters_new を呼ぶ")))
}

/// しまってある推定くらべを取り出して `f` に貸す。
fn with_race<T>(f: impl FnOnce(&mut Race) -> T) -> T {
    RACE.with_borrow_mut(|v| f(v.as_mut().expect("先に race_new を呼ぶ")))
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

/// 全部で共通の値6つ（`Common` の並び順）の番地。
#[no_mangle]
pub extern "C" fn fleet_common() -> *const f32 {
    with_fleet(|f| (&raw const f.common).cast())
}

/// 気温ごとの値の番地。1列につき6つずつ（`Climate` の並び順）。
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

// ===== 何年目の冬か（fleet/winters.rs） =====

/// 地図の範囲を決める。縦の軸は片道の走行 (分)。続けて [`winters_life`] を呼ぶ。
#[no_mangle]
pub extern "C" fn winters_new(size: usize, low_min: f64, high_min: f64) {
    let map = winters::Map { size, drive_min: (low_min, high_min) };
    let habit = Habit { dark_a: 0.03, crank_a: 150.0, drive_min: 0.0, days_per_week: 5 };
    let life = Life { habit, snap_c: 0.0, harden_days: winters::HARDEN_DAYS };
    let common = Common::new(&habit);
    WINTERS.set(Some(Winters { map, life, common, weeks: vec![], days: vec![], history: vec![] }));
}

/// 暮らし方を決め、場所と週の表を計算し直す。
#[no_mangle]
pub extern "C" fn winters_life(
    dark_a: f64, crank_a: f64, days_per_week: u32, snap_c: f64, harden_days: f64,
) {
    with_winters(|w| {
        let habit = Habit { dark_a, crank_a, drive_min: 0.0, days_per_week };
        w.life = Life { habit, snap_c, harden_days };
        w.common = Common::new(&habit);
        w.weeks = w.map.weeks(&w.life);
    });
}

/// すべての電池で共通の値6つ（`Common` の並び順）の番地。
#[no_mangle]
pub extern "C" fn winters_common() -> *const f32 {
    with_winters(|w| (&raw const w.common).cast())
}

/// 場所と週の表の番地。1つにつき小数8つ（`Week` の並び順）で、52週 × 横のマス数だけ並ぶ。
#[no_mangle]
pub extern "C" fn winters_weeks() -> *const f32 { with_winters(|w| w.weeks.as_ptr().cast()) }

/// 全部の電池を計算し、「何日目に始動できなくなるか」の番地を返す。
#[no_mangle]
pub extern "C" fn winters_run() -> *const u32 {
    with_winters(|w| {
        w.days = w.map.run(&w.life);
        w.days.as_ptr()
    })
}

/// 1台だけ計算し、始動できなくなる日を返す。
#[no_mangle]
pub extern "C" fn winters_one(x: usize, y: usize) -> u32 { with_winters(|w| w.one(x, y, |_, _| {})) }

/// 1台の経過の番地。週の初めごとに「合否の目安までの余裕 (V)」と「使える容量（新品を1）」の2つ。
///
/// 始動できなくなった週で終わる。何週あるかは [`winters_one`] の日数から分かる
/// （日数 ÷ 7 を切り捨てて1を足す。10年もてば520）。
#[no_mangle]
pub extern "C" fn winters_history(x: usize, y: usize) -> *const f32 {
    with_winters(|w| {
        let mut history = Vec::new();
        w.one(x, y, |p, week| {
            let margin = fleet::crank_v(&w.common, &week.air, p.charged) - week.air.pass_v;
            history.push([margin, 1.0 - p.hard]);
        });
        w.history = history;
        w.history.as_ptr().cast()
    })
}

// ===== 残量の推定くらべ（estimate/） =====
//
// 順番: race_new → race_usage、race_axes、race_base、race_tune で条件を決める →
// GPUなら race_moments などの番地から係数を読んで送る。CPUなら race_start と race_day で計算する。

/// 作り直す。使い方は通勤、ずれはふつうの大きさ、調整は選んだ値から始める。
#[no_mangle]
pub extern "C" fn race_new() {
    let (base, axes, size) = (Case::usual(), (0, 1), 2);
    RACE.set(Some(Race {
        diary: Usage::Commute.diary(),
        rules: Rules::new(Tuning::chosen()),
        base,
        axes,
        size,
        field: Field::new(size, axes.0, axes.1, base),
        racers: vec![],
        worst: vec![],
        trace: vec![],
        one_worst: vec![],
    }));
}

/// 車の使い方を選ぶ。`usage` は `Usage::ALL` の番号。
#[no_mangle]
pub extern "C" fn race_usage(usage: usize) { with_race(|r| r.diary = Usage::ALL[usage].diary()); }

/// 地図の一辺の台数と、横軸、縦軸のずれの番号を決める。
#[no_mangle]
pub extern "C" fn race_axes(size: usize, x_axis: usize, y_axis: usize) {
    with_race(|r| {
        (r.size, r.axes) = (size, (x_axis, y_axis));
        r.field = Field::new(size, x_axis, y_axis, r.base);
    });
}

/// 軸に選ばなかったずれの大きさを1つ変える。
#[no_mangle]
pub extern "C" fn race_base(index: usize, value: f32) {
    with_race(|r| {
        let mut all = r.base.to_array();
        all[index] = value;
        r.base = Case::from_array(all);
        r.field = Field::new(r.size, r.axes.0, r.axes.1, r.base);
    });
}

/// 推定器の調整のうち、画面で変えられる4つ。ほかは選んだ値のまま。
#[no_mangle]
pub extern "C" fn race_tune(rest_span_s: f32, observer_p: f32, observer_i: f32, kalman_slow_v: f32) {
    let tuning = Tuning { rest_span_s, observer_p, observer_i, kalman_slow_v, ..Tuning::chosen() };
    with_race(|r| r.rules = Rules::new(tuning));
}

/// 7つのずれの範囲の番地。1つにつき、下端、上端、ふつうの大きさの3つ。
#[no_mangle]
pub extern "C" fn race_ranges() -> *const f32 {
    static KEPT: [estimate::Range; 7] = RANGES; // 番地を返すので、消えない所に置く
    KEPT.as_ptr().cast()
}

/// 全部で共通の決まり（`Rules`）の番地。小数が31個。
#[no_mangle]
pub extern "C" fn race_rules() -> *const f32 { with_race(|r| (&raw const r.rules).cast()) }

/// 地図のずれの決めかた（`Field`）の番地。小数が21個。
#[no_mangle]
pub extern "C" fn race_field() -> *const f32 { with_race(|r| (&raw const r.field).cast()) }

/// 刻みの列の番地。1刻みにつき9つ（`Moment` の並び順）。
#[no_mangle]
pub extern "C" fn race_moments() -> *const f32 { with_race(|r| r.diary.moments.as_ptr().cast()) }

/// 各日の最初の刻みの番号の番地。日数より1つ多く、最後は刻みの総数。
#[no_mangle]
pub extern "C" fn race_days() -> *const u32 { with_race(|r| r.diary.days.as_ptr()) }

/// CPUで計算する準備。全部の電池を出発点に戻す。
#[no_mangle]
pub extern "C" fn race_start() {
    with_race(|r| {
        let (field, size, rules) = (&r.field, r.size, &r.rules);
        r.racers = (0..size * size)
            .map(|i| Racer::new(rules, &field.case_at(i % size, i / size)))
            .collect();
    });
}

/// CPUで全部の電池を1日ぶん進める。`day` は0から順に呼ぶ。
/// 返すのは、1台につき4つ（推定ごとの、その日いちばんの外れ）の番地。
#[no_mangle]
pub extern "C" fn race_day(day: usize) -> *const f32 {
    with_race(|r| {
        let moments = &r.diary.moments[r.diary.days[day] as usize..r.diary.days[day + 1] as usize];
        let (field, size, rules) = (&r.field, r.size, &r.rules);
        r.worst = r.racers.iter_mut().enumerate()
            .map(|(i, racer)| racer.day(rules, &field.case_at(i % size, i / size), moments))
            .collect();
        r.worst.as_ptr().cast()
    })
}

/// 1台だけ、2週間の経過を計算する。`every_s` 秒おきに記録し、記録の数を返す。
/// 中身は [`race_trace`] と [`race_one_worst`] で読む。
#[no_mangle]
pub extern "C" fn race_one(x: usize, y: usize, every_s: f64) -> usize {
    with_race(|r| {
        let case = r.field.case_at(x, y);
        let mut racer = Racer::new(&r.rules, &case);
        r.one_worst = r.diary.days.windows(2)
            .map(|w| racer.day(&r.rules, &case, &r.diary.moments[w[0] as usize..w[1] as usize]))
            .collect();
        // もう一度、最初から。こんどは途中の値を書きとめる
        let mut racer = Racer::new(&r.rules, &case);
        r.trace.clear();
        let (mut now_s, mut next_s) = (0.0, 0.0);
        for m in &r.diary.moments {
            racer = racer.step(&r.rules, &case, m);
            now_s += m.dt_s as f64;
            if now_s < next_s { continue; }
            next_s = now_s + every_s;
            let [a, b, c, d] = racer.guesses();
            r.trace.push([(now_s / 86_400.0) as f32, racer.truth.soc, a, b, c, d]);
        }
        r.trace.len()
    })
}

/// [`race_one`] の記録の番地。1つにつき、日、ほんとうの残量、4つの推定の、6つずつ。
#[no_mangle]
pub extern "C" fn race_trace() -> *const f32 { with_race(|r| r.trace.as_ptr().cast()) }

/// [`race_one`] の、日ごとのいちばんの外れの番地。1日につき、推定ごとの4つずつ。
#[no_mangle]
pub extern "C" fn race_one_worst() -> *const f32 { with_race(|r| r.one_worst.as_ptr().cast()) }
