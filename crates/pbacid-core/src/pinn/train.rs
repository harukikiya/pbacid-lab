//! PINNの学習: 「式を守れ」と「実測に合え」を、1つのネットに同時に覚えさせる。
//!
//! ## PINNとは
//!
//! 普通のニューラルネットは、たくさんの正解を見せて覚えさせる。PINN（Physics-Informed Neural
//! Network）は、正解の代わりに**物理の式**を使う。ネットの答えを式に代入し、左辺と右辺の差が
//! 0に近づくように重みを直す。式は好きな場所と時間で何度でも確かめられるので、測ったデータが
//! 少なくても学習できる。
//!
//! 式の中に分からない数（ここでは拡散係数 `D`）があれば、それも重みの仲間に入れて、一緒に
//! 動かす。学習が終わったときの `D` が、当てた値になる。これを逆問題という。
//!
//! ## 小さくしたいずれは3つ
//!
//! | ずれ | 中身 | 確かめる所 |
//! |---|---|---|
//! | 式 | `φ ∂G/∂s − ∂²G/∂z² − (f − φ)` | 400か所の `(z, s)` |
//! | 合計 | `∫φG dz`（0のはず） | 20の時計 |
//! | 実測 | 計算した偏りと、測った偏りの差 | 実測の時刻すべて |
//!
//! 3つの二乗を足したものを小さくする。「合計」は式から自然に出る性質なので、なくてもよい
//! はずだが、式のずれがわずかに残ると、それが時間とともにたまって `G` 全体がじわじわずれる。
//! 直接見張ると、`D` の当たり方が安定した。
//!
//! ## 必ず守れることは、形で守らせる
//!
//! 始めの値と両端の条件は、ずれとして罰を与えるのではなく、**どんな重みでも成り立つ形**にした。
//!
//! - 始めは0: `G = (時計が0なら0になる数) × ネット` とする（`growth`）。
//! - 両端で傾き0: `z` をそのまま入れず、両端で傾きが0になる関数に直してから入れる
//!   （[`inputs`]）。中の関数の傾きが0なら、外側が何であっても全体の傾きは0になる。
//!
//! 罰の数が減るので、罰どうしの重みの調整も減る。
//!
//! ## 式から `D` を消しておく
//!
//! `D` を式の中に残したまま学習させると、`D` を動かすたびにネット全体を作り直すことになり、
//! 答えの手前で何十歩も足踏みした。時計 `s = κt` で書けば（[`super::gap`]）、式に `D` は
//! 出てこない。`D` は、実測の時刻を時計に直す所にだけ現れる。
//!
//! ## 二段で学習する
//!
//! 1. まず式と合計だけを覚えさせる（[`Pinn::step`] に実測を渡さない）。
//! 2. 次に実測を見せて、`D` を動かす。
//!
//! 始めから全部を見せると、まだ形になっていないネットに合わせて `D` が遠くへ動き、戻れなくなる
//! ことがあった。
//!
//! ## 重みの直し方
//!
//! レーベンバーグ・マルカート法を使う。ずれを重みの1次式とみなして、いちばん小さくなる所へ
//! 一気に動く方法で、最小二乗の親戚。1歩ごとに370元の連立方程式を解くので、重みが何万も
//! あるネットには使えないが、この大きさなら100歩ほどで済む。

use super::gap::{self, Clock};
use super::net::{Jet, Net, Trace, INPUTS, WEIGHTS};
use super::rest::{Recovery, ON_S};

/// 動かす数の総数。ネットの重みと、最後の1つが `ln D`。
const KNOBS: usize = WEIGHTS + 1;
/// 式を確かめる点の数。
const EQUATION_POINTS: usize = 400;
/// 合計を確かめる時計の数。
const BALANCE_POINTS: usize = 20;
/// 合計のずれにかける重み。`G` は0.1くらいの数なので、式のずれ（1くらい）とそろえる。
const BALANCE_WEIGHT: f64 = 10.0;
/// 実測のずれにかける重み。式より軽くして、「式を曲げて実測に合わせる」のを防ぐ。
const DATA_WEIGHT: f64 = 0.1;
/// 時計の目盛りを、この値より小さい所では等間隔、大きい所では対数にする。
const EARLY: f64 = 2e-3;

