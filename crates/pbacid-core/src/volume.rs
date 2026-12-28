//! 立体の電解液: 極板2枚のあいだを、縦・横・奥行きのマスに分けて比重を解く。
//!
//! WebGPU版（`app/src/volume/*.wgsl`）の参照実装。関数の並びと名前を
//! WGSLのファイルとそろえてあるので、左右に並べて読める。
//! 先にこちらで式の意味をつかみ、WGSLでは「GPUだとどう書き方が変わるか」だけを見る、
//! という順がやさしい。
//!
//! ## 座標
//!
//! - x: 極板の間。0が負極（`side` 0）の表面、nx−1が正極（`side` 1）の表面
//! - y: 高さ。0が下、ny−1が上
//! - z: 幅。下の図では画面に垂直な向き
//!
//! ```text
//!  y
//!  ^ [負極] 電解液 電解液 [正極]
//!  | [負極] 電解液 電解液 [正極]
//!  | [負極] 電解液 電解液 [正極]
//!  +---------------------------> x
//! ```
//!
//! 極板の上の端には耳（出っぱり。端子へつながる）がある。負極では z の小さい側、
//! 正極では大きい側に寄せてある。
//!
//! 極板そのものは計算のマスに入っていない。硫酸の出入りは、極板にふれている
//! マス（x = 0 と x = nx−1）に直接足し引きする。
//!
//! ## 1刻みでやること
//!
//! 1. [`Volume::react`] 極板の表面で硫酸を出し入れする
//! 2. [`Volume::diffuse`] となりのマスと混ざる
//! 3. [`Volume::swirl`] 濃さの左右の差から、液の回り方を決める
//! 4. [`Volume::flow`] その流れに乗って硫酸が動く
//!
//! 本当は4つが同時に起きている。1刻みを短くとれば、順番に1つずつ片づけても
//! 答えはほとんど変わらないので、式を分けて書ける（演算子分割と呼ばれるやり方）。
//!
//! 濃さの配列は2枚あり、`acid → diffuse → next → flow → acid` と行き来する。
//! 同じ配列を読みながら書くと、先に書きかえたマスの値をとなりが読んでしまい、
//! 計算する順番で答えが変わるため。GPUでは全マスを同時に計算するので、なおさら要る。
//!
//! ## なぜ平面の計算と違う式か
//!
//! [`crate::patterns::stratification`] は「濃い液は下の段より濃いあいだ沈む」という
//! 上下だけのやり取りで済ませている。場所によって働きが違う立体でこれを使うと、
//! 放電しているのに底が元より濃くなった。液が沈めば、同じだけ別の液が上がるはず
//! なので、ここでは液の流れそのものを解く。
//!
//! 流れは、マスの角に置いた「回る強さ」（流れ関数 ψ）で表す。となり合う角の差が
//! 面を通る量になる。
//!
//! ```text
//!  nw ---- ne
//!   | マス |
//!  sw ---- se
//!
//!  右の面から出る量 = ne − se
//!  上の面から出る量 = nw − ne
//!  左の面から入る量 = nw − sw
//!  下の面から入る量 = sw − se
//! ```
//!
//! 出る量の合計から入る量の合計を引くと `(ne − se) + (nw − ne) − (nw − sw) − (sw − se) = 0`。
//! 角の値が何であっても打ち消し合うので、どのマスも入る量と出る量がかならず等しい。
//! だから硫酸の量は変わらず、流れだけで元より濃くなったり薄くなったりもしない。
//!
//! 角の値は、次の式を満たすように決める。`c` は濃さ、`push` は液の動きやすさ。
//! 壁の上では ψ = 0 とする。
//!
//! ```text
//!  ∂²ψ/∂x² + ∂²ψ/∂y² = push · ∂c/∂x
//! ```
//!
//! 砂の層や狭いすき間をゆっくり流れる液（ダルシー則: 速さが力に比例する）に、
//! 重さの違いで力がかかるときの式と同じ形。勢い（慣性）は無視している。
//!
//! ## 持っている値は「比重 − 1」
//!
//! 水なら0で、硫酸の量におおよそ比例する。空で0.100、満充電で0.265。
//! 32ビットの小数は0に近いほど細かく表せるので、比重のまま持つより計算の誤差も小さい
//! （1.2のそばの目盛りは約1.2×10⁻⁷、0.2のそばでは約1.5×10⁻⁸）。
//!
//! 64ビットにしないのは、WGSLに64ビットの小数がないため。GPUと同じ32ビットで計算して
//! おくと、突き合わせで出た差が「式の写し間違い」なのか「桁の違い」なのかで迷わない。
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
/// 全部塗ったときに硫酸の行き場がなくなるのを防ぐため
/// （[`Volume::react`] で、働きの合計が0だと0で割ることになる）。
pub const DEAD: f32 = 0.02;

