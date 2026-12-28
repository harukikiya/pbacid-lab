//! 極板と極板のあいだの硫酸: 解く式と、マスに分けて解く普通の解き方。
//!
//! ## 何を計算するか
//!
//! 負極の真ん中から正極の真ん中までを、1本の線とみなす。長さは約3.7mm。
//!
//! ```text
//!    負極（半分）    セパレーター      正極（半分）
//!  |--- 0.9mm ---|---- 1.5mm ----|--- 1.25mm ---|
//!    硫酸を22%       使わない        硫酸を78%
//!    使う                            使う
//! ```
//!
//! 放電すると、極板の中の硫酸が先に減る。とくに正極は、すき間が狭いのに使う量が多い。
//! 薄くなった所へ、セパレーターから硫酸が広がって（拡散して）くる。広がる速さを表すのが
//! 拡散係数 `D` (m²/s) で、[`super`] で当てたいのはこの値。
//!
//! ## 元の式
//!
//! すき間の割合を `ε`、濃さを `c`、負極の真ん中からの距離を `x` とすると、
//!
//! ```text
//! ε ∂c/∂t = ∂/∂x ( D ε^1.5 ∂c/∂x ) − （その場で使う量）
//! ```
//!
//! 左辺は「その場の硫酸の増え方」。硫酸の入る場所が `ε` しかないので、`ε` を掛ける。右辺の
//! 1つ目は「となりから入る量」。細かい穴の中は曲がりくねっていて進みにくいので、`D` が
//! `ε^1.5` 倍に落ちるとみなす（ブルッゲマンの式とよばれる目安）。
//!
//! ## 3つの置きかえ
//!
//! 同じ式を、解きやすく、比べやすい形に直す。
//!
//! **1. 濃さの代わりに「何Ah分減ったか」で測る。** 電池全体から `q` Ah取り出して、どこも同じだけ
//! 薄まったなら、どこでも `q`。ある場所が平均より余計に減っていれば、その差が**偏り**。
//! こうすると、硫酸の総量や極板の面積を知らなくても電圧に直せる。1Ahあたり何V下がるかは、
//! 休ませた電圧の実測から分かるため（[`super::rest`]）。
//!
//! **2. 距離 `x` の代わりに、進みにくさで測った目盛り `z` を使う。** `dz = dx / ε^1.5` とし、
//! 両端が0と1になるように割る。`x` のままだと、`ε` が変わる境目で濃さの傾きが折れる。
//! `z` なら傾きはなめらかにつながる。ニューラルネットはなめらかな関数なので、折れない形に
//! しておくと学習が楽になる。
//!
//! **3. 時間 `t` の代わりに、時計 `s = κt` を使う。** `κ = D/(E·Z)` で、`E = Σ ε·長さ`、
//! `Z = Σ 長さ/ε^1.5`。`D` が2倍なら時計が2倍速く進む。こうすると、式から `D` が消える。
//!
//! 1Aを流し続けたときの偏りを `G(z, s) / (3600κ)` (Ah) と書くと、残る式はこれだけになる。
//!
//! ```text
//! φ ∂G/∂s = ∂²G/∂z² + (f − φ)        両端で ∂G/∂z = 0、始めは G = 0
//! ```
//!
//! | 記号 | 意味 |
//! |---|---|
//! | `φ(z)` | 硫酸を持っている量の割合。`z` で0から1まで足すと1 |
//! | `f(z)` | 硫酸を使う量の割合。これも足すと1 |
//! | `f − φ` | 使う割合と、持っている割合の差。偏りはここから生まれる |
//! | 3600 | AsをAhに直す |
//!
//! `f − φ` は足すと0なので、`φG` の合計もずっと0。平均からのずれなのだから、そうなるはず。
//!
//! この形の利点は、**`G` を1回求めれば、どの `D` にも使える**こと。`D` が変わっても、時計の
//! 速さと全体の倍率が変わるだけだから。
//!
//! ## 流して止めた電流は、引き算で作る
//!
//! この式は1次式なので、答えを足し引きできる。`t1` 秒だけ流して止めるのは、「流し続ける」から
//! 「`t1` 秒後に流し始めて、流し続ける」を引いたものと同じ（[`Clock::pulse`]）。
//!
//! ここから大事なことが1つ言える。**拡散なら、流し始めに落ち着くのと、止めたあとに戻るのは、
//! 同じ形になる。** どちらも同じ `G` でできているから。実測がそうなっていなければ、原因は
//! 拡散ではない（[`super::rest::mirror`] で使う）。
//!
//! ## 寸法の出典と、ほかの省略
//!
//! 実測と同じ電池（BBOXX 17Ah）を式にした論文の値を使う。V. Sulzer ほか, J. Electrochem. Soc.
//! 166, A2363 (2019) の付録の表A.1。<https://arxiv.org/abs/1902.01771>
//!
//! - 硫酸を使う割合は、電子1個につき負極 `0.72 − 1/2`、正極 `3/2 − 0.72`。0.72は、電流のうち
//!   水素イオンが運ぶ割合（続編 <https://arxiv.org/abs/1902.01774> の値）。
//! - 極板の中では、どこでも同じ速さで反応が進むとみなす。高さと幅の向きの偏りは入れない。
//! - 放電で硫酸鉛がたまり、すき間が狭くなることも入れない。