/// 時計 `s` を、0から1までの目盛りに直す。始めの速い変化も、あとの遅い変化も、同じくらいの
/// 幅に見えるようにする。
fn dial(s: f64) -> f64 { (1.0 + s / EARLY).ln() / (1.0 + gap::SETTLED / EARLY).ln() }

/// [`dial`] の逆。
fn undial(d: f64) -> f64 { EARLY * ((d * (1.0 + gap::SETTLED / EARLY).ln()).exp() - 1.0) }

/// 場所 `z` と時計 `s` を、ネットに入れる4つの数に直す。それぞれ、微分もつけて返す。
///
/// 1. `cos(πz)`。両端で傾きが0。`z` と1対1なので、これだけで場所が分かる。
/// 2. 3. 層の境目で**曲がり方だけ**が変わる関数。式の `φ` と `f` は境目で急に変わるので、
///    `G` の2回微分も境目で飛ぶ。なめらかなネットには飛びが作れないため、飛びのある材料を
///    先に渡しておく。
/// 4. 時計の目盛り `dial` を、−1から1にしたもの。
pub fn inputs(z: f64, s: f64) -> [Jet; INPUTS] {
    let pi = std::f64::consts::PI;
    let (sin, cos) = (pi * z).sin_cos();
    // ½(z−b)² を境目 b の先だけに置くと、2回微分が0から1へ飛ぶ。右端の傾き (1−b) が残るので、
    // ½(1−b)z² を引いて0にする。8倍は、大きさをほかの入力とそろえるため
    let bend = |b: f64| {
        let past = (z - b).max(0.0);
        let jump = if z > b { 1.0 } else { 0.0 };
        [
            4.0 * (past * past - (1.0 - b) * z * z),
            8.0 * (past - (1.0 - b) * z),
            8.0 * (jump - (1.0 - b)),
            0.0,
        ]
    };
    let [a, b] = gap::borders();
    let slope = 1.0 / (EARLY + s) / (1.0 + gap::SETTLED / EARLY).ln();
    [
        [cos, -pi * sin, -pi * pi * cos, 0.0],
        bend(a),
        bend(b),
        [2.0 * dial(s) - 1.0, 0.0, 0.0, 2.0 * slope],
    ]
}

/// ネットの答えに掛ける数と、その `s` での微分。
///
/// 始めは `s` そのもので、大きくなると0.05で頭打ちになる。`G` も、始めは時計に比例して増え、
/// やがて0.1ほどで落ち着く。先に掛けておけば、ネットの受け持ちは1くらいの大きさの、
/// ゆるやかな形で済む。
fn growth(s: f64) -> (f64, f64) {
    let q = 1.0 + s / 0.05;
    (s / q, 1.0 / (q * q))
}

/// いまのずれの大きさ。どれも二乗平均の平方根。
#[derive(Debug, Clone, Copy, Default)]
pub struct Misfit {
    /// 式のずれ。元の式の右辺 `f − φ` は1くらいなので、0.01なら1%のずれ。
    pub equation: f64,
    /// 合計 `∫φG dz` のずれ。
    pub balance: f64,
    /// 実測とのずれ。実測の曲線の大きさを1とした割合。
    pub data: f64,
}

/// 学習中のPINN。
#[derive(Debug, Clone)]
pub struct Pinn {
    /// `G` を表すネット。
    pub net: Net,
    /// 拡散係数の対数。対数にすると、`D` は必ず正になり、桁違いの値へも同じ歩幅で動ける。
    ln_d: f64,
    /// 歩幅の慎重さ。大きいほど小さく動く。
    caution: f64,
}

impl Pinn {
    /// 乱数の種 `seed` と、`D` の始めの見当 (m²/s) から始める。
    pub fn new(seed: u64, first_guess: f64) -> Self {
        Self { net: Net::new(seed), ln_d: first_guess.ln(), caution: 0.01 }
    }

    /// いまの `D` (m²/s)。
    pub fn d(&self) -> f64 { self.ln_d.exp() }

    /// `D` を決め直す。式は覚えたまま、別の実測で始めるときに使う。
    pub fn guess(&mut self, d: f64) {
        self.ln_d = d.ln();
        self.caution = 0.01;
    }

    /// 場所 `z`、時計 `s` での `G` と微分。
    pub fn shape(&self, z: f64, s: f64) -> Jet { self.look(z, s).0 }

