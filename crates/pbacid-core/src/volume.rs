//! 立体の電解液: 極板2枚のあいだを、縦・横・奥行きのマスに分けて比重を解く。
//!
//! WebGPU版（`app/src/volume/*.wgsl`）の参照実装。関数の並びと名前を
//! WGSLのファイルとそろえてあるので、左右に並べて読める。
//!
//! ```text
//!        x: 極板の間        y: 高さ（0が下）     z: 幅
//!   負極 | 電解液 | 正極     耳（端子へつながる所）は上。負極は手前寄り、正極は奥寄り
//! ```
//!
//! ## 1刻みでやること
//!
//! 1. [`Volume::react`] 極板の表面で硫酸を出し入れする
//! 2. [`Volume::diffuse`] となりのマスと混ざる
//! 3. [`Volume::swirl`] 濃さの左右の差から、液の回り方を決める
//! 4. [`Volume::flow`] その流れに乗って硫酸が動く
//!
//! ## なぜ平面の計算と違う式か
//!
//! [`crate::patterns::stratification`] は「濃い液は下の段より濃いあいだ沈む」という
//! 上下だけのやり取りで済ませている。場所によって働きが違う立体でこれを使うと、
//! 放電しているのに底が元より濃くなった。液が沈めば、同じだけ別の液が上がるはず
//! なので、ここでは液の流れそのものを解く。
//!
//! 流れは、マスの角に置いた「回る強さ」（流れ関数）で表す。となり合う角の差が
//! 面を通る量になり、どのマスも入る量と出る量がかならず等しい。だから硫酸の量は
//! 変わらず、流れだけで元より濃くなったり薄くなったりもしない。
//!
//! ## 持っている値は「比重 − 1」
//!
//! 水なら0で、硫酸の量におおよそ比例する。32ビットの小数は0に近いほど
//! 細かく表せるので、比重のまま持つより計算の誤差も小さい。
//!
//! ## 足した仮定
//!
//! - **耳に近いほどよく働く。** 極板の格子は電流が遠くへ行くほど通りにくい。
//!   距離で指数関数的に弱まる形にした。強さ `lug_bias` は仮定値。
//! - **放電では、硫酸の濃い所ほどよく働く。** 薄くなった所は反応が弱まるので、
//!   長く放電しても比重が水（1.0）を下回らない。
//! - **塗った所はほとんど働かない。** 硬い硫酸鉛で覆われた場所のつもりで、
//!   働きを [`DEAD`] 倍にする。電流は残りの場所に集まる。
//! - **流れの強さは平面の計算と同じ値。** ただし1刻みで [`MAX_FLOW`] マスまで。
//!   極板の間は、広げた形（マスを立方体とみなす）で解く。
//!
//! 省略: 極板の中の細孔、正極と負極の反応の違い、幅方向の液の流れ
//! （セパレーターの縦のリブでさえぎられるとみなす）、ガスによる撹拌、水の減少。

use crate::cell::BatteryParams;
use crate::patterns::stratification as flat;

/// 塗った所の働き（健康な所を1とした割合）。仮定値。0にしないのは、
/// 全部塗ったときに硫酸の行き場がなくなるのを防ぐため。
pub const DEAD: f32 = 0.02;

/// 1刻みで液が進むのは、このマス数まで。超えると計算が発散する。
pub const MAX_FLOW: f32 = 0.25;

/// 電極の高さ (m) と幅 (m)。PyBaMMのSulzer2019の値。
const HEIGHT_M: f64 = 0.114;
const WIDTH_M: f64 = 0.065;
/// 刻みの上限 (秒)。平面の計算と同じ。
const MAX_DT_S: f64 = flat::DT_S;

/// 格子の形。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// 極板の間のマス数。
    pub nx: usize,
    /// 高さのマス数。
    pub ny: usize,
    /// 幅のマス数。
    pub nz: usize,
}

impl Shape {
    /// マスの総数。
    pub fn cells(&self) -> usize { self.nx * self.ny * self.nz }

    /// マスの番号。x、y、z の順に並べる。
    pub fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.ny + y) * self.nx + x
    }

    /// 極板の上の場所の番号。`side` は0が負極、1が正極。
    pub fn plate_index(&self, side: usize, y: usize, z: usize) -> usize {
        (side * self.nz + z) * self.ny + y
    }
}

/// 1刻みの係数。GPUにもここで決めた値をそのまま渡す。
#[derive(Debug, Clone, Copy)]
pub struct Rates {
    /// 刻み (秒)。
    pub dt_s: f32,
    /// 極板の間、高さ、幅のそれぞれで、となりと混ざる割合。
    pub kx: f32,
    /// 高さ。
    pub ky: f32,
    /// 幅。
    pub kz: f32,
    /// 液が動く強さ（比重差1あたり、1刻みに何マス進むか）。
    pub sink: f32,
}

