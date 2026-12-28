// Rustの計算（crates/pbacid-core）を呼ぶ窓口。式も係数もここには書かない。
//
// WASMとやり取りできるのは数だけ。配列は「メモリの何番地にあるか」が返ってくるので、
// その番地から必要な個数だけ読む。名前と引数は crates/pbacid-wasm/src/lib.rs と同じ。
//
// ここで返す配列（Float32Array など）は、WASMのメモリをのぞく窓であって、写しではない。
// 次にWASMの関数を呼ぶと中身が変わったり、無効になったりするので、すぐ使うか
// `.slice()` で写しを取る。

// `?inline` を付けると、ファイルの中身を文字列（base64のdata URL）にして埋め込む。
// 別ファイルの読み込みが要らないので、置き場所が変わっても動く
import wasmUrl from "../../target/wasm32-unknown-unknown/release/pbacid_wasm.wasm?inline";

/** 格子のマス数。x は極板の間、y は高さ、z は幅。 */
export type Shape = { nx: number; ny: number; nz: number };

/** 1刻みの係数。Rustの `Rates` と同じ並び。dt は秒、ほかは単位なし。 */
export type Rates = { dt: number; kx: number; ky: number; kz: number; sink: number };

/** 車の使い方。Rustの `Habit` と同じ。電流は A、走行は片道の分。 */
export type Habit = { darkA: number; crankA: number; driveMin: number; daysPerWeek: number };

/** 地図の範囲。1マスが電池1台。気温は℃、最初の残量は0〜1。 */
export type MapRange = { size: number; coldC: number; hotC: number; lowSoc: number; highSoc: number };

/**
 * 何年も続ける暮らし方。Rustの `winters::Life` と同じ。
 * snapC は、毎朝が平年の最低気温より何℃低いか。hardenDays は、25℃で硬くなる時定数（日）。
 */
export type Life = {
  darkA: number; crankA: number; daysPerWeek: number; snapC: number; hardenDays: number;
};

/** 1週間の初めの状態。`margin` は合否の目安までの余裕 (V)、`capacity` は使える容量（新品を1）。 */
export type WeekPoint = { margin: number; capacity: number };

/** 1日ぶんの記録。朝の残量と、始動したときの電圧。 */
export type Morning = { soc: number; volt: number };

/** 推定くらべの、車の使い方の数。Rustの `Usage::ALL` と同じ。 */
export const RACE_USAGES = 3;

/** ずれの範囲と、ふつうの大きさ。Rustの `estimate::Range` と同じ。 */
export type Range = { low: number; high: number; usual: number };

/** 推定器の調整のうち、画面で変えられる4つ。単位は人が読みやすいもの。 */
export type RaceTuning = { restMin: number; observerH: number; observerI: number; kalmanMv: number };

/** 1台の経過の1点。`guesses` は4つの推定の残量。 */
export type RacePoint = { day: number; truth: number; guesses: number[] };