    /// [`Pinn::shape`] に、逆向きに要るものを添えて返す。
    fn look(&self, z: f64, s: f64) -> (Jet, Trace, (f64, f64)) {
        let (n, trace) = self.net.forward(inputs(z, s));
        let (g, slope) = growth(s);
        // 掛け算の微分: (g·n)' = g·n' + g'·n
        ([g * n[0], g * n[1], g * n[2], g * n[3] + slope * n[0]], trace, (g, slope))
    }

    /// 両極で平均した `G`。[`gap::Table::at`] と同じ意味。
    pub fn plate(&self, s: f64) -> f64 {
        gap::plate_points().iter().map(|(z, w)| w * self.shape(*z, s)[0]).sum()
    }

    /// 重みつきの平均 `Σ w·G(z, s)` の、値と `s` での微分。重みでの微分は `k` 倍して `row` に足す。
    fn average(&self, points: &[(f64, f64)], s: f64, k: f64, row: &mut [f64]) -> (f64, f64) {
        let mut sum = (0.0, 0.0);
        for &(z, w) in points {
            let (g, trace, (grow, _)) = self.look(z, s);
            sum.0 += w * g[0];
            sum.1 += w * g[3];
            self.net.backward(&trace, [k * w * grow, 0.0, 0.0, 0.0], &mut row[..WEIGHTS]);
        }
        sum
    }

    /// 3種類のずれを1つずつ計算し、`each(ずれ, 動かす数ごとの微分)` を呼ぶ。
    ///
    /// 全部を二乗して足したものが、小さくしたい量になる。
    fn every_gap(&self, target: Option<&Recovery>, mut each: impl FnMut(f64, &[f64])) -> Misfit {
        let mut row = vec![0.0; KNOBS];
        let mut misfit = Misfit::default();

        // 1. 式
        let k = 1.0 / (EQUATION_POINTS as f64).sqrt();
        for i in 1..=EQUATION_POINTS {
            // まんべんなく散らばる点。黄金比を2次元に広げた数で割った余りを使う（R2列）
            const STEP: f64 = 1.324_717_957_244_746;
            let spread = |step: f64| (0.5 + i as f64 / step).fract();
            let (z, s) = (spread(STEP), undial(spread(STEP * STEP)));
            let (phi, f) = gap::hold_and_use(z);
            let (g, trace, (grow, slope)) = self.look(z, s);
            let gap = phi * g[3] - g[2] - (f - phi);
            row.fill(0.0);
            // ずれを、ネットの答えの4つ組で微分したもの（look の掛け算の微分をたどる）
            let out = [phi * slope, 0.0, -grow, phi * grow].map(|x| k * x);
            self.net.backward(&trace, out, &mut row[..WEIGHTS]);
            each(k * gap, &row);
            misfit.equation += (k * gap).powi(2);
        }

        // 2. 合計
        let k = BALANCE_WEIGHT / (BALANCE_POINTS as f64).sqrt();
        for i in 1..=BALANCE_POINTS {
            row.fill(0.0);
            let s = undial(i as f64 / BALANCE_POINTS as f64);
            let (sum, _) = self.average(&gap::everywhere(), s, k, &mut row);
            each(k * sum, &row);
            misfit.balance += (k * sum / BALANCE_WEIGHT).powi(2);
        }

        // 3. 実測。式は無次元のままなので、D が効くのはここだけ
        if let Some(target) = target {
            let clock = Clock::new(self.d()).per_s;
            let size = target.points.iter().map(|p| p.1 * p.1).sum::<f64>().sqrt();
            // 1Aあたりの偏り (Ah) は、G を 3600κ で割ったもの
            let k = DATA_WEIGHT / size / (3600.0 * clock);
            // 流して止めたあとの偏り: 「流し続ける」から「1時間後に流し始める」を引く。
            // 返すのは値と、ln D での微分。D が1%増えると時計も1%進むので、s·∂G/∂s になる
            let shortage = |t: f64, k: f64, row: &mut [f64]| {
                let (on, off) = (clock * (ON_S + t), clock * t);
                let a = self.average(&gap::plate_points(), on, k, row);
                let b = self.average(&gap::plate_points(), off, -k, row);
                (a.0 - b.0, a.1 * on - b.1 * off)
            };
            let mut end_row = vec![0.0; KNOBS];
            let end = shortage(target.end_s, k, &mut end_row);
            for &(t, measured) in &target.points {
                row.fill(0.0);
                let now = shortage(t, k, &mut row);
                for (r, e) in row.iter_mut().zip(&end_row) { *r -= e; }
                let value = now.0 - end.0;
                // 3600κ で割る所にも D が入っているので、その分 (−value) も足す
                row[WEIGHTS] = k * (now.1 - end.1 - value);
                let gap = k * value - DATA_WEIGHT / size * measured;
                each(gap, &row);
                misfit.data += (gap / DATA_WEIGHT).powi(2);
            }
        }
        Misfit {
            equation: misfit.equation.sqrt(),
            balance: misfit.balance.sqrt(),
            data: misfit.data.sqrt(),
        }
    }

