//! 条件を振って何通りも計算し、始動の実測と統計で比べる。
//!
//! [`super::crank`] は、いちばん合う係数の組1つで、計算と実測を比べた。だが、残量も液の温度も
//! 測っていないし、係数も30回分の測定から決めただけで、どれも少しずつ違うかもしれない。
//! そこで、分からないものを**分からない幅の中で振って**2000通り計算し、その散らばりの中に
//! 実測が入るかを見る（モンテカルロ法）。
//!
//! - 入れば、ずれは「分からないもの」のせいかもしれない。
//! - 入らなければ、条件のせいにはしにくい。**式の形が実物と違う**疑いが強くなる。
//!
//! ## 分かったこと
//!
//! **一致しているとは言えない。** 3秒後の電圧について、1回目を除いた150回のうち、計算の95%の
//! 幅に入ったのは106回だった。式が正しければ、平均で145回は入る。
//!
//! いちばんはっきり外れるのは、満充電に近い15℃と5℃で、計算のほうが0.10〜0.15V低い。どちらも
//! 2000通りのほぼ全部で低く、10回とも幅の外になる。
//!
//! 2〜11回目（満充電の近く）:
//!
//! | 気温 | 係数を合わせるのに | 計算−実測の平均 | その95%の幅 | 幅に入った回数 |
//! |---|---|---|---|---|
//! | 25℃ | 使った | −0.05V | −0.09〜+0.10V | 9／10 |
//! | 15℃ | 使っていない | −0.15V | −0.21〜−0.06V | 0／10 |
//! | 5℃ | 使った | −0.10V | −0.22〜−0.04V | 0／10 |
//! | −5℃ | 使っていない | −0.17V | −0.51〜+0.06V | 8／10 |
//! | −15℃ | 使った | +0.05V | +0.03〜+0.25V | 4／10 |
//!
//! −5℃は差そのものは大きいが、残量が分からない分の幅も広いので、外れているとは言い切れない。
//!
//! 2回目以降の全部。ばらつきは、その気温の中での3秒後の電圧の標準偏差:
//!
//! | 気温 | 幅に入った回数 | 実測のばらつき | 計算のばらつき | その95%の幅 |
//! |---|---|---|---|---|
//! | 25℃ | 46／47 | 0.61V | 0.66V | 0.56〜0.75V |
//! | 15℃ | 15／38 | 0.64V | 0.55V | 0.46〜0.63V |
//! | 5℃ | 20／32 | 0.58V | 0.51V | 0.42〜0.59V |
//! | −5℃ | 21／23 | 0.49V | 0.41V | 0.31〜0.51V |
//! | −15℃ | 4／10 | 0.27V | 0.21V | 0.13〜0.24V |
//!
//! ばらつきのほとんどは、使うほど電圧が下がっていく分。15℃以下では、実測のほうが速く下がる。
//!
//! 直す前の式（0.034）で同じ比べをすると、幅に入ったのは150回中30回で、2〜11回目の差は
//! −5℃で−2.6V、−15℃で−3.6Vになる。どの表の値も、テスト `tables_in_the_docs` で確かめている。
//!
//! 外れの大きさは、公開している式で150回中145回が0.2V以内、最大でも0.27V。下がり幅3〜4Vに
//! 対して小さく、始動できるかを見る目安には使える。0.2Vほどの幅をつけて読むのがよい。
//!
//! ## 何を、どれだけ振るか
//!
//! 幅の根拠は、係数を決めるのに使った30回分、流す前の電圧、ほかの文献からとる。確かめに使う
//! 測定の、流した後の電圧を見て幅を決めると、「入る」のが当たり前になってしまう。
//! 例外は、液を温める熱。流している間の実測の電圧から出したが、液の温度で変わる差の幅は
//! 0.03Vまでなので、結論には響かない。
//!
//! | 振るもの | 幅 | 根拠 |
//! |---|---|---|
//! | 係数3つ | 30回分の重みを変えて合わせ直す | 合わせに使った測定だけ |
//! | 始めの残量 | 計算どおり〜それより少ない。上限は15、5、−5、−15℃で0.4、2.5、8.3、12.0%（[`missing_limit`]） | 休んだ後の電圧の差 |
//! | 液の温度 | 気温どおり〜気温+15℃（[`warming_k`]） | 流した熱と、空気の冷やし方の範囲 |
//! | 容量 | 15Ahの±10% | **仮定**。測った値がない。振らなくても結果はほぼ同じ |
//!
//! どの幅も「この中のどこか分からない」という意味で、幅の中は同じ確からしさとした。冷やし方だけは
//! 100倍の開きがあるので、桁で見て同じ確からしさにした。
//!
//! 1つだけ振って比べると、−5℃の幅はほとんど残量で決まり、ほかの気温の幅はほとんど係数で決まる
//! （[`one_at_a_time`]）。幅を狭くしたいなら、寒い日の始めの残量を測るのがいちばん効く。
//!
//! 残量と温度を振ると、30回分にいちばん合う係数も変わる。だから1通りごとに、**振った残量と
//! 温度のもとで係数を合わせ直してから**、155回すべてを計算する。
//!
//! ## 係数の重みの変え方
//!
//! 30回は、3つの気温で10回ずつ。1回ごとの測り直しのばらつきは2mVほどしかなく、同じ気温の
//! 10回はなめらかに並ぶ。つまり**30個の独立した測定ではない**。そのため、気温ごとの重みと、
//! 気温の中の1回ごとの重みを、2段に分けて振る。係数のばらつきは、ほとんど前の段で決まる。
//!
//! 重みは、合計が一定の正の数を一様にばらまく（ベイズ流のブートストラップ。Rubin, Ann. Statist.
//! 9, 130 (1981)）。同じ測定を何度も引き直す普通のブートストラップだと、3つの気温のうち1つしか
//! 引かないことがあり、寒さの係数が決まらなくなる。
//!
//! ## 読み方の注意
//!
//! - 測った電池は1個。電池ごとの差は、この比べには入っていない。
//! - 測定の155回は独立ではない。独立だと思って検定の式に入れると、差を大げさに言ってしまう。
//!   そこで、測定のほうも計算で作って確かめた（次の節）。
//! - 分極の大きさと形は振らない。どの気温でも同じ電圧なので、3秒後の値では、合わせ直した
//!   抵抗がその分を引き受ける。
//!
//! ## 式が正しくても、これくらいはずれるのでは
//!
//! それを確かめるため、**式そのものから作った、偽の測定**で同じ比べをした。残量、液の温度、
//! 容量は、上の幅の中でさいころで決める。式は正しいのに条件だけが分からない、という場合になる。
//!
//! - 95%の幅に入るのは、平均で150回中145回。幅の作り方は、だいたい合っている（テスト
//!   `the_width_is_about_right_when_the_formula_is_right`）。
//! - 5つの気温の差の大きさ（[`gap_size_v`]）が実測の0.14Vに届くのは、5000組のうち約1%。
//!
//! だから、差は条件の分からなさだけでは説明しにくい。式の形に、足りないものがありそうだ。
//! 5℃を抜いて合わせ直し、抜いた5℃を当てても0.21V外れる（[`left_out_error_v`]）。使っていない
//! 気温での外れは、合わせに使った測定だけからでも、前もって見積もれたことになる。
//!
//! ## 読む順番
//!
//! [`Dice`]（乱数）→ [`Vary`]（何を振るか）→ [`missing_limit`]・[`warming_k`]（幅の根拠）→
//! [`Conditions`]（1通り分の条件）→ [`simulate`]（計算を繰り返す）→ [`compare`]（実測との比べ）→
//! [`chance_if_right`]（式が正しいときとの比べ）。動かすのは `cargo run --release --example spread`。

