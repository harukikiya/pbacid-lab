//! 小さなニューラルネットと、その微分。外部の道具を使わず、全部ここに書く。
//!
//! ## ネットの形
//!
//! ```text
//!  場所と時計 ─→ [16個のつまみ] ─→ [16個のつまみ] ─→ 答え1個
//!    （4個）         tanh              tanh
//! ```
//!
//! 1段の計算は `出力 = tanh(重み × 入力 + かさ上げ)`。`tanh` は−1から1までの、なめらかな
//! S字の関数。これを重ねると、重みの選び方しだいで、どんな滑らかな形にも近づけられる。
//!
//! ## PINNに要る微分は2種類
//!
//! 1. **場所と時計での微分**（`∂G/∂s`、`∂²G/∂z²`）。式に代入して、守れているかを測るのに要る。
//! 2. **重みでの微分**。ずれを小さくするには、どの重みをどちらへ動かせばよいかを知るのに要る。
//!
//! 1は、値と一緒に微分も前へ流して求める。値だけを流す代わりに、[`Jet`] という4つ組
//! （値、`z` の微分、`z` の2回微分、`s` の微分）を流す。2は、答えの側から入力の側へ、
//! 影響の大きさを逆にたどって求める（逆伝播）。
//!
//! 差分（少しずらして引き算）でも微分は出せるが、2回微分は桁落ちしやすい。4つ組なら、
//! 丸め以外の誤差は出ない。正しいことは、差分と比べるテストで確かめている。

/// 値と微分の4つ組: `[値, ∂/∂z, ∂²/∂z², ∂/∂s]`。
pub type Jet = [f64; 4];

/// 入力の数。中身は [`super::train::inputs`]。
pub const INPUTS: usize = 4;
/// 中間の層の、つまみの数。
pub const WIDTH: usize = 16;
/// 重みとかさ上げの総数。入力4個 → 16個 → 16個 → 1個で、369個。
pub const WEIGHTS: usize = (INPUTS + 1) * WIDTH + (WIDTH + 1) * WIDTH + (WIDTH + 1);

/// でたらめな数を作る。同じ種なら、いつも同じ並びになる（splitmix64）。
#[derive(Debug, Clone)]
pub struct Random(pub u64);

impl Random {
    /// 0から1まで。どこも同じ出やすさ。
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (x ^ (x >> 31)) as f64 / u64::MAX as f64
    }

    /// 平均0、ばらつき1の釣り鐘形（正規分布）。0〜1の数を12個足して6を引くと、ほぼこの形になる。
    pub fn normal(&mut self) -> f64 { (0..12).map(|_| self.unit()).sum::<f64>() - 6.0 }
}

/// 中間2層のニューラルネット。
#[derive(Debug, Clone)]
pub struct Net {
    /// 全部の重みを1列に並べたもの。並びは、1段目、2段目、3段目の順。1つのつまみごとに、
    /// 入力の数だけの重みと、かさ上げ1個が続く。
    pub weights: Vec<f64>,
}

/// 前向きの計算の途中の値。逆向きの計算で使うのでとっておく。
///
/// `sums` は `tanh` に入れる前、`outs` は入れた後。
#[derive(Debug, Clone)]
pub struct Trace {
    input: [Jet; INPUTS],
    sums: [[Jet; WIDTH]; 2],
    outs: [[Jet; WIDTH]; 2],
}

/// `tanh` と、その1回、2回、3回微分。`y = tanh(x)` とすると、どれも `y` だけで書ける。
///
/// `y' = 1 − y²` を、もう一度、もう二度と微分していく。
fn tanh_and_slopes(x: f64) -> [f64; 4] {
    let y = x.tanh();
    let d1 = 1.0 - y * y;
    let d2 = -2.0 * y * d1;
    let d3 = -2.0 * d1 * (1.0 - 3.0 * y * y);
    [y, d1, d2, d3]
}

