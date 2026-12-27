// Rustの計算（crates/pbacid-core）を呼ぶ窓口。式も係数もここには書かない。
//
// WASMとやり取りできるのは数だけ。配列は「メモリの何番地にあるか」が返ってくるので、
// その番地から必要な個数だけ読む。名前と引数は crates/pbacid-wasm/src/lib.rs と同じ。

import wasmUrl from "../../target/wasm32-unknown-unknown/release/pbacid_wasm.wasm?inline";

/** 格子のマス数。x は極板の間、y は高さ、z は幅。 */
export type Shape = { nx: number; ny: number; nz: number };

/** 1刻みの係数。Rustの `Rates` と同じ並び。 */
export type Rates = { dt: number; kx: number; ky: number; kz: number; sink: number };

/** 車の使い方。Rustの `Habit` と同じ。 */
export type Habit = { darkA: number; crankA: number; driveMin: number; daysPerWeek: number };

/** 地図の範囲。1マスが電池1台。 */
export type MapRange = { size: number; coldC: number; hotC: number; lowSoc: number; highSoc: number };

/** 1日ぶんの記録。朝の残量と、始動したときの電圧。 */
export type Morning = { soc: number; volt: number };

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
  const text = atob(wasmUrl.slice(wasmUrl.indexOf(",") + 1));
  return Uint8Array.from(text, (c) => c.charCodeAt(0));
}

/** 立体の電解液と電池の大群を、1つずつ持つ計算係。 */
export class Core {
  static async create(): Promise<Core> {
    const { instance } = await WebAssembly.instantiate(wasmBytes());
    return new Core(instance.exports as Exports);
  }

  private shape: Shape = { nx: 0, ny: 0, nz: 0 };
  private mapSize = 0;

  private constructor(private readonly rust: Exports) {}

  // 計算が進むとメモリが広がって古い見え方が無効になるため、毎回作り直す
  private floats(address: number, count: number) {
    return new Float32Array(this.rust.memory.buffer, address, count);
  }

  // ===== 立体の電解液 =====

  newVolume(shape: Shape, soc: number, lugBias: number) {
    this.shape = shape;
    this.rust.volume_new(shape.nx, shape.ny, shape.nz, soc, lugBias);
  }

  rates(mixing: boolean): Rates {
    const [dt, kx, ky, kz, sink] = this.floats(this.rust.volume_rates(+mixing), 5);
    return { dt, kx, ky, kz, sink };
  }

  /** CPUで `count` 刻み進める。 */
  step(count: number, supply: number, mixing: boolean) {
    this.rust.volume_step(supply, +mixing, count);
  }

  /** 耳のそばに電流が偏る強さを変える。 */
  setLugBias(lugBias: number) { this.rust.volume_lug(lugBias); }

  /** 極板を塗る。長さは極板の高さを1とする。 */
  paint(side: 0 | 1, y: number, z: number, radius: number, alive: boolean) {
    this.rust.volume_paint(side, y, z, radius, +alive);
  }

  /** 各マスの「比重 − 1」。 */
  acid() {
    return this.floats(this.rust.volume_acid(), this.shape.nx * this.shape.ny * this.shape.nz);
  }

  /** 極板の状態。1か所につき「電流の届きやすさ」と「働き」の2つ。 */
  plate() {
    return this.floats(this.rust.volume_plate(), 2 * this.shape.ny * this.shape.nz * 2);
  }

  supply = (socChange: number) => this.rust.volume_supply(socChange);
  nextSoc = (soc: number, currentA: number, dt: number) => this.rust.next_soc(soc, currentA, dt);
  meanAcid = (soc: number) => this.rust.mean_acid(soc);
  socOf = (mean: number) => this.rust.soc_of(mean);

  // ===== 電池の大群 =====

  newFleet(map: MapRange) {
    this.mapSize = map.size;
    this.rust.fleet_new(map.size, map.coldC, map.hotC, map.lowSoc, map.highSoc);
  }

  setHabit(h: Habit) {
    this.rust.fleet_habit(h.darkA, h.crankA, h.driveMin, h.daysPerWeek);
  }

  /** すべての電池で共通の値。 */
  fleetCommon = () => this.floats(this.rust.fleet_common(), 7);

  /** 気温ごとの値。 */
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
    const flat = this.floats(this.rust.fleet_history(x, y, days), days * 2);
    return Array.from({ length: days }, (_, d) => ({ soc: flat[d * 2], volt: flat[d * 2 + 1] }));
  }
}