use super::crank::{self, Cold, CrankSet, Pulse, Shape, CAPACITY_AH, CURRENT_A, FIT_TEMPS_C};
use super::least_squares;
use crate::cell::{Battery, BatteryParams, ColdLaw};

/// 何通り計算するか。乱数の種を変えても、差の真ん中は0.01V、幅の端は0.04Vまでしか動かなかった。
pub const RUNS: usize = 2000;
/// 乱数の種。同じ種なら、いつ計算しても同じ結果になる。
pub const SEED: u64 = 20261228;
/// 測った気温 (℃)。
pub const TEMPS_C: [f64; 5] = [25.0, 15.0, 5.0, -5.0, -15.0];

// ---------------------------------------------------------------- 乱数

/// 乱数を出すさいころ。依存を増やさないために、短い方法（SplitMix64）を自分で書いた。
///
/// 数え上げた番号を、かけ算とビットのずらしでかき混ぜるだけ。暗号には使えないが、条件を
/// ばらまくには十分に偏りがない。
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self { Dice(seed) }

    /// 0より大きく1より小さい数。どこも同じ確からしさ。
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // 上の53ビットを使う。0.5を足すのは、ちょうど0を出さないため（あとで対数をとる）
        ((z >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    /// `low` 以上 `high` 以下の数。
    pub fn between(&mut self, low: f64, high: f64) -> f64 { low + (high - low) * self.unit() }

    /// 平均0、標準偏差1の正規分布（ボックス・ミュラー法）。
    pub fn normal(&mut self) -> f64 {
        let (radius, angle) = ((-2.0 * self.unit().ln()).sqrt(), self.unit());
        radius * (2.0 * std::f64::consts::PI * angle).cos()
    }

    /// 平均が1になる、`N` 個の正の重み。合計はいつも `N`。
    ///
    /// `−ln(0〜1の乱数)` を並べて合計で割ると、「合計が一定」の組がどれも同じ確からしさで出る。
    pub fn weights<const N: usize>(&mut self) -> [f64; N] {
        let raw: [f64; N] = std::array::from_fn(|_| -self.unit().ln());
        let sum: f64 = raw.iter().sum();
        raw.map(|x| x / sum * N as f64)
    }
}

// ---------------------------------------------------------------- 振るもの

/// どの式を試すか。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Formula {
    /// いまの式（硫酸の抵抗率）。30回分に、3つの抵抗を合わせる。
    Now,
    /// 直す前の式（1℃ごとに一定の割合、0.034）。25℃の10回に、抵抗1つを合わせる。
    Before,
}

/// 何を振るか。`true` にしたものだけを振る。どれが幅を決めているかを調べるときに使う。
#[derive(Debug, Clone, Copy)]
pub struct Vary {
    /// 係数を合わせるときの、測定の重み。
    pub coefficients: bool,
    /// 始めの残量。上限は [`missing_limit`]。
    pub charge: bool,
    /// 液の温度。[`warming_k`]。
    pub warming: bool,
    /// 容量。
    pub capacity: bool,
    /// 式そのものの外れの大きさ (V)。気温ごとに、この標準偏差の正規分布で電圧をずらす。
    /// 0なら入れない。大きさの求め方は [`left_out_error_v`]。
    pub formula_error_v: f64,
}

impl Vary {
    /// 分からないものを全部振る。式は正しいものとして扱う。
    pub const ALL: Vary = Vary {
        coefficients: true, charge: true, warming: true, capacity: true, formula_error_v: 0.0,
    };
    /// 何も振らない。
    pub const NONE: Vary = Vary {
        coefficients: false, charge: false, warming: false, capacity: false, formula_error_v: 0.0,
    };
}

/// 容量を振る幅。15Ahに対する割合。
///
/// **仮定**。15Ahは表題にある公称値で、測った値はない。ここを0にしても、気温ごとの差は
/// 0.01Vも変わらない（テスト `capacity_hardly_matters`）。
pub const CAPACITY_SPREAD: f64 = 0.10;