/// 4つ組を `tanh` に通す。
///
/// 合成関数の微分そのもの。`y = tanh(x)` で `x` が `z` の関数なら、
/// `y_z = y'·x_z`、もう一度微分して `y_zz = y''·x_z² + y'·x_zz`。
fn tanh_jet(x: &Jet) -> Jet {
    let [y, d1, d2, _] = tanh_and_slopes(x[0]);
    [y, d1 * x[1], d2 * x[1] * x[1] + d1 * x[2], d1 * x[3]]
}

/// [`tanh_jet`] を逆にたどる。`out` は「出力の4つが1増えると、最後のずれがどれだけ増えるか」。
/// 返すのは、入力の4つについての同じもの。
///
/// たとえば入力の値 `x[0]` は、出力の4つ全部に効くので、4つの道の合計になる。
fn tanh_back(x: &Jet, out: &Jet) -> Jet {
    let [_, d1, d2, d3] = tanh_and_slopes(x[0]);
    [
        d1 * out[0]
            + d2 * x[1] * out[1]
            + (d3 * x[1] * x[1] + d2 * x[2]) * out[2]
            + d2 * x[3] * out[3],
        d1 * out[1] + 2.0 * d2 * x[1] * out[2],
        d1 * out[2],
        d1 * out[3],
    ]
}

/// 1つの層の前向き。重みとかさ上げは `w` に、つまみごとに続けて入っている。
fn sum_layer<const N: usize>(w: &[f64], input: &[Jet], out: &mut [Jet; N]) {
    let step = input.len() + 1;
    for (row, out) in w.chunks_exact(step).zip(out) {
        // かさ上げは定数なので、値だけに足す（微分は0）
        *out = [row[step - 1], 0.0, 0.0, 0.0];
        for (w, x) in row.iter().zip(input) {
            for k in 0..4 { out[k] += w * x[k]; }
        }
    }
}

/// 1つの層の逆向き。重みの微分を `grad` に足し、入力についての影響を返す。
fn sum_back<const N: usize>(w: &[f64], input: &[Jet; N], out: &[Jet], grad: &mut [f64]) -> [Jet; N] {
    let mut back = [[0.0; 4]; N];
    for ((row, grad), out) in w.chunks_exact(N + 1).zip(grad.chunks_exact_mut(N + 1)).zip(out) {
        for i in 0..N {
            for k in 0..4 {
                grad[i] += out[k] * input[i][k];
                back[i][k] += out[k] * row[i];
            }
        }
        grad[N] += out[0];
    }
    back
}

/// 1列の重みの、段の切れ目。
const CUT1: usize = (INPUTS + 1) * WIDTH;
const CUT2: usize = CUT1 + (WIDTH + 1) * WIDTH;

impl Net {
    /// 乱数で始める。同じ `seed` なら同じネットになる。
    ///
    /// 重みの大きさは `√(6/(入る数+出る数))` まで（グロロットの目安）。大きすぎると `tanh` が
    /// 平らな所に入って学習が止まり、小さすぎると信号が消える。
    pub fn new(seed: u64) -> Self {
        let mut random = Random(seed);
        let mut weights = Vec::with_capacity(WEIGHTS);
        for (inputs, outputs) in [(INPUTS, WIDTH), (WIDTH, WIDTH), (WIDTH, 1)] {
            let limit = (6.0 / (inputs + outputs) as f64).sqrt();
            for _ in 0..outputs {
                for _ in 0..inputs { weights.push(limit * (2.0 * random.unit() - 1.0)); }
                weights.push(0.0);
            }
        }
        Self { weights }
    }

