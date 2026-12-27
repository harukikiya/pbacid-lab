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

/** 1日ぶんの記録。朝の残量と、始動したときの電圧。 */
export type Morning = { soc: number; volt: number };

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
};

/** 本体のファイルはページに埋め込んであるので、文字列から元に戻す。 */
function wasmBytes(): Uint8Array<ArrayBuffer> {
  // data URL は「data:種類;base64,中身」の形。コンマより後ろが中身
  const text = atob(wasmUrl.slice(wasmUrl.indexOf(",") + 1));
  return Uint8Array.from(text, (c) => c.charCodeAt(0));
}

/** 立体の電解液と電池の大群を、1つずつ持つ計算係。 */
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

  /** すべての電池で共通の値。Rustの `Common` の7つ。 */
  fleetCommon = () => this.floats(this.rust.fleet_common(), 7);

  /** 気温ごとの値。Rustの `Climate` の5つが、地図の列の数だけ並ぶ。 */
  fleetClimates = () => this.floats(this.rust.fleet_climates(), this.mapSize * 5);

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
}