/// 鉛蓄電池の電圧が、残量は同じまま、1℃寒くなると下がる分 (V/セル)。
///
/// 比重1.280での0.20mV/℃。D. N. Craig, G. W. Vinal, J. Res. Natl. Bur. Stand. 24, 475 (1940),
/// RP1294, 表5 <https://nvlpubs.nist.gov/nistpubs/jres/24/jresv24n4p475_A1b.pdf>
pub const REST_V_PER_C: f64 = 0.0002;

/// 残量が、計算より最大どれだけ少なかったかもしれないか（0〜1の残量で）。
///
/// 寒い日ほど、同じだけ使ったあとの「5分休んだ電圧」が25℃より低い。理由は2つ考えられ、
/// この測定では見分けられない。
///
/// - 充電が足りず、始めから残量が少なかった。
/// - 残量は同じだが、寒くて5分では電圧が戻りきらなかった。
///
/// 全部が1つめの理由だったときの残量の差を、振る幅の上限にする。0なら2つめの理由だけ。
/// 温度で電圧そのものが変わる分（[`REST_V_PER_C`]）は、先に引いておく。
///
/// 見るのは2〜11回目の、**流す前**の電圧。比べる相手の、流した後の電圧は見ていない。
pub fn missing_limit(pulses: &[Pulse], temperature_c: f64) -> f64 {
    let p = crank::sli_15ah_crank(25.0).params;
    let volts_per_full = p.cells as f64 * (p.specific_gravity_full - p.specific_gravity_empty);
    let gaps: Vec<f64> = pulses
        .iter()
        .filter(|one| one.temperature_c == temperature_c && one.is_near_full())
        .map(|one| {
            let at_25 = Battery::new(BatteryParams { initial_soc: one.soc(), ..p.clone() });
            at_25.ocv_v() - one.rest_v
        })
        .collect();
    let by_temperature = p.cells as f64 * REST_V_PER_C * (25.0 - temperature_c);
    ((mean(&gaps) - by_temperature) / volts_per_full).max(0.0)
}

/// 電池が1℃温まるのに要る熱 (J/K)。
///
/// 測った電池の重さは分からない。同じ12V 15Ah・200Aの市販品（Exide EK151、4.80kg）の重さに、
/// 車載AGMで測られた比熱792J/(kg·K) を掛けた。比熱は、`epa-agm-92ah` と同じ論文
/// （SAE 2017-01-1211）の値。
pub const HEAT_CAPACITY_J_PER_K: f64 = 792.0 * 4.80;
/// 電池の表面積 (m²)。同じ市販品の、長さ150 × 幅90 × 高さ145mmの箱として。
pub const SURFACE_M2: f64 = 2.0 * (0.150 * 0.090 + 0.150 * 0.145 + 0.090 * 0.145);
/// 空気が表面から熱を奪う速さの範囲 (W/(m²·K))。小さいほど、熱がこもる。
///
/// 2は動かない空気のいちばん弱い値、250は風を当てたときのいちばん強い値。Incropera ほか
/// 『Fundamentals of Heat and Mass Transfer』第6版の、気体の自然対流2〜25と強制対流25〜250。
/// 試験の槽の風の強さが書かれていないので、全部を幅にした。
pub const COOLING_W_PER_M2K: (f64, f64) = (2.0, 250.0);
/// 1回の始まりから次の始まりまで (秒)。3秒流して5分休む。
const CYCLE_S: f64 = crank::LOAD_S + 300.0;

/// それぞれの回の直前に、電池が気温より何℃温まっているか。並びは `pulses` と同じ。
///
/// 200Aを流すと、下がった電圧の分が熱になる（1回で約1.5〜2kJ、0.4〜0.6℃分）。次の5分で一部が
/// 空気に逃げ、残りがたまっていく。電池の中はどこも同じ温度とみなした。
///
/// `cooling` は [`COOLING_W_PER_M2K`] の範囲の値。いちばん弱い2なら最後の回で最大15℃、いちばん
/// 強い250なら0.1℃しか温まらない。
pub fn warming_k(pulses: &[Pulse], cooling: f64) -> Vec<f64> {
    // 5分後に残る割合。熱が逃げる速さは、気温との差に比例する
    let left = (-CYCLE_S * cooling * SURFACE_M2 / HEAT_CAPACITY_J_PER_K).exp();
    let (mut warm, mut temperature) = (0.0, f64::NAN);
    pulses
        .iter()
        .map(|p| {
            if p.temperature_c != temperature { (warm, temperature) = (0.0, p.temperature_c); }
            let before = warm;
            warm = (warm + heat_j(p) / HEAT_CAPACITY_J_PER_K) * left;
            before
        })
        .collect()
}

/// 3秒流す間に出る熱 (J)。電流 × 下がった電圧を、時間で足し合わせる（台形の面積の和）。
fn heat_j(p: &Pulse) -> f64 {
    let sag = p.load_v.map(|v| p.rest_v - v);
    let t = crank::LOAD_TIMES_S;
    let first = sag[0] * t[0]; // 0秒から最初の読みまでは、同じ下がり幅とみなす
    let rest: f64 = (1..10).map(|i| (sag[i - 1] + sag[i]) / 2.0 * (t[i] - t[i - 1])).sum();
    CURRENT_A * (first + rest)
}

// ---------------------------------------------------------------- 計算の繰り返し

/// さいころで決めた、1通り分の条件。
#[derive(Debug, Clone)]
pub struct Conditions {
    /// 容量 (Ah)。
    pub capacity_ah: f64,
    /// 始めの残量が、計算よりどれだけ少なかったか（0〜1）。[`TEMPS_C`] の順。
    ///
    /// 気温ごとに別々に決める。試験は1日1つの気温で、そのつど充電し直しているため。
    pub missing: [f64; 5],
    /// 空気が熱を奪う速さ (W/(m²·K))。同じ槽なので、5つの気温で共通。
    pub cooling: f64,
    /// 気温ごとの重み。[`FIT_TEMPS_C`] の順。
    pub by_temperature: [f64; 3],
    /// 気温の中の、2〜11回目の重み。
    pub by_count: [[f64; 10]; 3],
    /// 式そのものの外れ (V)。[`TEMPS_C`] の順。
    pub shift_v: [f64; 5],
}