/// 1刻みで液が進むのは、このマス数まで。
///
/// 1刻みで出ていく量がマスの中身を超えると、濃さがマイナスになって計算が発散する。
/// 上下と左右の両方へ出ていくことがあるので、1ではなく余裕を見た値にしてある。
pub const MAX_FLOW: f32 = 0.25;

/// 電極の高さ (m)。PyBaMM（電池シミュレーションの公開ライブラリ）の、鉛蓄電池の
/// パラメータ集 Sulzer2019 の値。
const HEIGHT_M: f64 = 0.114;
/// 電極の幅 (m)。出どころは高さと同じ。
const WIDTH_M: f64 = 0.065;
/// 刻みの上限 (秒)。平面の計算と同じ。マスが粗くて安定条件に余裕があるときも、
/// これより大きくは進めない。
const MAX_DT_S: f64 = flat::DT_S;

/// 格子の形。
///
/// 画面では、高さと幅のマスがほぼ同じ長さ（約1mm）になる 32×112×64 などを使う。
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

    /// マスの番号。立体の (x, y, z) を、1列に並んだ配列の何番目かに直す。
    ///
    /// x がいちばん速く進む。Cの `acid[nz][ny][nx]` と同じ並びで、となりのマスは
    /// x方向なら1つ、y方向なら `nx`、z方向なら `nx·ny` だけ離れている。
    /// WGSLの `index` と同じ式でないと、GPUへ送った配列の意味が変わってしまう。
    pub fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.ny + y) * self.nx + x
    }

    /// 極板の上の場所の番号。`side` は0が負極、1が正極。
    ///
    /// 負極の全部、正極の全部の順。1枚の中では y がいちばん速く進む。
    pub fn plate_index(&self, side: usize, y: usize, z: usize) -> usize {
        (side * self.nz + z) * self.ny + y
    }
}

/// 1刻みの係数。GPUにもここで決めた値をそのまま渡す。
///
/// `k` は拡散の計算で「1刻みに、となりとの差の何割が移るか」。
/// 拡散係数 D (m²/s)、刻み dt (s)、マスの幅 dx (m) から `D·dt/dx²` で決まり、単位はない。
#[derive(Debug, Clone, Copy)]
pub struct Rates {
    /// 刻み (秒)。
    pub dt_s: f32,
    /// 極板の間（x）で、となりと混ざる割合。
    pub kx: f32,
    /// 高さ（y）で、となりと混ざる割合。
    pub ky: f32,
    /// 幅（z）で、となりと混ざる割合。
    pub kz: f32,
    /// 液が動く強さ（比重差1あたり、1刻みに何マス進むか）。
    pub sink: f32,
}