// WASMが外へ出している関数の一覧。型はTypeScriptの検査のためだけにあり、
// 実物と合っているかは調べてくれない。Rust側を変えたら、ここも手で直す。
// 真偽値は 0 か 1 で渡し、番地は number で返ってくる
type Exports = {
  memory: WebAssembly.Memory;
  volume_new(nx: number, ny: number, nz: number, soc: number, lugBias: number): void;
  volume_rates(mixing: number): number;
  volume_step(supply: number, mixing: number, count: number): void;
  volume_lug(lugBias: number): void;
  volume_paint(side: number, y: number, z: number, radius: number, alive: number): void;
  volume_acid(): number;
  volume_plate(): number;
  volume_supply(socChange: number): number;
  next_soc(soc: number, currentA: number, dt: number): number;
  mean_acid(soc: number): number;
  soc_of(mean: number): number;
  fleet_new(size: number, coldC: number, hotC: number, lowSoc: number, highSoc: number): void;
  fleet_habit(darkA: number, crankA: number, driveMin: number, daysPerWeek: number): void;
  fleet_common(): number;
  fleet_climates(): number;
  fleet_run(): number;
  fleet_one(x: number, y: number): number;
  fleet_history(x: number, y: number, days: number): number;
  winters_new(size: number, lowMin: number, highMin: number): void;
  winters_life(
    darkA: number, crankA: number, daysPerWeek: number, snapC: number, hardenDays: number,
  ): void;
  winters_common(): number;
  winters_weeks(): number;
  winters_run(): number;
  winters_one(x: number, y: number): number;
  winters_history(x: number, y: number): number;
  race_new(): void;
  race_usage(usage: number): void;
  race_axes(size: number, xAxis: number, yAxis: number): void;
  race_base(index: number, value: number): void;
  race_tune(restSpanS: number, observerP: number, observerI: number, kalmanSlowV: number): void;
  race_ranges(): number;
  race_rules(): number;
  race_field(): number;
  race_moments(): number;
  race_days(): number;
  race_start(): void;
  race_day(day: number): number;
  race_one(x: number, y: number, everyS: number): number;
  race_trace(): number;
  race_one_worst(): number;
};

/** 本体のファイルはページに埋め込んであるので、文字列から元に戻す。 */
function wasmBytes(): Uint8Array<ArrayBuffer> {
  // data URL は「data:種類;base64,中身」の形。コンマより後ろが中身
  const text = atob(wasmUrl.slice(wasmUrl.indexOf(",") + 1));
  return Uint8Array.from(text, (c) => c.charCodeAt(0));
}

/** 立体の電解液、電池の大群、残量の推定くらべを、1つずつ持つ計算係。 */
export class Core {
  /**
   * WASMを読み込んで使えるようにする。
   *
   * 読み込みは終わるまで待つ必要があるが、`new` は待てない。そこで、待つ仕事は
   * この関数で済ませ、できあがったものをコンストラクターに渡す（ほかのクラスも同じ形）。
   */
  static async create(): Promise<Core> {
    const { instance } = await WebAssembly.instantiate(wasmBytes());
    return new Core(instance.exports as Exports);
  }

  // 配列の長さは番地からは分からないので、こちらで覚えておく
  private shape: Shape = { nx: 0, ny: 0, nz: 0 };
  private mapSize = 0;
  private wintersSize = 0;
  private raceSize = 0;

  private constructor(private readonly rust: Exports) {}

  // `address` 番地から、32ビットの小数を `count` 個のぞく窓を作る。
  // 計算が進むとWASMのメモリが広がることがあり、そのとき古い buffer は無効になる
  // （長さ0になる）。だから窓は取っておかず、毎回作り直す
  private floats(address: number, count: number) {
    return new Float32Array(this.rust.memory.buffer, address, count);
  }

  // ===== 立体の電解液 =====

  /** 均一な電解液から始める。`soc` は残量（0〜1）、`lugBias` は耳のそばへの偏り。 */
  newVolume(shape: Shape, soc: number, lugBias: number) {
    this.shape = shape;
    this.rust.volume_new(shape.nx, shape.ny, shape.nz, soc, lugBias);
  }

  /** 1刻みの係数。`mixing` は、かき混ぜているか。 */
  rates(mixing: boolean): Rates {
    // +mixing は、真偽値を 0 か 1 の数にする書き方
    const [dt, kx, ky, kz, sink] = this.floats(this.rust.volume_rates(+mixing), 5);
    return { dt, kx, ky, kz, sink };
  }

  /** CPUで `count` 刻み進める。`supply` は極板1枚が1刻みで出し入れする硫酸（放電なら負）。 */
  step(count: number, supply: number, mixing: boolean) {
    this.rust.volume_step(supply, +mixing, count);
  }

  /** 耳のそばに電流が偏る強さを変える。 */
  setLugBias(lugBias: number) { this.rust.volume_lug(lugBias); }

  /** 極板を塗る。`side` は0が負極、1が正極。長さは極板の高さを1とする。 */
  paint(side: 0 | 1, y: number, z: number, radius: number, alive: boolean) {
    this.rust.volume_paint(side, y, z, radius, +alive);
  }