/// 負極、セパレーター、正極の順に並べた値。
type Layers = [f64; 3];

/// 長さ (m)。極板は、真ん中で折り返すので半分だけ。
pub const LENGTH_M: Layers = [0.9e-3, 1.5e-3, 1.25e-3];
/// すき間の割合。ここに硫酸が入る。
pub const POROSITY: Layers = [0.53, 0.92, 0.57];
/// 硫酸を使う量の割合。
pub const CONSUMED: Layers = [0.22, 0.0, 0.78];

/// 自由な液の中での硫酸の拡散係数 (m²/s)。文献の式 `(1.75 + 0.26c)·10⁻⁹` で、`c` は濃さ (mol/L)。
///
/// 出典は寸法と同じ論文の表A.2（元は Gu ほか 1997）。満充電の5.6mol/Lで3.2e-9、水に近いほど
/// 小さくなり1.75e-9。穴の中で進みにくくなる分（`ε^1.5`）は、式の側に入っている。
pub fn literature_d(mol_per_l: f64) -> f64 { (1.75 + 0.26 * mol_per_l) * 1e-9 }

/// `E·Z` (m²)。拡散係数 `D` をこれで割ると、時計の速さ `κ` (1/s) になる。
pub fn scale_m2() -> f64 {
    let hold: f64 = (0..3).map(|i| POROSITY[i] * LENGTH_M[i]).sum();
    hold * hardness().iter().sum::<f64>()
}

/// 層ごとの進みにくさ `長さ / ε^1.5` (m)。
fn hardness() -> Layers { std::array::from_fn(|i| LENGTH_M[i] / POROSITY[i].powf(1.5)) }

/// `z` の目盛りでの、3つの層の幅。足すと1。
fn widths() -> Layers {
    let h = hardness();
    h.map(|x| x / h.iter().sum::<f64>())
}

/// `z` の目盛りでの、負極とセパレーターの境目と、セパレーターと正極の境目。
pub fn borders() -> [f64; 2] {
    let w = widths();
    [w[0], w[0] + w[1]]
}

/// `z` の目盛りを、負極の真ん中からの距離 (mm) に戻す。図の横軸に使う。
pub fn millimeters(z: f64) -> f64 {
    let (mut left, mut mm) = (0.0, 0.0);
    for i in 0..3 {
        let part = ((z - left) / widths()[i]).clamp(0.0, 1.0);
        mm += part * LENGTH_M[i] * 1e3;
        left += widths()[i];
    }
    mm
}

/// その場所の `φ`（持っている割合）と `f`（使う割合）。
pub fn hold_and_use(z: f64) -> (f64, f64) {
    let i = borders().iter().filter(|b| z >= **b).count();
    let hold: f64 = (0..3).map(|k| POROSITY[k] * LENGTH_M[k]).sum();
    // 層ごとの割合を層の幅で割って、「z の1目盛りあたり」にする
    (POROSITY[i] * LENGTH_M[i] / hold / widths()[i], CONSUMED[i] / widths()[i])
}

/// 層の中を4か所で代表させるときの、場所（0〜1）と重み。ガウス求積といい、7次式まで正確に
/// 平均できる。
const FOUR_POINTS: [(f64, f64); 4] = [
    (0.069_431_844, 0.173_927_423),
    (0.330_009_478, 0.326_072_577),
    (0.669_990_522, 0.326_072_577),
    (0.930_568_156, 0.173_927_423),
];