impl Conditions {
    /// さいころを振って決める。`limits` は、気温ごとの [`missing_limit`]。
    ///
    /// `vary` で止めたものも、さいころは同じ回数だけ振ってから、振らない値に置きかえる。
    /// こうすると、1つだけ止めたときの違いが、乱数の違いと混ざらない。
    pub fn draw(dice: &mut Dice, limits: &[f64; 5], vary: Vary) -> Self {
        let capacity = dice.between(1.0 - CAPACITY_SPREAD, 1.0 + CAPACITY_SPREAD);
        let missing = limits.map(|limit| dice.unit() * limit);
        let (weak, strong) = COOLING_W_PER_M2K;
        let cooling = dice.between(weak.ln(), strong.ln()).exp();
        let by_temperature = dice.weights();
        let by_count = std::array::from_fn(|_| dice.weights());
        let shift_v = std::array::from_fn(|_| dice.normal() * vary.formula_error_v);
        Conditions {
            capacity_ah: CAPACITY_AH * if vary.capacity { capacity } else { 1.0 },
            missing: if vary.charge { missing } else { [0.0; 5] },
            // 限りなく強く冷やせば、いつも気温どおりになる
            cooling: if vary.warming { cooling } else { f64::INFINITY },
            by_temperature: if vary.coefficients { by_temperature } else { [1.0; 3] },
            by_count: if vary.coefficients { by_count } else { [[1.0; 10]; 3] },
            shift_v,
        }
    }

    /// この条件で計算するときの、1回ごとの残量と液の温度を書きこんだ測定。電圧は元のまま。
    pub fn seen(&self, pulses: &[Pulse]) -> Vec<Pulse> {
        pulses
            .iter()
            .zip(warming_k(pulses, self.cooling))
            .map(|(p, warm)| {
                let used = p.before_ah / self.capacity_ah + self.missing[place(p.temperature_c)];
                // soc() は15Ahで割って残量にするので、割った答えが合う量に直しておく
                Pulse {
                    temperature_c: p.temperature_c + warm, before_ah: used * CAPACITY_AH, ..*p
                }
            })
            .collect()
    }

    /// 係数を合わせるときの、測定 `p` の重み。合わせに使わない回は0。
    fn weight(&self, p: &Pulse) -> f64 {
        match FIT_TEMPS_C.iter().position(|t| *t == p.temperature_c) {
            Some(k) if p.is_near_full() => {
                self.by_temperature[k] * self.by_count[k][p.count as usize - 2]
            }
            _ => 0.0,
        }
    }
}

/// 1通りの結果。
#[derive(Debug, Clone)]
pub struct Run {
    /// 合わせ直した3つの抵抗 (Ω)。直す前の式では、オーム抵抗だけを `lead_ohm` に入れる。
    pub cold: Cold,
    /// 3秒後の電圧の計算 (V)。並びは [`crank::pulses`] と同じ155個。
    pub end_v: Vec<f64>,
}

/// 条件を振って、`runs` 通り計算する。
///
/// 1通りは、次の順で進む。
///
/// 1. 条件をさいころで決める（[`Conditions::draw`]）。
/// 2. その残量と液の温度を、155回それぞれに書きこむ（[`Conditions::seen`]）。
/// 3. 重みをつけた30回分に、係数を合わせ直す。
/// 4. その係数で本体の [`Battery`] を動かし、155回すべての3秒後の電圧を出す。
pub fn simulate(pulses: &[Pulse], formula: Formula, vary: Vary, runs: usize, seed: u64) -> Vec<Run> {
    // 1通りごとに変わらないものは、先に1度だけ求める
    let limits = TEMPS_C.map(|t| missing_limit(pulses, t));
    let (shape, fall) = (written_shape(), crank::ocv_falls_v());

    let mut dice = Dice::new(seed);
    (0..runs)
        .map(|_| {
            let conditions = Conditions::draw(&mut dice, &limits, vary);
            let seen = conditions.seen(pulses);
            let weights: Vec<f64> = pulses.iter().map(|p| conditions.weight(p)).collect();
            let cold = refit(formula, pulses, &seen, &weights, &shape, &fall);
            let end_v = seen
                .iter()
                .zip(pulses)
                .map(|(s, p)| {
                    let set = set_for(formula, &cold, s.temperature_c);
                    crank::predict_v(&set, s)[9] + conditions.shift_v[place(p.temperature_c)]
                })
                .collect();
            Run { cold, end_v }
        })
        .collect()
}

/// 分極の形。公開している係数の組と同じ値で、振らない。
fn written_shape() -> Shape {
    let p = crank::sli_15ah_crank(25.0).params;
    Shape {
        fast_ohm: p.polarization_fast_resistance_ohm,
        fast_tau_s: p.polarization_fast_tau_s,
        slow_ohm: p.polarization_resistance_ohm,
        slow_tau_s: p.relaxation_tau_s,
    }
}

/// 気温が、[`TEMPS_C`] の何番目か。
fn place(temperature_c: f64) -> usize {
    TEMPS_C.iter().position(|t| *t == temperature_c).expect("測った5つの気温のどれか")
}