impl Rates {
    /// 計算が発散しない範囲で、いちばん大きな刻みを選ぶ。
    ///
    /// いまの値だけから次の値を直接求める解き方（陽解法）は、式が簡単でGPUにも向くが、
    /// 刻みが粗いと発散する。安定条件は `2·(kx + ky + kz) ≤ 1`。[`Volume::diffuse`] の式で
    /// 自分の値に掛かる `1 − 2·(kx + ky + kz)` がマイナスにならない、という意味になる。
    ///
    /// マスを細かくするほど刻みも細かくする必要があり、計算の量は急に増える。
    /// 1辺を半分にすると、マスは8倍、刻みの数は4倍で、合わせて32倍になる。
    ///
    /// `mixing` は、走行の振動などで液がかき混ぜられているか。
    pub fn new(shape: Shape, mixing: bool) -> Self {
        // 時定数 τ (秒) から、1秒あたりの混ざる割合 D/dx² を逆算する。
        // 長さ L の閉じた箱で、端から端への濃さの差は τ = L²/(π²D) で消える。
        // dx = L/n を使って D を消すと、D/dx² = n²/(π²τ) になる
        let per_s = |n: usize, tau_s: f64| (n * n) as f64 / (flat::PI2 * tau_s);
        // 静かに置いたときの時定数。高さ114mmなら約5日、幅65mmなら約1.7日
        let still = |length_m: f64| length_m * length_m / (flat::PI2 * flat::ACID_DIFFUSIVITY);
        let tau = |length_m: f64| if mixing { flat::MIX_S } else { still(length_m) };
        // 極板の間だけ4で割る。両方の極板で同じだけ硫酸が出入りするので、濃さの形は
        // 「両端と真ん中の差」になる。これは端から端への差の4倍速く消える
        // （τ = L²/(4π²D)）。その τ を TAU_X_S にそろえるための4
        let x = per_s(shape.nx, flat::TAU_X_S) / 4.0;
        let y = per_s(shape.ny, tau(HEIGHT_M));
        // 幅が1マスなら、となりがいない
        let z = if shape.nz == 1 { 0.0 } else { per_s(shape.nz, tau(WIDTH_M)) };
        // 安定条件の上限は、合計で0.5。その8割の0.4にとどめる
        let dt = (0.4 / (x + y + z)).min(MAX_DT_S);
        // 沈む速さは「1秒に何マス」なので、縦を細かくしたぶんマス数を増やす
        let sink = flat::SINK * shape.ny as f64 / flat::NY as f64;
        // ここまで64ビットで計算し、最後に1度だけ32ビットへ丸める
        Self {
            dt_s: dt as f32,
            kx: (x * dt) as f32,
            ky: (y * dt) as f32,
            kz: (z * dt) as f32,
            sink: (sink * dt) as f32,
        }
    }
}

/// `dt_s` 秒後の残量（0〜1）。電流 `current_a` (A) は放電が正、充電が負。
///
/// 残量は電流の積み上げ（Ah）で数える。充電では、流した電気の一部が副反応に使われるので
/// 充電効率を掛ける。大電流で容量が減るPeukertの補正は、平面の計算と同じで入れていない。
pub fn next_soc(soc: f64, current_a: f64, dt_s: f64) -> f64 {
    let p = BatteryParams::automotive_12v();
    let ah = current_a * dt_s / 3600.0;
    let used = if current_a > 0.0 { ah } else { ah * p.charge_efficiency };
    (soc - used / p.capacity_ah).clamp(0.0, 1.0)
}

/// 残量に対応する「比重 − 1」の平均。
///
/// 放電すると硫酸が水に変わり、比重は残量にほぼ比例して下がる。空（1.100）と
/// 満充電（1.265）のあいだを直線でつなぐ。
pub fn mean_acid(soc: f64) -> f64 {
    let p = BatteryParams::automotive_12v();
    p.specific_gravity_empty - 1.0 + (p.specific_gravity_full - p.specific_gravity_empty) * soc
}

/// 「比重 − 1」の平均から残量を逆に求める（[`mean_acid`] の逆）。
pub fn soc_of(mean: f64) -> f64 { (mean - mean_acid(0.0)) / (mean_acid(1.0) - mean_acid(0.0)) }

/// 残量が `soc_change` 変わるとき、極板1枚が出し入れする硫酸の量。
///
/// 単位は「比重 − 1」×マス数。放電（`soc_change` が負）なら負になる。
/// 2枚で半分ずつ。全体の平均がいつも [`mean_acid`] と合うように決める。
///
/// [`mean_acid`] は直線なので、0からの差をとれば「変化1あたりの傾き×変化」になる。
/// それをマスの数だけ集めると、電解液の全体で増減すべき量が出る。
pub fn plate_supply(shape: Shape, soc_change: f64) -> f64 {
    (mean_acid(soc_change) - mean_acid(0.0)) * shape.cells() as f64 / 2.0
}

/// 極板の上の1か所。
///
/// `repr(C)` は「書いた順のとおりにメモリへ並べる」という約束。付けないとRustは並べ方を
/// 自由に決めてよい。この配列はそのままGPUへ送り、`grid.wgsl` の `Spot` として読むので、
/// 並びが決まっていないと困る。1か所は4バイトの小数が2つで8バイト。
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
    /// 計算の途中の「比重 − 1」。`acid` と同じ大きさ。
    next: Vec<f32>,
    /// マスの左下の角での、液の回る強さ ψ。正なら左が沈んで右が上がる向き。
    /// 刻みをまたいで残しておき、次の刻みの出発点に使う。
    spin: Vec<f32>,
    /// 段（同じ y と z の、x方向の1列）ごとの、液を動かす強さ。
    push: Vec<f32>,
}