  /** 各マスの「比重 − 1」。 */
  acid() {
    return this.floats(this.rust.volume_acid(), this.shape.nx * this.shape.ny * this.shape.nz);
  }

  /** 極板の状態。1か所につき「電流の届きやすさ」と「働き」の2つ。 */
  plate() {
    // 2枚 × ny × nz か所 × 2つ
    return this.floats(this.rust.volume_plate(), 2 * this.shape.ny * this.shape.nz * 2);
  }

  // 下の4つは、Rustの関数に渡すだけ。意味は volume.rs の plate_supply、next_soc、
  // mean_acid、soc_of を参照
  supply = (socChange: number) => this.rust.volume_supply(socChange);
  nextSoc = (soc: number, currentA: number, dt: number) => this.rust.next_soc(soc, currentA, dt);
  meanAcid = (soc: number) => this.rust.mean_acid(soc);
  socOf = (mean: number) => this.rust.soc_of(mean);

  // ===== 電池の大群 =====

  /** 地図の範囲を決める。続けて `setHabit` を呼ぶ。 */
  newFleet(map: MapRange) {
    this.mapSize = map.size;
    this.rust.fleet_new(map.size, map.coldC, map.hotC, map.lowSoc, map.highSoc);
  }

  /** 車の使い方を決める。気温ごとの係数も、ここで計算し直される。 */
  setHabit(h: Habit) {
    this.rust.fleet_habit(h.darkA, h.crankA, h.driveMin, h.daysPerWeek);
  }

  /** すべての電池で共通の値。Rustの `Common` の6つ。 */
  fleetCommon = () => this.floats(this.rust.fleet_common(), 6);

  /** 気温ごとの値。Rustの `Climate` の6つが、地図の列の数だけ並ぶ。 */
  fleetClimates = () => this.floats(this.rust.fleet_climates(), this.mapSize * 6);

  /** CPUで全部の電池を計算し、「何日目に始動できなくなるか」を返す。 */
  runFleet() {
    const address = this.rust.fleet_run(); // 先に呼ぶ。計算中にメモリが広がることがある
    return new Uint32Array(this.rust.memory.buffer, address, this.mapSize ** 2);
  }

  /** 1台だけ計算する。 */
  failDay = (x: number, y: number) => this.rust.fleet_one(x, y);

  /** 1台の `days` 日ぶんの経過。 */
  history(x: number, y: number, days: number): Morning[] {
    // [残量0, 電圧0, 残量1, 電圧1, …] と並んでいるのを、1日ずつの組にする
    const flat = this.floats(this.rust.fleet_history(x, y, days), days * 2);
    return Array.from({ length: days }, (_, d) => ({ soc: flat[d * 2], volt: flat[d * 2 + 1] }));
  }

  // ===== 何年目の冬か =====

  /** 地図の範囲を決める。横は7か所、縦は片道の走行（分）。続けて `setLife` を呼ぶ。 */
  newWinters(size: number, lowMin: number, highMin: number) {
    this.wintersSize = size;
    this.rust.winters_new(size, lowMin, highMin);
  }

  /** 暮らし方を決める。場所と週の表も、ここで計算し直される。 */
  setLife(l: Life) {
    this.rust.winters_life(l.darkA, l.crankA, l.daysPerWeek, l.snapC, l.hardenDays);
  }

  /** すべての電池で共通の値。Rustの `Common` の6つ。 */
  wintersCommon = () => this.floats(this.rust.winters_common(), 6);

  /** 場所と週の表。Rustの `Week` の8つが、52週 × 横のマス数だけ並ぶ。 */
  wintersWeeks = () => this.floats(this.rust.winters_weeks(), 52 * this.wintersSize * 8);

  /** CPUで全部の電池を計算し、「何日目に始動できなくなるか」を返す。 */
  runWinters() {
    const address = this.rust.winters_run(); // 先に呼ぶ。計算中にメモリが広がることがある
    return new Uint32Array(this.rust.memory.buffer, address, this.wintersSize ** 2);
  }