/// 重みをつけて、係数を合わせ直す。`seen` は振った残量と温度、`pulses` は元の測定。
///
/// 重み `w` は、行の両辺に `√w` を掛けて入れる。ずれの二乗がちょうど `w` 倍になる。
fn refit(
    formula: Formula, pulses: &[Pulse], seen: &[Pulse], weights: &[f64], shape: &Shape,
    fall: &[f64; 10],
) -> Cold {
    let rows = pulses.iter().zip(seen).zip(weights).filter(|(_, w)| **w > 0.0).flat_map(
        |((p, s), w)| {
            let root = w.sqrt();
            crank::cold_rows(s, shape, fall)
                .map(|(x, ohm)| (p.temperature_c, s.temperature_c, x.map(|x| x * root), ohm * root))
        },
    );
    match formula {
        Formula::Now => {
            let rows: Vec<([f64; 3], f64)> = rows.map(|(_, _, x, y)| (x, y)).collect();
            let [lead_ohm, acid_ohm, used_up_ohm] = least_squares(&rows);
            if used_up_ohm >= 0.0 { return Cold { lead_ohm, acid_ohm, used_up_ohm }; }
            // 使うほど電圧が上がる電池はない。重みが25℃に大きく偏った組（2000通りのうち数通り）で
            // 起きるので、その分を0にして、残りの2つを合わせ直す
            let two: Vec<([f64; 2], f64)> = rows.iter().map(|(x, y)| ([x[0], x[1]], *y)).collect();
            let [lead_ohm, acid_ohm] = least_squares(&two);
            Cold { lead_ohm, acid_ohm, used_up_ohm: 0.0 }
        }
        Formula::Before => {
            // 直す前の式は、25℃の抵抗だけを測定に合わせ、寒さの倍率は決め打ちだった
            let law = crank::sli_15ah_before(25.0).params.cold;
            let rows: Vec<([f64; 1], f64)> = rows
                .filter(|(chamber, ..)| *chamber == 25.0)
                .map(|(_, liquid, x, y)| ([x[0] * law.factor(liquid)], y))
                .collect();
            let [lead_ohm] = least_squares(&rows);
            Cold { lead_ohm, acid_ohm: 0.0, used_up_ohm: 0.0 }
        }
    }
}

/// 合わせ直した抵抗を、本体の係数の組に入れる。
fn set_for(formula: Formula, cold: &Cold, temperature_c: f64) -> CrankSet {
    let mut set = match formula {
        Formula::Now => crank::sli_15ah_crank(temperature_c),
        Formula::Before => crank::sli_15ah_before(temperature_c),
    };
    set.params.resistance_base_ohm = cold.lead_ohm + cold.acid_ohm;
    if formula == Formula::Now {
        set.params.cold = ColdLaw::AcidShare(cold.acid_share());
        set.used_up_ohm = cold.used_up_ohm;
    }
    set
}

/// 式そのものの外れを、合わせに使った測定だけから見積もる (V)。計算−実測。
///
/// 5℃を抜き、25℃と−15℃だけに合わせ直して、抜いた5℃を当てる（3秒後、2〜11回目の平均）。
/// 知らない気温を、両側の気温から当てることになるので、15℃や−5℃を当てるときと同じ立場になる。
///
/// 見積もりは1つの気温からなので、大きさの目安でしかない。25℃や−15℃を抜くと、測っていない
/// 外側へ延ばすことになり、別の難しさが混ざるので使わない。
pub fn left_out_error_v(pulses: &[Pulse]) -> f64 {
    let near = |keep: &dyn Fn(f64) -> bool| -> Vec<Pulse> {
        pulses.iter().filter(|p| p.is_near_full() && keep(p.temperature_c)).copied().collect()
    };
    let cold = crank::fit_cold(&near(&|t| t == 25.0 || t == -15.0), &written_shape());
    crank::end_error_v(|t| set_for(Formula::Now, &cold, t), &near(&|t| t == 5.0))
}

// ---------------------------------------------------------------- 実測との比べ

/// 2000通りの散らばり。小さい順に並べた2.5%、50%、97.5%の値。
#[derive(Debug, Clone, Copy)]
pub struct Range {
    pub low: f64,
    pub middle: f64,
    pub high: f64,
}

impl Range {
    /// 両端の間に入っているか。
    pub fn holds(&self, x: f64) -> bool { (self.low..=self.high).contains(&x) }
}

/// 値の並びから、95%が入る幅と真ん中を求める。
pub fn range(mut values: Vec<f64>) -> Range {
    values.sort_by(f64::total_cmp);
    let at = |share: f64| values[(share * (values.len() - 1) as f64).round() as usize];
    Range { low: at(0.025), middle: at(0.5), high: at(0.975) }
}

/// 測定の1回ごとの、計算の幅 (V)。並びは [`crank::pulses`] と同じ。
pub fn bands(runs: &[Run]) -> Vec<Range> {
    (0..runs[0].end_v.len()).map(|i| range(runs.iter().map(|r| r.end_v[i]).collect())).collect()
}

/// 1つの気温の測定を、どこで分けて見るか。どれにも、各気温の1回目は入れない。
///
/// 1回目は、満充電の直後で極板の表面にだけ電気が多く残っている（表面電荷）。モデルにないものなので、
/// 係数を合わせるのにも、比べるのにも使わない。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// 2〜11回目。満充電の近く。どの気温にもある。
    NearFull,
    /// 12回目以降。使い進んだあと。−15℃にはない。
    Later,
    /// 2回目以降の全部。
    All,
}

/// 3つの分け方。表も図も、この順に並べる。
pub const PARTS: [Part; 3] = [Part::NearFull, Part::Later, Part::All];

impl Part {
    /// 測定 `p` が入るか。
    pub fn holds(self, p: &Pulse) -> bool {
        match self {
            Part::NearFull => p.is_near_full(),
            Part::Later => p.count >= 12,
            Part::All => p.count >= 2,
        }
    }

    /// 表に出す名前。
    pub fn name(self) -> &'static str {
        match self {
            Part::NearFull => "2〜11回",
            Part::Later => "12回〜",
            Part::All => "2回〜",
        }
    }
}