impl Rates {
    /// 計算が発散しない範囲で、いちばん大きな刻みを選ぶ。
    ///
    /// 陽解法の安定条件は `2·(kx + ky + kz) ≤ 1`。マスを細かくするほど
    /// 刻みも細かくする必要があり、計算の量は急に増える。
    pub fn new(shape: Shape, mixing: bool) -> Self {
        let per_s = |n: usize, tau_s: f64| (n * n) as f64 / (flat::PI2 * tau_s);
        let still = |length_m: f64| length_m * length_m / (flat::PI2 * flat::ACID_DIFFUSIVITY);
        let tau = |length_m: f64| if mixing { flat::MIX_S } else { still(length_m) };
        let x = per_s(shape.nx, flat::TAU_X_S) / 4.0;
        let y = per_s(shape.ny, tau(HEIGHT_M));
        // 幅が1マスなら、となりがいない
        let z = if shape.nz == 1 { 0.0 } else { per_s(shape.nz, tau(WIDTH_M)) };
        let dt = (0.4 / (x + y + z)).min(MAX_DT_S);
        // 沈む速さは「1秒に何マス」なので、縦を細かくしたぶんマス数を増やす
        let sink = flat::SINK * shape.ny as f64 / flat::NY as f64;
        Self {
            dt_s: dt as f32,
            kx: (x * dt) as f32,
            ky: (y * dt) as f32,
            kz: (z * dt) as f32,
            sink: (sink * dt) as f32,
        }
    }
}

/// `dt_s` 秒後の残量（0〜1）。放電が正。
pub fn next_soc(soc: f64, current_a: f64, dt_s: f64) -> f64 {
    let p = BatteryParams::automotive_12v();
    let ah = current_a * dt_s / 3600.0;
    let used = if current_a > 0.0 { ah } else { ah * p.charge_efficiency };
    (soc - used / p.capacity_ah).clamp(0.0, 1.0)
}

/// 残量に対応する「比重 − 1」の平均。
pub fn mean_acid(soc: f64) -> f64 {
    let p = BatteryParams::automotive_12v();
    p.specific_gravity_empty - 1.0 + (p.specific_gravity_full - p.specific_gravity_empty) * soc
}

/// 「比重 − 1」の平均から残量を逆に求める（[`mean_acid`] の逆）。
pub fn soc_of(mean: f64) -> f64 { (mean - mean_acid(0.0)) / (mean_acid(1.0) - mean_acid(0.0)) }

/// 残量が `soc_change` 変わるとき、極板1枚が出し入れする硫酸の量。
/// 2枚で半分ずつ。全体の平均がいつも [`mean_acid`] と合うように決める。
pub fn plate_supply(shape: Shape, soc_change: f64) -> f64 {
    (mean_acid(soc_change) - mean_acid(0.0)) * shape.cells() as f64 / 2.0
}

/// 極板の上の1か所。
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Spot {
    /// 電流の届きやすさ。耳のそばが1。
    pub reach: f32,
    /// 働き。健康なら1、塗った所は [`DEAD`]。
    pub alive: f32,
}

/// 立体の電解液と、両側の極板。
#[derive(Debug, Clone)]
pub struct Volume {
    /// 格子の形。
    pub shape: Shape,
    /// 各マスの「比重 − 1」。
    pub acid: Vec<f32>,
    /// 極板の上の場所。負極、正極の順。
    pub plate: Vec<Spot>,
    /// 計算の途中の「比重 − 1」。
    next: Vec<f32>,
    /// マスの左下の角での、液の回る強さ。
    spin: Vec<f32>,
    /// 段ごとの、液を動かす強さ。
    push: Vec<f32>,
}

impl Volume {
    /// 均一な電解液から始める。
    pub fn new(shape: Shape, soc: f64, lug_bias: f32) -> Self {
        let acid = vec![mean_acid(soc) as f32; shape.cells()];
        let mut volume = Self {
            shape,
            next: acid.clone(),
            spin: vec![0.0; shape.cells()],
            push: vec![0.0; shape.ny * shape.nz],
            acid,
            plate: vec![Spot { reach: 1.0, alive: 1.0 }; 2 * shape.ny * shape.nz],
        };
        volume.set_lug_bias(lug_bias);
        volume
    }