    /// 前向き。答えの4つ組と、逆向きに要る途中の値を返す。
    pub fn forward(&self, input: [Jet; INPUTS]) -> (Jet, Trace) {
        let zero = [[0.0; 4]; WIDTH];
        let mut t = Trace { input, sums: [zero; 2], outs: [zero; 2] };
        sum_layer(&self.weights[..CUT1], &t.input, &mut t.sums[0]);
        t.outs[0] = t.sums[0].map(|x| tanh_jet(&x));
        sum_layer(&self.weights[CUT1..CUT2], &t.outs[0], &mut t.sums[1]);
        t.outs[1] = t.sums[1].map(|x| tanh_jet(&x));
        let mut answer = [[0.0; 4]];
        sum_layer(&self.weights[CUT2..], &t.outs[1], &mut answer);
        (answer[0], t)
    }

    /// 逆向き。`out` は、答えの4つがずれにどう効くか。重みごとの効き方を `grad` に足す。
    pub fn backward(&self, t: &Trace, out: Jet, grad: &mut [f64]) {
        let back = sum_back(&self.weights[CUT2..], &t.outs[1], &[out], &mut grad[CUT2..]);
        let back: [Jet; WIDTH] = std::array::from_fn(|i| tanh_back(&t.sums[1][i], &back[i]));
        let back = sum_back(&self.weights[CUT1..CUT2], &t.outs[0], &back, &mut grad[CUT1..CUT2]);
        let back: [Jet; WIDTH] = std::array::from_fn(|i| tanh_back(&t.sums[0][i], &back[i]));
        sum_back(&self.weights[..CUT1], &t.input, &back, &mut grad[..CUT1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 試しの入力。`z` と `s` の、適当ななめらかな関数。微分は手で書いてある。
    fn input(z: f64, s: f64) -> [Jet; INPUTS] {
        [
            [z.sin(), z.cos(), -z.sin(), 0.0],
            [z * z, 2.0 * z, 2.0, 0.0],
            [z * s, s, 0.0, z],
            [s.ln(), 0.0, 0.0, 1.0 / s],
        ]
    }

    #[test]
    fn derivatives_match_small_differences() {
        let net = Net::new(3);
        let (z, s, d) = (0.4, 0.7, 1e-4);
        let value = |z: f64, s: f64| net.forward(input(z, s)).0[0];
        let [v, v_z, v_zz, v_s] = net.forward(input(z, s)).0;
        assert!((v_z - (value(z + d, s) - value(z - d, s)) / (2.0 * d)).abs() < 1e-6);
        assert!((v_zz - (value(z + d, s) - 2.0 * v + value(z - d, s)) / (d * d)).abs() < 1e-5);
        assert!((v_s - (value(z, s + d) - value(z, s - d)) / (2.0 * d)).abs() < 1e-6);
    }

    #[test]
    fn backward_matches_small_differences_for_every_weight() {
        // 4つの出力に適当な重みをつけて足したものを、重みを1つずつずらして微分する
        let mut net = Net::new(5);
        let pick = [0.3, -1.2, 0.5, 0.8];
        let mix = |net: &Net| net.forward(input(0.4, 0.7)).0.iter().zip(pick).map(|(a, b)| a * b).sum::<f64>();
        let mut grad = vec![0.0; WEIGHTS];
        net.backward(&net.forward(input(0.4, 0.7)).1, pick, &mut grad);
        for i in 0..WEIGHTS {
            let (keep, d) = (net.weights[i], 1e-5);
            net.weights[i] = keep + d;
            let up = mix(&net);
            net.weights[i] = keep - d;
            let slope = (up - mix(&net)) / (2.0 * d);
            net.weights[i] = keep;
            assert!((slope - grad[i]).abs() < 1e-7, "{i}番目: 差分 {slope}、逆伝播 {}", grad[i]);
        }
    }

    #[test]
    fn random_numbers_have_the_right_spread() {
        let mut r = Random(1);
        let x: Vec<f64> = (0..20_000).map(|_| r.normal()).collect();
        let mean = x.iter().sum::<f64>() / x.len() as f64;
        let spread = (x.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        assert!(mean.abs() < 0.03 && (spread - 1.0).abs() < 0.03, "{mean} {spread}");
    }
}