/// 選んだ回についての、計算と実測の比べ。
#[derive(Debug, Clone, Copy)]
pub struct Comparison {
    /// 選んだ回の数。
    pub count: usize,
    /// 平均の差 (V)。計算−実測で、マイナスなら計算のほうが低い。
    pub gap_v: Range,
    /// 計算の平均が実測の平均より低かった割合（0〜1）。0か1に近いほど、偏りがはっきりしている。
    pub lower_share: f64,
    /// 計算の95%の幅に、実測が入った回数。
    pub inside: usize,
    /// 実測の、回ごとのばらつき (V)。標準偏差。使うほど下がる分が、ほとんどを占める。
    pub measured_sd_v: f64,
    /// 計算の、同じばらつき (V)。
    pub calculated_sd_v: Range,
}

/// `keep` が選んだ回だけで、計算と実測の3秒後の電圧を比べる。
///
/// 選んだ回が1つもなければ `count` が0になり、平均の差は意味のない値（NaN）になる。
pub fn compare(pulses: &[Pulse], runs: &[Run], keep: impl Fn(&Pulse) -> bool) -> Comparison {
    let chosen: Vec<usize> = (0..pulses.len()).filter(|&i| keep(&pulses[i])).collect();
    let measured: Vec<f64> = chosen.iter().map(|&i| pulses[i].load_v[9]).collect();
    let calculated: Vec<Vec<f64>> =
        runs.iter().map(|r| chosen.iter().map(|&i| r.end_v[i]).collect()).collect();

    let gaps: Vec<f64> = calculated.iter().map(|v| mean(v) - mean(&measured)).collect();
    let inside = (0..chosen.len())
        .filter(|&k| range(calculated.iter().map(|v| v[k]).collect()).holds(measured[k]))
        .count();
    Comparison {
        count: chosen.len(),
        lower_share: gaps.iter().filter(|g| **g < 0.0).count() as f64 / runs.len() as f64,
        gap_v: range(gaps),
        inside,
        measured_sd_v: deviation(&measured),
        calculated_sd_v: range(calculated.iter().map(|v| deviation(v)).collect()),
    }
}