impl Volume {
    /// 均一な電解液から始める。極板はどこも健康で、液は止まっている。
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
    ///
    /// GPU版では `app/src/volume/engine.ts` の `STEP` が同じ順番を決めている。
    pub fn step(&mut self, supply: f32, rates: &Rates) {
        self.react(supply);
        self.diffuse(rates);
        self.swirl(rates);
        self.flow();
    }

    /// 極板の表面で硫酸を出し入れする（`react.wgsl`）。
    ///
    /// 決まった量を、働きの強い所ほど多くなるように配る。場所ごとの取り分は
    /// `supply × (その場所の重み ÷ 重みの合計)`。合計で割るので、どこが弱っても
    /// 全体で出し入れする量は変わらず、残りの場所に電流が集まる。
    ///
    /// 重みは次の3つの積。
    ///
    /// - `reach`: 耳からの近さ（電流の届きやすさ）
    /// - `alive`: 健康か、塗って弱らせた所か
    /// - `fuel`: 放電で使う硫酸の濃さ
    pub fn react(&mut self, supply: f32) {
        let s = self.shape;
        // 負極は x = 0、正極は x = nx−1 のマスにふれている
        for (side, x) in [(0, 0), (1, s.nx - 1)] {
            // 重みを先に全部求めておく。配りながら求めると、合計が途中で変わってしまう
            let mut weights = vec![0.0; s.ny * s.nz];
            for z in 0..s.nz {
                for y in 0..s.ny {
                    let spot = self.plate[s.plate_index(side, y, z)];
                    // 充電では硫酸が足りなくなることがないので、濃さは関係しない
                    let fuel = if supply < 0.0 { self.acid[s.index(x, y, z)] } else { 1.0 };
                    weights[z * s.ny + y] = spot.reach * spot.alive * fuel;
                }
            }
            // 1刻みで使えるのは、表面にある硫酸の半分まで。足りなければ電流を出しきれない。
            // 放電では share が負で、減る割合は share × reach × alive（後ろの2つは1以下）。
            // share を −0.5 で止めれば、どのマスも元の半分より下にはならない
            let share = (supply / weights.iter().sum::<f32>()).max(-0.5);
            for z in 0..s.nz {
                for y in 0..s.ny {
                    self.acid[s.index(x, y, z)] += share * weights[z * s.ny + y];
                }
            }
        }
    }