    /// 小さくしたい量。3つのずれの二乗の合計。
    fn total(&self, target: Option<&Recovery>) -> f64 {
        let mut sum = 0.0;
        self.every_gap(target, |gap, _| sum += gap * gap);
        sum
    }

    /// 1歩学習する。`target` に実測を渡さなければ、式だけを覚える。
    ///
    /// ## やっていること
    ///
    /// ずれ `r` を、動かす数の変化 `δ` の1次式 `r + Jδ` とみなす（`J` は微分の表）。その二乗の
    /// 合計がいちばん小さくなる `δ` は、連立方程式 `(JᵀJ)δ = −Jᵀr` の答え。
    ///
    /// ただし1次式とみなせるのは近くだけなので、遠くへ行きすぎる。そこで、`JᵀJ` の対角を
    /// 少し増やしてから解く。増やすほど、小さく慎重に動く。動いてみて良くなれば慎重さを減らし、
    /// 悪くなれば取り消して、慎重さを増やして解き直す。
    pub fn step(&mut self, target: Option<&Recovery>) -> Misfit {
        let (mut square, mut right, mut before) = (vec![0.0; KNOBS * KNOBS], vec![0.0; KNOBS], 0.0);
        let misfit = self.every_gap(target, |gap, row| {
            before += gap * gap;
            for i in 0..KNOBS {
                right[i] -= gap * row[i];
                // 対称な表なので、対角より左だけを作る
                for j in 0..=i { square[i * KNOBS + j] += row[i] * row[j]; }
            }
        });
        for _ in 0..12 {
            let mut careful = square.clone();
            for i in 0..KNOBS {
                // 1e-9 は、実測なしのとき ln D の対角が0になり、割れなくなるのを防ぐ
                careful[i * KNOBS + i] += self.caution * (square[i * KNOBS + i] + 1e-9);
            }
            if let Some(delta) = solve_symmetric(careful, right.clone()) {
                let keep = self.clone();
                for (w, d) in self.net.weights.iter_mut().zip(&delta) { *w += d; }
                // D は1歩で2.7倍までしか動かさない
                self.ln_d += delta[WEIGHTS].clamp(-1.0, 1.0);
                if self.total(target) < before {
                    self.caution = (self.caution / 3.0).max(1e-12);
                    return misfit;
                }
                *self = keep;
            }
            self.caution *= 4.0;
        }
        misfit
    }
}

/// 対称な連立方程式 `A x = b` を解く（コレスキー分解）。`a` は対角より左だけを使う。
///
/// `A = L·Lᵀ`（`L` は対角より右が0の表）に分ければ、上から順、下から順の代入だけで解ける。
/// 分けられないとき（`A` が正定値でないとき）は `None`。
fn solve_symmetric(mut a: Vec<f64>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        for j in 0..=i {
            let (above, below) = a.split_at_mut(i * n);
            let row_i = &mut below[..n];
            let row_j: &[f64] = if j < i { &above[j * n..j * n + n] } else { &row_i.to_vec() };
            let rest = row_i[j] - row_i[..j].iter().zip(row_j).map(|(x, y)| x * y).sum::<f64>();
            row_i[j] = if j < i { rest / row_j[j] } else if rest > 0.0 { rest.sqrt() } else { return None };
        }
    }
    for i in 0..n {
        for j in 0..i { b[i] -= a[i * n + j] * b[j]; }
        b[i] /= a[i * n + i];
    }
    for i in (0..n).rev() {
        for j in i + 1..n { b[i] -= a[j * n + i] * b[j]; }
        b[i] /= a[i * n + i];
    }
    Some(b)
}