/// 1つだけを振った計算を4つ、名前と組にして返す。どれが幅を決めているかを見るためのもの。
pub fn one_at_a_time(pulses: &[Pulse]) -> [(&'static str, Vec<Run>); 4] {
    [
        ("係数", Vary { coefficients: true, ..Vary::NONE }),
        ("残量", Vary { charge: true, ..Vary::NONE }),
        ("液の温度", Vary { warming: true, ..Vary::NONE }),
        ("容量", Vary { capacity: true, ..Vary::NONE }),
    ]
    .map(|(name, vary)| (name, simulate(pulses, Formula::Now, vary, RUNS, SEED)))
}

/// 満充電に近い2〜11回目で、気温が `temperature_c` のものを選ぶ関数。
pub fn near_full_at(temperature_c: f64) -> impl Fn(&Pulse) -> bool {
    move |p| p.temperature_c == temperature_c && p.is_near_full()
}

/// 公開している係数の組（何も振らない計算）の、1回ごとの外れ。2回目以降の150回で見る。
///
/// 返すのは `(外れが limit_v 以内だった回数, いちばん大きい外れ (V))`。
pub fn published_error(pulses: &[Pulse], limit_v: f64) -> (usize, f64) {
    let errors: Vec<f64> = pulses
        .iter()
        .filter(|p| Part::All.holds(p))
        .map(|p| crank::predict_v(&crank::sli_15ah_crank(p.temperature_c), p)[9] - p.load_v[9])
        .map(f64::abs)
        .collect();
    let within = errors.iter().filter(|e| **e <= limit_v).count();
    (within, errors.into_iter().fold(0.0, f64::max))
}

// ---------------------------------------------------------------- 式が正しかったら

/// 偽の測定を1組作る。式は正しく、条件だけがさいころで決まる。
///
/// 流す直前の電圧は本物のまま残し、流している間の電圧を [`crank::sli_15ah_crank`] の計算に
/// 置きかえる。1回ごとの測り直しのばらつき（2mVほど）は小さいので入れない。
pub fn made_up(pulses: &[Pulse], dice: &mut Dice) -> Vec<Pulse> {
    let limits = TEMPS_C.map(|t| missing_limit(pulses, t));
    let truth = Conditions::draw(dice, &limits, Vary::ALL).seen(pulses);
    truth
        .iter()
        .zip(pulses)
        .map(|(s, p)| Pulse { load_v: crank::predict_v(&crank::sli_15ah_crank(s.temperature_c), s), ..*p })
        .collect()
}

/// 差の大きさ (V)。5つの気温それぞれの、2〜11回目の平均の差を、二乗して平均し平方根をとる。
///
/// 条件は振らず、`pulses` の30回分に係数を合わせてから比べる。
pub fn gap_size_v(pulses: &[Pulse]) -> f64 {
    let one = simulate(pulses, Formula::Now, Vary::NONE, 1, 0);
    let gaps = TEMPS_C.map(|t| {
        compare(pulses, &one, near_full_at(t)).gap_v.middle
    });
    (gaps.iter().map(|g| g * g).sum::<f64>() / 5.0).sqrt()
}

/// 式が正しいとして、差の大きさが実測と同じかそれ以上になる割合（0〜1）。
///
/// 偽の測定を `worlds` 組作って数える。155回が独立でないことは、偽の測定にもそのまま入って
/// いるので、独立を仮定した検定の式を使わずに済む。
pub fn chance_if_right(worlds: usize, seed: u64) -> f64 {
    // 差の大きさは2〜11回目しか見ないので、12回目より後は計算しない
    let mut real = crank::pulses();
    real.retain(|p| p.count <= 11);
    let measured = gap_size_v(&real);
    let mut dice = Dice::new(seed);
    let reached =
        (0..worlds).filter(|_| gap_size_v(&made_up(&real, &mut dice)) >= measured).count();
    reached as f64 / worlds as f64
}

/// 平均。
fn mean(values: &[f64]) -> f64 { values.iter().sum::<f64>() / values.len() as f64 }

/// 標準偏差（個数−1で割るほう）。2個より少なければ、ばらつきは決まらないので0とする。
fn deviation(values: &[f64]) -> f64 {
    if values.len() < 2 { return 0.0; }
    let m = mean(values);
    (values.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (values.len() - 1) as f64).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    /// 2000通りの結果。何度も使うので、1度だけ計算して取っておく。
    fn now() -> &'static [Run] {
        static RESULT: OnceLock<Vec<Run>> = OnceLock::new();
        RESULT.get_or_init(|| simulate(&crank::pulses(), Formula::Now, Vary::ALL, RUNS, SEED))
    }

    /// 乱数の細かさだけを確かめればよいテストで使う、少ない通り数。
    const FEW: usize = 400;

    fn near(name: &str, written: f64, found: f64) {
        assert!((written - found).abs() <= 0.0101, "{name}: 書いた値 {written}、計算 {found:.4}");
    }

    #[test]
    fn dice_are_fair_and_repeatable() {
        let (mut a, mut b) = (Dice::new(1), Dice::new(1));
        let values: Vec<f64> = (0..20_000).map(|_| a.unit()).collect();
        assert!(values.iter().all(|x| *x > 0.0 && *x < 1.0 && *x == b.unit()));
        // 0〜1で同じ確からしさなら、平均は1/2、標準偏差は1/√12 = 0.289
        assert!((mean(&values) - 0.5).abs() < 0.01 && (deviation(&values) - 0.2887).abs() < 0.005);

        let normal: Vec<f64> = (0..20_000).map(|_| a.normal()).collect();
        assert!(mean(&normal).abs() < 0.02 && (deviation(&normal) - 1.0).abs() < 0.02);

        let weights: [f64; 10] = a.weights();
        assert!((weights.iter().sum::<f64>() - 10.0).abs() < 1e-9 && weights.iter().all(|w| *w > 0.0));
    }

    #[test]
    fn missing_charge_comes_only_from_the_rested_voltage() {
        let mut p = crank::pulses();
        let limits = TEMPS_C.map(|t| missing_limit(&p, t));
        for (written, found) in [0.0, 0.004, 0.025, 0.083, 0.120].iter().zip(limits) {
            assert!((written - found).abs() < 0.001, "書いた値 {written}、計算 {found}");
        }
        // 流した後の電圧を書きかえても、幅は変わらない。比べる相手を見て幅を決めていない証拠
        for one in &mut p { one.load_v = [0.0; 10]; }
        assert_eq!(limits, TEMPS_C.map(|t| missing_limit(&p, t)));
    }

    #[test]
    fn neighbouring_pulses_differ_by_only_2_millivolts() {
        // となり合う3回の「まん中 − 両どなりの平均」を見る。なめらかな変化は打ち消され、測り直しの
        // でこぼこだけが残る。でこぼこの標準偏差がσなら、v0 − 2·v1 + v2 の標準偏差は √6·σ になる
        let p = crank::pulses();
        for t in TEMPS_C {
            let v: Vec<f64> = p
                .iter()
                .filter(|p| p.temperature_c == t && p.count > 3)
                .map(|p| p.rest_v - p.load_v[9])
                .collect();
            let bumps: Vec<f64> = v.windows(3).map(|w| w[0] - 2.0 * w[1] + w[2]).collect();
            let sigma = deviation(&bumps) / 6f64.sqrt();
            assert!((0.001..0.0025).contains(&sigma), "{t}℃: {sigma:.4}");
        }
    }

    #[test]
    fn warming_starts_over_at_each_temperature() {
        let p = crank::pulses();
        let most = |cooling: f64| warming_k(&p, cooling).into_iter().fold(0.0, f64::max);
        assert!((14.0..16.0).contains(&most(COOLING_W_PER_M2K.0)), "{}", most(2.0));
        assert!(most(COOLING_W_PER_M2K.1) < 0.2);
        assert_eq!(most(f64::INFINITY), 0.0);
        for (one, warm) in p.iter().zip(warming_k(&p, 2.0)) {
            // 1回目の前は、まだ何も流していない。2回目からは必ず温まっている
            assert_eq!(warm == 0.0, one.count == 1, "{one:?}");
            // 1回で出る熱。直前の電圧から3Vほど下がり、200A×3秒なので2kJ前後
            assert!((1200.0..2600.0).contains(&heat_j(one)), "{}", heat_j(one));
        }
    }

    #[test]
    fn without_varying_it_is_the_published_formula() {
        // 何も振らなければ、公開している係数の組と同じ電圧になる（係数の丸めの分だけ違う）
        let p = crank::pulses();
        let one = simulate(&p, Formula::Now, Vary::NONE, 1, SEED);
        for (one, v) in p.iter().zip(&one[0].end_v) {
            let published = crank::predict_v(&crank::sli_15ah_crank(one.temperature_c), one)[9];
            assert!((published - v).abs() < 0.03, "{one:?} {published} {v}");
        }
    }

    #[test]
    fn refitted_values_stay_physical() {
        // 抵抗がマイナスになるような、ありえない組が混ざっていないこと
        for r in now() {
            let c = r.cold;
            assert!(c.lead_ohm > 0.0 && c.acid_ohm > 0.0 && c.used_up_ohm >= 0.0, "{c:?}");
        }
        let zero = now().iter().filter(|r| r.cold.used_up_ohm == 0.0).count();
        assert!(zero < RUNS / 100, "使うほど下がる分を0にした組が多い: {zero}");
    }

    #[test]
    fn tables_in_the_docs() {
        let p = crank::pulses();
        for (t, middle, low, high, inside) in [
            (25.0, -0.05, -0.09, 0.10, 9),
            (15.0, -0.15, -0.21, -0.06, 0),
            (5.0, -0.10, -0.22, -0.04, 0),
            (-5.0, -0.17, -0.51, 0.06, 8),
            (-15.0, 0.05, 0.03, 0.25, 4),
        ] {
            let c = compare(&p, now(), near_full_at(t));
            near(&format!("{t}℃の差"), middle, c.gap_v.middle);
            near(&format!("{t}℃の下の端"), low, c.gap_v.low);
            near(&format!("{t}℃の上の端"), high, c.gap_v.high);
            assert!(c.inside.abs_diff(inside) <= 1, "{t}℃: {}", c.inside);
        }
        for (t, inside, measured, middle, low, high) in [
            (25.0, 46, 0.61, 0.66, 0.56, 0.75),
            (15.0, 15, 0.64, 0.55, 0.46, 0.63),
            (5.0, 20, 0.58, 0.51, 0.42, 0.59),
            (-5.0, 21, 0.49, 0.41, 0.31, 0.51),
            (-15.0, 4, 0.27, 0.21, 0.13, 0.24),
        ] {
            let c = compare(&p, now(), |p| p.temperature_c == t && p.count > 1);
            assert!(c.inside.abs_diff(inside) <= 1, "{t}℃: {}", c.inside);
            near(&format!("{t}℃の実測のばらつき"), measured, c.measured_sd_v);
            near(&format!("{t}℃の計算のばらつき"), middle, c.calculated_sd_v.middle);
            near(&format!("{t}℃のばらつきの下の端"), low, c.calculated_sd_v.low);
            near(&format!("{t}℃のばらつきの上の端"), high, c.calculated_sd_v.high);
        }
        let all = compare(&p, now(), |p| p.count > 1);
        assert_eq!(all.count, 150);
        assert!(all.inside.abs_diff(106) <= 2, "{}", all.inside);

        let (within, most) = published_error(&p, 0.2);
        assert!(within.abs_diff(145) <= 1, "{within}");
        near("いちばん大きい外れ", 0.27, most);

        let before = simulate(&p, Formula::Before, Vary::ALL, FEW, SEED);
        assert!(compare(&p, &before, |p| p.count > 1).inside.abs_diff(30) <= 5);
        for (t, gap) in [(-5.0, -2.6), (-15.0, -3.6)] {
            let c = compare(&p, &before, near_full_at(t));
            assert!((c.gap_v.middle - gap).abs() < 0.06, "{t}℃: {}", c.gap_v.middle);
        }
    }

    #[test]
    fn mild_cold_is_too_low_however_the_conditions_are_varied() {
        // 結論を支えるところ。15℃と5℃では、2000通りの98%より多くで計算のほうが低い
        let p = crank::pulses();
        for t in [15.0, 5.0] {
            let c = compare(&p, now(), near_full_at(t));
            assert!(c.lower_share > 0.98, "{t}℃: {}", c.lower_share);
        }
        // −5℃は、2000通りの中に高いほうも混ざる。だから「外れている」とは書かない
        let c = compare(&p, now(), near_full_at(-5.0));
        assert!((0.8..0.97).contains(&c.lower_share), "{}", c.lower_share);
    }

    #[test]
    fn capacity_hardly_matters() {
        // 幅の根拠がない容量は、振っても振らなくても結論が変わらないことを確かめておく
        let p = crank::pulses();
        let fixed =
            simulate(&p, Formula::Now, Vary { capacity: false, ..Vary::ALL }, RUNS / 2, SEED);
        for t in TEMPS_C {
            let gap = |runs: &[Run]| compare(&p, runs, near_full_at(t)).gap_v.middle;
            assert!((gap(now()) - gap(&fixed)).abs() < 0.01, "{t}℃");
        }
    }

    #[test]
    fn unknown_charge_decides_the_width_at_minus_5() {
        let p = crank::pulses();
        let [coefficients, charge, warming, capacity] = one_at_a_time(&p).map(|(_, runs)| {
            TEMPS_C.map(|t| {
                let gap = compare(&p, &runs, near_full_at(t)).gap_v;
                gap.high - gap.low
            })
        });
        for k in 0..5 {
            let others = [charge[k], warming[k], capacity[k]].into_iter().fold(0.0, f64::max);
            // −5℃（3番）だけは残量が、ほかの気温は係数が、いちばん広い
            assert_eq!(coefficients[k] > others, k != 3, "{}℃", TEMPS_C[k]);
        }
        assert!(charge[3] > 2.0 * coefficients[3]);
    }

    #[test]
    fn the_width_is_about_right_when_the_formula_is_right() {
        // 式から作った偽の測定なら、95%の幅に、ほぼ95%が入るはず。20組で見る
        let real = crank::pulses();
        let mut dice = Dice::new(7);
        let (mut inside, mut count) = (0, 0);
        for _ in 0..20 {
            let made = made_up(&real, &mut dice);
            let c = compare(
                &made, &simulate(&made, Formula::Now, Vary::ALL, 100, SEED), |p| p.count > 1,
            );
            inside += c.inside;
            count += c.count;
        }
        let share = inside as f64 / count as f64;
        assert!((0.88..=1.0).contains(&share), "{share}");
    }

    #[test]
    fn the_gap_is_rare_when_the_formula_is_right() {
        near("差の大きさ", 0.14, gap_size_v(&crank::pulses()));
        let share = chance_if_right(1000, SEED);
        assert!((0.002..0.025).contains(&share), "{share}");
    }

    #[test]
    fn formula_error_estimated_without_the_unused_temperatures_covers_them() {
        // 合わせに使った測定だけで見積もった式の外れを足すと、使っていない気温も幅に入る
        let p = crank::pulses();
        let error = left_out_error_v(&p);
        near("5℃を抜いたときの外れ", -0.21, error);
        let runs = simulate(
            &p, Formula::Now, Vary { formula_error_v: error.abs(), ..Vary::ALL }, FEW, SEED,
        );
        let c = compare(&p, &runs, |p| p.count > 1 && !FIT_TEMPS_C.contains(&p.temperature_c));
        assert_eq!((c.inside, c.count), (61, 61));
    }
}