  /** 1台だけ計算する。 */
  wintersFailDay = (x: number, y: number) => this.rust.winters_one(x, y);

  /** 1台の、週ごとの経過。始動できなくなった週で終わる。 */
  wintersHistory(x: number, y: number): WeekPoint[] {
    const weeks = Math.min(520, Math.floor(this.rust.winters_one(x, y) / 7) + 1);
    const flat = this.floats(this.rust.winters_history(x, y), weeks * 2);
    return Array.from({ length: weeks }, (_, w) => ({ margin: flat[w * 2], capacity: flat[w * 2 + 1] }));
  }

  // ===== 残量の推定くらべ =====

  /** 作り直す。使い方は通勤、ずれはふつうの大きさ、調整は選んだ値。 */
  newRace() { this.rust.race_new(); }

  /** 車の使い方を選ぶ。0が通勤、1が配達、2が置きっぱなし。 */
  setRaceUsage(usage: number) { this.rust.race_usage(usage); }

  /** 地図の一辺の台数と、横軸、縦軸にするずれの番号（0〜6）。 */
  setRaceAxes(size: number, xAxis: number, yAxis: number) {
    this.raceSize = size;
    this.rust.race_axes(size, xAxis, yAxis);
  }

  /** 軸に選ばなかったずれの大きさを1つ変える。 */
  setRaceBase(index: number, value: number) { this.rust.race_base(index, value); }

  /** 推定器の調整を変える。Rustの式が使う単位（秒とV）に直して渡す。 */
  tuneRace(t: RaceTuning) {
    this.rust.race_tune(t.restMin * 60, 1 / (t.observerH * 3600), t.observerI, t.kalmanMv / 1000);
  }

  /** 7つのずれの範囲。 */
  raceRanges(): Range[] {
    const flat = this.floats(this.rust.race_ranges(), 7 * 3);
    return Array.from({ length: 7 }, (_, i) => ({
      low: flat[i * 3], high: flat[i * 3 + 1], usual: flat[i * 3 + 2],
    }));
  }

  /** GPUへ送る決まり。Rustの `Rules`（31個）に `Field`（21個）を続けた、race.wgsl の Rules の並び。 */
  raceRules() {
    return new Float32Array([
      ...this.floats(this.rust.race_rules(), 31), ...this.floats(this.rust.race_field(), 21),
    ]);
  }

  /** 各日の最初の刻みの番号（14日ぶん）と、最後に刻みの総数。 */
  raceDays() { return new Uint32Array(this.rust.memory.buffer, this.rust.race_days(), 15); }

  /** 刻みの列。1刻みにつき9つ。 */
  raceMoments() { return this.floats(this.rust.race_moments(), this.raceDays()[14] * 9); }

  /** CPUで計算する準備。続けて `raceDay` を0日目から順に呼ぶ。 */
  startRace() { this.rust.race_start(); }

  /** CPUで1日ぶん進め、その日いちばんの外れを返す。1台につき、推定ごとの4つずつ。 */
  raceDay(day: number) { return this.floats(this.rust.race_day(day), this.raceSize ** 2 * 4); }

  /** 1台の2週間。`points` は20分おきの経過、`worst` は日ごと、推定ごとのいちばんの外れ。 */
  raceOne(x: number, y: number) {
    const count = this.rust.race_one(x, y, 1200);
    const flat = this.floats(this.rust.race_trace(), count * 6);
    const points: RacePoint[] = Array.from({ length: count }, (_, i) => ({
      day: flat[i * 6], truth: flat[i * 6 + 1], guesses: [...flat.subarray(i * 6 + 2, i * 6 + 6)],
    }));
    const days = this.floats(this.rust.race_one_worst(), 14 * 4);
    return { points, worst: Array.from({ length: 14 }, (_, d) => [...days.subarray(d * 4, d * 4 + 4)]) };
  }
}