/// 電圧に効く偏りを測る場所と重み。
///
/// セルの電圧は、正極の電位から負極の電位を引いたもの。それぞれ、自分のまわりの硫酸の濃さで
/// 決まる。濃さが変わったときの効き方は両極でほぼ同じ（同じ論文の電位の式で、1〜5.6mol/Lなら
/// 正極が50〜56%）なので、**両極の平均を半分ずつ**足す。
pub fn plate_points() -> [(f64, f64); 8] {
    let [a, b] = borders();
    std::array::from_fn(|i| {
        let (at, weight) = FOUR_POINTS[i % 4];
        if i < 4 { (a * at, weight / 2.0) } else { (b + (1.0 - b) * at, weight / 2.0) }
    })
}

/// 全体の合計 `∫φG dz` を求める場所と重み。`φ` は重みに入れてある。
pub fn everywhere() -> [(f64, f64); 12] {
    let [a, b] = borders();
    std::array::from_fn(|i| {
        let (left, right) = [(0.0, a), (a, b), (b, 1.0)][i / 4];
        let (at, weight) = FOUR_POINTS[i % 4];
        let z = left + (right - left) * at;
        (z, weight * (right - left) * hold_and_use(z).0)
    })
}

// ---------------------------------------------------------------- 時計

/// 拡散係数から決まる、時計の速さ。無次元の `G` を、秒とAhに直す。
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// 時計の速さ `κ` (1/s)。
    pub per_s: f64,
}

impl Clock {
    /// 拡散係数 `d` (m²/s) のときの時計。
    pub fn new(d: f64) -> Self { Self { per_s: d / scale_m2() } }

    /// 1Aを流し続けて `t_s` 秒後の、電圧に効く偏り (Ah)。流し始める前は0。
    ///
    /// `plate` は、時計の値 `s` を渡すと、両極で平均した `G` を返す関数。マスで解いた表でも、
    /// 学習したネットでもよい。
    pub fn step(&self, plate: impl Fn(f64) -> f64, t_s: f64) -> f64 {
        if t_s <= 0.0 { 0.0 } else { plate(self.per_s * t_s) / (3600.0 * self.per_s) }
    }

    /// 1Aを `on_s` 秒流して止めたときの、流し始めから `t_s` 秒後の偏り (Ah)。
    pub fn pulse(&self, plate: impl Fn(f64) -> f64, on_s: f64, t_s: f64) -> f64 {
        self.step(&plate, t_s) - self.step(&plate, t_s - on_s)
    }
}

// ---------------------------------------------------------------- 普通の解き方

/// マスに分けて解いた `G` の表。横は時計 `s`。**PINNの答え合わせに使う正解。**
///
/// PINNと同じ式を、別の方法で解いたもの。PINNには見せない。正解と呼べるのは、マスと刻みを
/// 十分に細かくしてあるから。さらにマスを8倍、時計の刻みを10倍細かくしても、値は最大値の
/// 0.1%ほどしか変わらない（テスト `finer_cells_change_almost_nothing`）。
///
/// 普通の合わせ方（[`super::search`]）でも、この表を使う。
#[derive(Debug, Clone)]
pub struct Table {
    clock: Vec<f64>,
    /// 両極で平均した `G`。電圧に効く。
    plate: Vec<f64>,
    /// セパレーターの真ん中の `G`。電圧には効かないが、比重を測れば直接見える。
    middle: Vec<f64>,
    /// 最後まで進めたときの、マスごとの `(z, G)`。
    pub last: Vec<(f64, f64)>,
}

/// ここまで解けば、偏りは落ち着いて動かなくなる。
pub const SETTLED: f64 = 4.0;
/// 1マスの幅の上限。層ごとに、これより細かい等分にする。
const CELL: f64 = 1.0 / 80.0;
/// 時計の1歩。進んだ分に対する割合と、始めのいちばん小さい歩幅。
const STRIDE: (f64, f64) = (0.02, 1e-5);

impl Table {
    /// 時計が `until` になるまで解く。
    ///
    /// `z` をマスに分け、時計を少しずつ進める。1歩ぶんは、今と次の**平均**の流れで進める
    /// （クランク・ニコルソン法）。次の値は右辺にも出てくるので、連立方程式になる。
    ///
    /// ```text
    /// φ·幅/Δs·(次 − 今) = ½(今の流れ込み + 次の流れ込み) + (f − φ)·幅
    /// ```
    ///
    /// つながっているのは、となりのマスどうしだけ。だから、左から順に文字を1つずつ消し、
    /// 右から順に答えを出せば（トーマス法）、マスの数に比例する手間で解ける。
    /// [`crate::diffusion`] の陽解法と違い、刻みを大きくしても発散しない。
    pub fn solve(until: f64) -> Self { Self::solve_with(until, CELL, STRIDE) }