    /// 耳のそばに電流が偏る強さを変える。0なら極板のどこも同じ。
    pub fn set_lug_bias(&mut self, lug_bias: f32) {
        let s = self.shape;
        for side in 0..2 {
            for z in 0..s.nz {
                for y in 0..s.ny {
                    self.plate[s.plate_index(side, y, z)].reach = reach(s, side, y, z, lug_bias);
                }
            }
        }
    }

    /// 極板の丸い範囲の働きを変える。場所と半径は、極板の高さを1とした長さ。
    pub fn paint(&mut self, side: usize, y: f32, z: f32, radius: f32, alive: f32) {
        let s = self.shape;
        for iz in 0..s.nz {
            for iy in 0..s.ny {
                let (dy, dz) = (height_at(s, iy) - y, width_at(s, iz) - z);
                if dy * dy + dz * dz <= radius * radius {
                    self.plate[s.plate_index(side, iy, iz)].alive = alive;
                }
            }
        }
    }

    /// 1刻み進める。`supply` は [`plate_supply`] の値で、放電なら負。
    pub fn step(&mut self, supply: f32, rates: &Rates) {
        self.react(supply);
        self.diffuse(rates);
        self.swirl(rates);
        self.flow();
    }

    /// 極板の表面で硫酸を出し入れする（`react.wgsl`）。
    ///
    /// 決まった量を、働きの強い所ほど多くなるように配る。
    pub fn react(&mut self, supply: f32) {
        let s = self.shape;
        for (side, x) in [(0, 0), (1, s.nx - 1)] {
            let mut weights = vec![0.0; s.ny * s.nz];
            for z in 0..s.nz {
                for y in 0..s.ny {
                    let spot = self.plate[s.plate_index(side, y, z)];
                    // 充電では硫酸が足りなくなることがないので、濃さは関係しない
                    let fuel = if supply < 0.0 { self.acid[s.index(x, y, z)] } else { 1.0 };
                    weights[z * s.ny + y] = spot.reach * spot.alive * fuel;
                }
            }
            // 1刻みで使えるのは、表面にある硫酸の半分まで。足りなければ電流を出しきれない
            let share = (supply / weights.iter().sum::<f32>()).max(-0.5);
            for z in 0..s.nz {
                for y in 0..s.ny {
                    self.acid[s.index(x, y, z)] += share * weights[z * s.ny + y];
                }
            }
        }
    }

    /// となりのマスと混ざる（`diffuse.wgsl`）。`acid` を読んで `next` に書く。
    pub fn diffuse(&mut self, r: &Rates) {
        let s = self.shape;
        let c = &self.acid;
        for z in 0..s.nz {
            for y in 0..s.ny {
                for x in 0..s.nx {
                    let here = c[s.index(x, y, z)];
                    // 端では自分自身をとなりとみなす（外との出入りなし）
                    let gap = c[s.index(x.saturating_sub(1), y, z)]
                        + c[s.index((x + 1).min(s.nx - 1), y, z)] - 2.0 * here;
                    let height = c[s.index(x, y.saturating_sub(1), z)]
                        + c[s.index(x, (y + 1).min(s.ny - 1), z)] - 2.0 * here;
                    let width = c[s.index(x, y, z.saturating_sub(1))]
                        + c[s.index(x, y, (z + 1).min(s.nz - 1))] - 2.0 * here;
                    self.next[s.index(x, y, z)] =
                        here + r.kx * gap + r.ky * height + r.kz * width;
                }
            }
        }
    }

    /// 液の回り方を、いまの濃さに合わせて少しずつ直す（`swirl.wgsl`）。
    ///
    /// 左が濃ければ左が沈んで右が上がる。角ごとに、まわり4つの角の平均と
    /// 左右の濃さの差から、釣り合う回り方へ近づける（赤黒のガウス・ザイデル法）。
    /// 濃さはゆっくりしか変わらないので、1刻みに1往復で追いつく。
    pub fn swirl(&mut self, r: &Rates) {
        let s = self.shape;
        for z in 0..s.nz {
            for y in 0..s.ny {
                let row = &self.next[s.index(0, y, z)..][..s.nx];
                let mean = row.iter().sum::<f32>() / s.nx as f32;
                let widest = row.iter().fold(1e-6, |m: f32, c| m.max((c - mean).abs()));
                self.push[z * s.ny + y] = r.sink.min(MAX_FLOW / widest);
            }
        }
        for color in 0..2 {
            for z in 0..s.nz {
                for y in 1..s.ny {
                    for x in (1..s.nx).filter(|x| (x + y) % 2 == color) {
                        let around = self.spin_at(x - 1, y, z) + self.spin_at(x + 1, y, z)
                            + self.spin_at(x, y - 1, z) + self.spin_at(x, y + 1, z);
                        let c = |x, y| self.next[s.index(x, y, z)];
                        let left = (c(x - 1, y - 1) + c(x - 1, y)) / 2.0;
                        let right = (c(x, y - 1) + c(x, y)) / 2.0;
                        let push = self.push[z * s.ny + y - 1].min(self.push[z * s.ny + y]);
                        self.spin[s.index(x, y, z)] = (around + push * (left - right)) / 4.0;
                    }
                }
            }
        }
    }