    /// となりのマスと混ざる（`diffuse.wgsl`）。`acid` を読んで `next` に書く。
    ///
    /// 拡散の式 `∂c/∂t = D·∇²c` を、となりとの差に置きかえたもの。1つの向きについて
    /// `(左 − 自分) + (右 − 自分) = 左 + 右 − 2·自分` が、差し引きで流れこむ量になる。
    /// あるマスが受け取った量は、となりがちょうど失うので、全体の量は変わらない。
    pub fn diffuse(&mut self, r: &Rates) {
        let s = self.shape;
        let c = &self.acid;
        for z in 0..s.nz {
            for y in 0..s.ny {
                for x in 0..s.nx {
                    let here = c[s.index(x, y, z)];
                    // 端では自分自身をとなりとみなす（外との出入りなし）。差が0になるので、
                    // 壁を通る量も0になる。saturating_sub(1) は、0から1を引いても0で止まる引き算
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
    ///
    /// ファイルの冒頭の式をマス目に置きかえると、角ごとに次の釣り合いになる。
    ///
    /// 左辺の左右下上は、となりの角の ψ。
    ///
    /// ```text
    ///  (左 + 右 + 下 + 上) − 4ψ
    ///      = push × (右の濃さ − 左の濃さ)
    /// ```
    ///
    /// これを ψ について解いたものが、最後の `(around + push·(left − right)) / 4`。
    /// まわりの角もまだ正しくないので、1回では合わない。何度もくり返すと正しい値に近づく。
    /// ここでは前の刻みの値から始められるので、くり返しは1回で済ませている。
    ///
    /// 角を市松模様に塗り分けて、片方の色を全部直してから、もう片方を直す。となりの角は
    /// かならず違う色なので、同じ色の中ではどの順に計算しても答えが同じになる。
    /// CPUの1つずつの計算と、GPUの一斉の計算で、同じ答えを出すための工夫。
    pub fn swirl(&mut self, r: &Rates) {
        let s = self.shape;
        // 段ごとに、液がいちばん速い所でも MAX_FLOW に収まる強さを決める。
        // 上下に変化がなければ、沈む速さは push ×（濃さ − 段の平均）になるので、
        // 平均からいちばん離れたマスで割れば上限が分かる
        for z in 0..s.nz {
            for y in 0..s.ny {
                let row = &self.next[s.index(0, y, z)..][..s.nx];
                let mean = row.iter().sum::<f32>() / s.nx as f32;
                // 1e-6 から始めるのは、段の中が均一なときに0で割らないため
                let widest = row.iter().fold(1e-6, |m: f32, c| m.max((c - mean).abs()));
                self.push[z * s.ny + y] = r.sink.min(MAX_FLOW / widest);
            }
        }
        for color in 0..2 {
            for z in 0..s.nz {
                // 0番目の角は壁の上にあり、いつも0。だから1から始める
                for y in 1..s.ny {
                    for x in (1..s.nx).filter(|x| (x + y) % 2 == color) {
                        let around = self.spin_at(x - 1, y, z) + self.spin_at(x + 1, y, z)
                            + self.spin_at(x, y - 1, z) + self.spin_at(x, y + 1, z);
                        // この角にふれている4つのマス。左の2つと右の2つの平均を比べる
                        let c = |x, y| self.next[s.index(x, y, z)];
                        let left = (c(x - 1, y - 1) + c(x - 1, y)) / 2.0;
                        let right = (c(x, y - 1) + c(x, y)) / 2.0;
                        // 角は下の段と上の段のさかいにあるので、きびしいほうの上限に合わせる
                        let push = self.push[z * s.ny + y - 1].min(self.push[z * s.ny + y]);
                        self.spin[s.index(x, y, z)] = (around + push * (left - right)) / 4.0;
                    }
                }
            }
        }
    }

    /// 流れに乗って硫酸が動く（`flow.wgsl`）。`next` を読んで `acid` に書く。
    ///
    /// マスの4つの面について、通る液の量に濃さを掛けて足し引きする。面を通る量は、
    /// となりのマスから見ても同じ式の同じ値になるので、硫酸はどこかで消えたり増えたりしない。
    pub fn flow(&mut self) {
        let s = self.shape;
        // さかいを通る硫酸は、流れてくる側の濃さで決まる（風上差分）。両側の平均を使うと
        // 正確に見えるが、濃さが急に変わる所で元の範囲をはみ出した値が出てしまう。
        // v が正なら from から to へ、負なら to から from へ流れている
        let carried = |v: f32, from: f32, to: f32| v * if v > 0.0 { from } else { to };
        for z in 0..s.nz {
            for y in 0..s.ny {
                for x in 0..s.nx {
                    let c = |x, y| self.next[s.index(x, y, z)];
                    // このマスの4つの角（南西、南東、北西、北東。北が上）
                    let (sw, se) = (self.spin_at(x, y, z), self.spin_at(x + 1, y, z));
                    let (nw, ne) = (self.spin_at(x, y + 1, z), self.spin_at(x + 1, y + 1, z));
                    let here = c(x, y);
                    // 差し引きで出ていく硫酸。壁の面は通らないので、となりがあるときだけ数える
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
    ///
    /// 壁に沿って ψ が変わらなければ、壁を通る量（角どうしの差）は0になる。
    /// 角はマスより1つ多いので、x = nx と y = ny も聞かれる。配列にはないが、壁なので0。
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
///
/// `exp(−lug_bias × 耳からの距離)`。距離は極板の高さを1とした長さなので、
/// `lug_bias = 1` なら、高さと同じだけ離れた所で約0.37倍になる。
fn reach(s: Shape, side: usize, y: usize, z: usize, lug_bias: f32) -> f32 {
    let lug_z = [0.2, 0.8][side] * (WIDTH_M / HEIGHT_M) as f32;
    let (dy, dz) = (1.0 - height_at(s, y), width_at(s, z) - lug_z);
    (-lug_bias * (dy * dy + dz * dz).sqrt()).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Shape = Shape { nx: 12, ny: 24, nz: 14 };

    // どのテストも「正解の数値」とは比べていない。実測値がないモデルなので、
    // 量が保たれる、水を下回らない、向きが合う、といった守るべき性質を確かめる

    /// 残量も一緒に進める。GPU版ではTypeScript側（`simulation.ts`）がこの役をする。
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

    /// 高さ `y`、幅 `z` の段（x方向の1列）の平均。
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
        // 値は「比重 − 1」と比重で違うが、差をとるので1は消える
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
        // 15分ごとに、全部のマスを調べる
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