    /// [`Table::solve`] の、マスの幅と時計の歩幅を選べる版。
    fn solve_with(until: f64, cell: f64, stride: (f64, f64)) -> Self {
        // マスの境目を、層の境目にちょうど合わせる
        let width: Vec<f64> = widths()
            .iter()
            .flat_map(|w| {
                let n = (w / cell).ceil() as usize;
                std::iter::repeat_n(w / n as f64, n)
            })
            .collect();
        let n = width.len();
        let mut right_edge = 0.0;
        let center: Vec<f64> = width.iter().map(|w| { right_edge += w; right_edge - w / 2.0 }).collect();
        let hold: Vec<f64> = (0..n).map(|i| hold_and_use(center[i]).0 * width[i]).collect();
        let source: Vec<f64> = (0..n).map(|i| hold_and_use(center[i]).1 * width[i] - hold[i]).collect();
        // となりとのつながりの強さ。中心どうしが近いほど強い。両端の外とはつながらない
        let mut link = vec![0.0; n + 1];
        for i in 1..n { link[i] = 1.0 / (center[i] - center[i - 1]); }
        // 両極の平均をとる重み。極板ごとの平均を、半分ずつ
        let [a, b] = borders();
        let weight: Vec<f64> = (0..n)
            .map(|i| if center[i] < a { width[i] / a / 2.0 }
                else if center[i] > b { width[i] / (1.0 - b) / 2.0 }
                else { 0.0 })
            .collect();

        let middle_cell = center.iter().position(|z| *z >= (a + b) / 2.0).unwrap();

        let mut g = vec![0.0; n];
        let mut s = 0.0;
        let (mut clock, mut plate, mut middle) = (vec![0.0], vec![0.0], vec![0.0]);
        while s < until {
            // 始めは細かく、あとは進んだ分に比例させる。変化が遅くなるのに合わせて広げる
            let ds = (stride.0 * s).max(stride.1).min(until - s);
            let mut next = vec![0.0; n];
            let mut upper = vec![0.0; n];
            for i in 0..n {
                let (l, r) = (0.5 * link[i], 0.5 * link[i + 1]);
                let inflow = if i > 0 { l * (g[i - 1] - g[i]) } else { 0.0 }
                    + if i + 1 < n { r * (g[i + 1] - g[i]) } else { 0.0 };
                let known = hold[i] / ds * g[i] + inflow + source[i];
                // 左どなりの式は「next[i−1] = (数) + upper[i−1]·next[i]」に直してある。代入して消す
                let (left_known, left_upper) = if i > 0 { (next[i - 1], upper[i - 1]) } else { (0.0, 0.0) };
                let pivot = hold[i] / ds + l + r - l * left_upper;
                upper[i] = r / pivot;
                next[i] = (known + l * left_known) / pivot;
            }
            for i in (0..n - 1).rev() { next[i] += upper[i] * next[i + 1]; }
            g = next;
            s += ds;
            clock.push(s);
            plate.push(g.iter().zip(&weight).map(|(g, w)| g * w).sum());
            middle.push(g[middle_cell]);
        }
        Self { clock, plate, middle, last: center.into_iter().zip(g).collect() }
    }

    /// 時計が `s` のときの、両極で平均した `G`。
    pub fn at(&self, s: f64) -> f64 { self.read(&self.plate, s) }

    /// 時計が `s` のときの、セパレーターの真ん中の `G`。
    pub fn at_middle(&self, s: f64) -> f64 { self.read(&self.middle, s) }

    /// 最後まで進めたときの、場所 `z` の `G`。マスの中心の間は直線でつなぐ。
    pub fn last_at(&self, z: f64) -> f64 {
        let i = self.last.partition_point(|p| p.0 < z).clamp(1, self.last.len() - 1);
        let ((z0, g0), (z1, g1)) = (self.last[i - 1], self.last[i]);
        g0 + (g1 - g0) * ((z - z0) / (z1 - z0)).clamp(0.0, 1.0)
    }