    /// 流れに乗って硫酸が動く（`flow.wgsl`）。`next` を読んで `acid` に書く。
    pub fn flow(&mut self) {
        let s = self.shape;
        // さかいを通る硫酸は、流れてくる側の濃さで決まる
        let carried = |v: f32, from: f32, to: f32| v * if v > 0.0 { from } else { to };
        for z in 0..s.nz {
            for y in 0..s.ny {
                for x in 0..s.nx {
                    let c = |x, y| self.next[s.index(x, y, z)];
                    // このマスの4つの角
                    let (sw, se) = (self.spin_at(x, y, z), self.spin_at(x + 1, y, z));
                    let (nw, ne) = (self.spin_at(x, y + 1, z), self.spin_at(x + 1, y + 1, z));
                    let here = c(x, y);
                    let mut out = 0.0;
                    if x + 1 < s.nx { out += carried(ne - se, here, c(x + 1, y)); } // 右へ
                    if x > 0 { out -= carried(nw - sw, c(x - 1, y), here); } // 左から
                    if y + 1 < s.ny { out += carried(nw - ne, here, c(x, y + 1)); } // 上へ
                    if y > 0 { out -= carried(sw - se, c(x, y - 1), here); } // 下から
                    self.acid[s.index(x, y, z)] = here - out;
                }
            }
        }
    }

    /// マス (x, y, z) の左下の角での、液の回る強さ。壁の上では0。
    fn spin_at(&self, x: usize, y: usize, z: usize) -> f32 {
        let s = self.shape;
        if x == 0 || y == 0 || x == s.nx || y == s.ny { return 0.0; }
        self.spin[s.index(x, y, z)]
    }
}

/// マスの中心の高さ（極板の高さを1とした長さ）。
fn height_at(s: Shape, y: usize) -> f32 { (y as f32 + 0.5) / s.ny as f32 }

/// マスの中心の幅方向の位置（極板の高さを1とした長さ）。
fn width_at(s: Shape, z: usize) -> f32 {
    (z as f32 + 0.5) / s.nz as f32 * (WIDTH_M / HEIGHT_M) as f32
}