/// 始めに、式だけを覚える歩数。
pub const EQUATION_STEPS: usize = 200;
/// そのあと、実測を見せて `D` を動かす歩数。
pub const DATA_STEPS: usize = 30;

/// 式を覚え終わったPINNを作る。`D` の見当は、文献の値の範囲に近い1e-9から始める。
pub fn taught(seed: u64) -> Pinn {
    let mut pinn = Pinn::new(seed, 1e-9);
    for _ in 0..EQUATION_STEPS { pinn.step(None); }
    pinn
}

/// 式を覚えたPINNに実測を見せて、`D` (m²/s) を当てる。
pub fn learn_d(taught: &Pinn, target: &Recovery) -> f64 {
    let mut pinn = taught.clone();
    pinn.guess(1e-9);
    for _ in 0..DATA_STEPS { pinn.step(Some(target)); }
    pinn.d()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pinn::gap::{Table, SETTLED};
    use crate::pinn::rest::cycles;

    #[test]
    fn inputs_have_flat_ends_and_right_derivatives() {
        for s in [1e-4, 0.03, 2.0] {
            for z in [0.0, 1.0] {
                assert!(inputs(z, s).iter().all(|x| x[1].abs() < 1e-12), "両端で傾き0");
            }
            let (z, d) = (0.7, 1e-5);
            for i in 0..INPUTS {
                let at = |z: f64, s: f64| inputs(z, s)[i][0];
                let x = inputs(z, s)[i];
                assert!((x[1] - (at(z + d, s) - at(z - d, s)) / (2.0 * d)).abs() < 1e-6);
                assert!((x[2] - (at(z + d, s) - 2.0 * x[0] + at(z - d, s)) / (d * d)).abs() < 1e-3);
                let e = 1e-5 * s;
                assert!((x[3] - (at(z, s + e) - at(z, s - e)) / (2.0 * e)).abs() < 1e-5 * x[3].abs().max(1.0));
            }
        }
        assert!((undial(dial(0.3)) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn slopes_of_the_total_match_small_differences() {
        // 3種類のずれの全部を通した微分を、差分と比べる。最後の1つは ln D
        let target = Recovery::from_measured(&cycles(2), 0.0);
        let pinn = Pinn::new(2, 5e-10);
        let mut slope = vec![0.0; KNOBS];
        pinn.every_gap(Some(&target), |gap, row| {
            for (s, r) in slope.iter_mut().zip(row) { *s += 2.0 * gap * r; }
        });
        let moved = |i: usize, d: f64| {
            let mut p = pinn.clone();
            if i < WEIGHTS { p.net.weights[i] += d } else { p.ln_d += d }
            p.total(Some(&target))
        };
        for i in [0, 40, 79, 80, 200, 351, 352, 368, WEIGHTS] {
            let difference = (moved(i, 1e-5) - moved(i, -1e-5)) / 2e-5;
            assert!((difference - slope[i]).abs() < 1e-4 * slope[i].abs().max(0.01), "{i}: {difference} {}", slope[i]);
        }
    }

    #[test]
    fn solves_a_small_set_of_equations() {
        // 4x + 2y = 2、2x + 3y = 5
        let x = solve_symmetric(vec![4.0, 2.0, 2.0, 3.0], vec![2.0, 5.0]).unwrap();
        assert!((x[0] + 0.5).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
        assert!(solve_symmetric(vec![1.0, 2.0, 2.0, 1.0], vec![1.0, 1.0]).is_none());
    }

    #[test]
    fn learns_the_equation_and_finds_the_value() {
        let table = Table::solve(SETTLED);
        let pinn = taught(2);
        // 正解を1度も見せていないのに、マスで解いた答えと同じ形になる
        for s in [0.003, 0.01, 0.03, 0.1, 0.3, 1.0, 3.0] {
            assert!((pinn.plate(s) / table.at(s) - 1.0).abs() < 0.03, "s={s}");
        }
        // 答えの分かっている計算データから、D を当てる
        let times = Recovery::from_measured(&cycles(2), 0.0);
        for d in [1e-10, 1e-9] {
            let made = Recovery::made_up(&times, |t| Clock::new(d).pulse(|s| table.at(s), ON_S, t), 0.0, 1);
            let found = learn_d(&pinn, &made);
            assert!((found / d - 1.0).abs() < 0.04, "正解 {d:e}、PINN {found:e}");
        }
    }
}