    /// 表を読む。間は直線でつなぐ。表より先は最後の値。
    fn read(&self, column: &[f64], s: f64) -> f64 {
        let i = self.clock.partition_point(|x| *x < s).clamp(1, self.clock.len() - 1);
        let part = (s - self.clock[i - 1]) / (self.clock[i] - self.clock[i - 1]);
        column[i - 1] + (column[i] - column[i - 1]) * part.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_add_up_to_one() {
        let sum = |f: &dyn Fn(f64) -> f64| (0..100_000).map(|i| f((i as f64 + 0.5) / 1e5)).sum::<f64>() / 1e5;
        assert!((sum(&|z| hold_and_use(z).0) - 1.0).abs() < 1e-4);
        assert!((sum(&|z| hold_and_use(z).1) - 1.0).abs() < 1e-4);
        assert!((plate_points().iter().map(|p| p.1).sum::<f64>() - 1.0).abs() < 1e-8);
        assert!((everywhere().iter().map(|p| p.1).sum::<f64>() - 1.0).abs() < 1e-8);
        let at = |z: f64| millimeters(z);
        assert!(at(0.0) == 0.0 && (at(borders()[1]) - 2.4).abs() < 1e-9 && (at(1.0) - 3.65).abs() < 1e-9);
    }

    #[test]
    fn shortage_and_excess_cancel() {
        // 平均からのずれなので、持っている量の重みをつけて足すと0。正極は余計に減り、
        // 真ん中は余っている
        let t = Table::solve(0.3);
        let width = |i: usize| {
            let left = if i == 0 { 0.0 } else { (t.last[i - 1].0 + t.last[i].0) / 2.0 };
            let right = if i + 1 == t.last.len() { 1.0 } else { (t.last[i].0 + t.last[i + 1].0) / 2.0 };
            right - left
        };
        let sum: f64 = (0..t.last.len()).map(|i| hold_and_use(t.last[i].0).0 * t.last[i].1 * width(i)).sum();
        assert!(sum.abs() < 2e-4, "{sum}");
        assert!(t.last_at(1.0) > 0.0 && t.last_at(0.45) < 0.0);
    }

    #[test]
    fn settles_to_the_answer_written_by_hand() {
        // 落ち着いたら ∂G/∂s = 0 なので、G'' = φ − f。層ごとに定数だから、2回足せば答えになる。
        // 曲がり方が合っているかを、正極の中で確かめる
        let t = Table::solve(SETTLED);
        let inside: Vec<(f64, f64)> = t.last.iter().copied().filter(|p| p.0 > borders()[1]).collect();
        let (p, q, r) = (inside[3], inside[4], inside[5]);
        let bend = (p.1 - 2.0 * q.1 + r.1) / (q.0 - p.0).powi(2);
        let (phi, f) = hold_and_use(q.0);
        assert!((bend - (phi - f)).abs() < 1e-3, "{bend} {}", phi - f);
    }

    #[test]
    fn finer_cells_change_almost_nothing() {
        // 1分、5分、1時間にあたる時計（文献の拡散係数のとき）で、5か所を比べる
        for s in [0.0094, 0.047, 0.57] {
            let usual = Table::solve(s);
            let fine = Table::solve_with(s, CELL / 8.0, (STRIDE.0 / 10.0, STRIDE.1 / 10.0));
            let largest = fine.last.iter().map(|p| p.1.abs()).fold(0.0, f64::max);
            for z in [0.0, 0.2, 0.45, 0.7, 1.0] {
                let change = (usual.last_at(z) - fine.last_at(z)).abs() / largest;
                assert!(change < 0.003, "s={s} z={z}: {change}");
            }
        }
    }

    #[test]
    fn early_growth_is_the_shortage_itself() {
        // 広がる前は、その場の差し引きがそのままたまる。G ≈ s·(f − φ)/φ
        let t = Table::solve(1e-4);
        let (z, g) = t.last[t.last.len() - 1];
        let (phi, f) = hold_and_use(z);
        assert!((g / (1e-4 * (f - phi) / phi) - 1.0).abs() < 0.01);
    }

    #[test]
    fn faster_diffusion_leaves_less_unevenness() {
        let t = Table::solve(SETTLED);
        let after_an_hour = |d: f64| Clock::new(d).step(|s| t.at(s), 3600.0);
        assert!(after_an_hour(1e-10) > 5.0 * after_an_hour(1e-9));
        assert!((literature_d(5.6) - 3.2e-9).abs() < 0.05e-9);
    }

    #[test]
    fn stopping_mirrors_starting_once_settled() {
        // 十分長く流してから止めると、戻り方は、流し始めの落ち着き方と同じ
        let t = Table::solve(SETTLED);
        let clock = Clock::new(literature_d(4.0));
        let (hour, plate) = (3600.0, |s: f64| t.at(s));
        for after in [30.0, 120.0, 600.0] {
            let starting = clock.step(plate, hour) - clock.step(plate, after);
            let stopping = clock.pulse(plate, hour, hour + after);
            assert!((starting - stopping).abs() < 0.01 * clock.step(plate, hour));
        }
    }
}