/// 電流の届きやすさ。耳は上の端で、負極は幅の2割、正極は8割の所に置く。
fn reach(s: Shape, side: usize, y: usize, z: usize, lug_bias: f32) -> f32 {
    let lug_z = [0.2, 0.8][side] * (WIDTH_M / HEIGHT_M) as f32;
    let (dy, dz) = (1.0 - height_at(s, y), width_at(s, z) - lug_z);
    (-lug_bias * (dy * dy + dz * dz).sqrt()).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Shape = Shape { nx: 12, ny: 24, nz: 14 };

    /// 残量も一緒に進める。GPU版ではTypeScript側がこの役をする。
    fn run(v: &mut Volume, soc: &mut f64, current_a: f64, hours: f64, mixing: bool) {
        let r = Rates::new(v.shape, mixing);
        for _ in 0..(hours * 3600.0 / r.dt_s as f64).round() as usize {
            let next = next_soc(*soc, current_a, r.dt_s as f64);
            v.step(plate_supply(v.shape, next - *soc) as f32, &r);
            *soc = next;
        }
    }

    fn mean(v: &Volume) -> f64 {
        v.acid.iter().map(|&c| c as f64).sum::<f64>() / v.acid.len() as f64
    }

    /// 高さ `y`、幅 `z` の段の平均。
    fn row(v: &Volume, y: usize, z: usize) -> f32 {
        (0..v.shape.nx).map(|x| v.acid[v.shape.index(x, y, z)]).sum::<f32>() / v.shape.nx as f32
    }

    /// 下から1/5と上から1/5の、比重の平均の差。
    fn bottom_minus_top(v: &Volume) -> f32 {
        let s = v.shape;
        let band = |from: usize| {
            let rows = (0..s.nz).flat_map(|z| (from..from + s.ny / 5).map(move |y| (y, z)));
            rows.map(|(y, z)| row(v, y, z)).sum::<f32>() / (s.ny / 5 * s.nz) as f32
        };
        band(0) - band(s.ny - s.ny / 5)
    }

    #[test]
    fn agrees_with_flat_model_when_uniform() {
        // 幅も耳の偏りもなければ、平面の計算と同じ現象になる。式が違うので差の
        // 大きさは同じにはならないが、2割以内に収まる
        let shape = Shape { nx: flat::NX, ny: flat::NY, nz: 1 };
        let (mut v, mut soc) = (Volume::new(shape, 0.4, 0.0), 0.4);
        run(&mut v, &mut soc, -5.0, 6.0, false);
        let mut e = flat::Electrolyte::new(0.4);
        e.advance(-5.0, 6.0, false);
        let ratio = bottom_minus_top(&v) as f64 / (e.bottom() - e.top());
        assert!((0.8..1.2).contains(&ratio), "比 {ratio}");
    }

    #[test]
    fn flow_alone_never_makes_new_extremes() {
        // 左半分だけ濃くして混ぜずに流す。硫酸の量は変わらず、最大と最小も広がらない
        let mut v = Volume::new(SMALL, 0.5, 0.0);
        for (i, c) in v.next.iter_mut().enumerate() {
            *c = if i % SMALL.nx < SMALL.nx / 2 { 0.25 } else { 0.15 };
        }
        let r = Rates::new(SMALL, false);
        for _ in 0..500 {
            v.swirl(&r);
            v.flow();
            v.next.copy_from_slice(&v.acid);
        }
        assert!((mean(&v) - 0.20).abs() < 1e-5);
        assert!(v.acid.iter().all(|c| (0.15 - 1e-5..=0.25 + 1e-5).contains(c)));
        assert!(row(&v, 0, 3) > row(&v, SMALL.ny - 1, 3) + 0.05, "濃い液が下へ移るはず");
    }

    #[test]
    fn acid_matches_soc() {
        let (mut v, mut soc) = (Volume::new(SMALL, 0.5, 1.0), 0.5);
        run(&mut v, &mut soc, -5.0, 3.0, false);
        run(&mut v, &mut soc, 10.0, 1.0, false);
        run(&mut v, &mut soc, 0.0, 2.0, true);
        assert!((mean(&v) - mean_acid(soc)).abs() < 1e-5, "{} vs {}", mean(&v), mean_acid(soc));
    }

    #[test]
    fn long_discharge_never_goes_below_water() {
        // 極板の半分を塗り、耳の偏りも強くした厳しい条件で、20Aを3時間かけ続ける。
        // 硫酸が足りず電流は出しきれなくなるが、比重は水を下回らず、元より濃くもならない
        let (mut v, mut soc) = (Volume::new(SMALL, 0.9, 3.0), 0.9);
        for side in 0..2 { v.paint(side, 1.0, 0.3, 0.5, DEAD); }
        let start = mean_acid(0.9) as f32;
        for _ in 0..12 {
            run(&mut v, &mut soc, 20.0, 0.25, false);
            assert!(v.acid.iter().all(|&c| c > 0.0 && c < start + 1e-5));
        }
        assert!(soc_of(mean(&v)) >= soc, "出せなかったぶんは残っている");
    }

    #[test]
    fn works_harder_near_the_lug() {
        let (mut v, mut soc) = (Volume::new(SMALL, 0.9, 1.0), 0.9);
        run(&mut v, &mut soc, 10.0, 0.5, false);
        // 負極の表面: 耳のある上の手前側が、下の奥側より薄くなる
        let near = v.acid[SMALL.index(0, SMALL.ny - 1, 2)];
        let far = v.acid[SMALL.index(0, 0, SMALL.nz - 1)];
        assert!(near < far, "{near} < {far}");
    }

    #[test]
    fn painted_area_pushes_current_elsewhere() {
        let surface_low = |painted: bool| {
            let (mut v, mut soc) = (Volume::new(SMALL, 0.9, 0.0), 0.9);
            if painted { v.paint(0, 1.0, 0.3, 0.6, DEAD); }
            run(&mut v, &mut soc, 10.0, 0.5, false);
            v.acid[SMALL.index(0, 0, SMALL.nz / 2)] // 塗っていない下の端
        };
        assert!(surface_low(true) < surface_low(false));
    }

    #[test]
    fn charging_makes_the_bottom_denser_and_mixing_clears_it() {
        let (mut v, mut soc) = (Volume::new(SMALL, 0.4, 0.3), 0.4);
        run(&mut v, &mut soc, -5.0, 6.0, false);
        let charged = bottom_minus_top(&v);
        assert!(charged > 0.02, "{charged}");
        run(&mut v, &mut soc, 0.0, 3.0, true);
        assert!(bottom_minus_top(&v) < charged * 0.2);
    }
}
