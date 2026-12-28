//! 公開ページ `web/measured.html` と `web/spread.html` に埋める数字を作る。
//!
//! ページのグラフは、ここで計算した結果をそのまま描く。ページの側に式を書き写すと、片方だけ
//! 直したときに食い違うため。係数やデータを変えたら、次の順で作り直す。
//!
//! 1. 下の表のコマンドの出力（1行）をコピーする
//! 2. ページの `const DATA =` の行を、その1行に置きかえる
//!
//! | ページ | コマンド | 作る関数 |
//! |---|---|---|
//! | `web/measured.html` | `cargo run --example measured_page` | [`page_data`] |
//! | `web/spread.html` | `cargo run --release --example spread_page` | [`spread_data`] |
//!
//! 置きかえを忘れると、テスト `the_pages_hold_the_same_numbers` が失敗して気づける。

use super::crank;
use super::spread::{self, Formula, Part, Vary, PARTS, RUNS, SEED, TEMPS_C};
use super::*;

/// ページに埋める数字を、JSONの1行で返す。
///
/// 依存を増やさないため、JSONは文字列をつないで作る。中身は数と配列だけなので、
/// 記号のエスケープは要らない。
///
/// | 名前 | 中身 |
/// |---|---|
/// | `gitt` | 密閉型17Ah、電池1の休み休みの放電。`t` は時間 (h) |
/// | `runs` | 密閉型17Ah、一定電流の放電7回。`ah` は取り出した量 (Ah) |
/// | `agm` | 車載AGM 92Ah、残量50〜80%で平均した `[電流 (A), 測った分極 (mV), 比例の式, 伸びが鈍る式]` |
/// | `crank` | 始動用15Ah、気温ごとの200A・3秒 |
/// | `rated` | 27℃を1とした、0℃と−18℃の始動電流。`all` が36機種の公称値、`d` と `f` が計算 |
///
/// `gitt`、`runs`、`crank` は、どれも `v` が実測、`d` が直す前の式、`f` が直した式の電圧 (V)。
/// 放電では、2つの式を同じ測定に合わせてある。始動では、25℃の抵抗と分極がほぼ同じになる
/// 係数で、寒さの式だけを替えてある。
pub fn page_data() -> String {
    format!(
        "{{\"gitt\":{},\"runs\":[{}],\"agm\":[{}],\"crank\":[{}],\"rated\":{}}}",
        gitt_json(),
        constant_current_runs().iter().map(|run| run_json(run)).collect::<Vec<_>>().join(","),
        agm_json(),
        [25.0, 15.0, 5.0, -5.0, -15.0].map(crank_json).join(","),
        rated_json(),
    )
}

/// 数の並びを `[1.234,5.678]` の形にする。小数は `digits` 桁。
fn list(values: impl IntoIterator<Item = f64>, digits: usize) -> String {
    let texts: Vec<String> = values.into_iter().map(|x| format!("{x:.digits$}")).collect();
    format!("[{}]", texts.join(","))
}

/// 休み休みの放電（電池1）。`rms` は `[直す前, 直した式]` のずれ (mV)。
fn gitt_json() -> String {
    let samples = parse(data::GITT_BATTERY1);
    let before = replay(&vrla_17ah_proportional(), 1.0, &samples);
    let after = replay(&vrla_17ah(), 1.0, &samples);
    let rms = |v: &[f64]| rms_error_v(v, &samples, 0.0) * 1e3;
    format!(
        "{{\"rms\":{},\"t\":{},\"v\":{},\"d\":{},\"f\":{}}}",
        list([rms(&before), rms(&after)], 0),
        list(samples.iter().map(|s| s.t_s / 3600.0), 3),
        list(samples.iter().map(|s| s.voltage_v), 3),
        list(before.iter().copied(), 3),
        list(after.iter().copied(), 3),
    )
}

/// 一定電流の放電1回分。始めの残量は、係数の組ごとに最初の2時間だけで決める。
/// `rms` は、そのあと9割を出し終わるまでのずれ (mV)。
fn run_json(run: &[Sample]) -> String {
    let one = |p: &BatteryParams| {
        let soc = initial_soc_from_start(p, run, 7200.0);
        let part = first_part(run, 0.9);
        let rms = rms_error_v(&replay(p, soc, part), part, 7200.0) * 1e3;
        (rms, replay(p, soc, run))
    };
    let (rms_before, before) = one(&vrla_17ah_proportional());
    let (rms_after, after) = one(&vrla_17ah());
    format!(
        "{{\"a\":{:.1},\"rms\":{},\"ah\":{},\"v\":{},\"d\":{},\"f\":{}}}",
        mean_current_a(run),
        list([rms_before, rms_after], 0),
        list(discharged_ah(run), 2),
        list(run.iter().map(|s| s.voltage_v), 3),
        list(before, 3),
        list(after, 3),
    )
}

/// 車載AGMの分極の電圧。電流が小さい順。残量の違う4行を平均する。
fn agm_json() -> String {
    let rows = pulse_rows();
    [5.0, 10.0, 25.0, 50.0, 100.0]
        .map(|amps| {
            let same: Vec<&PulseRow> = rows.iter().filter(|r| r.current_a == amps).collect();
            let ohm = same.iter().map(|r| r.short_ohm + r.long_ohm).sum::<f64>() / same.len() as f64;
            let calculated = |p: BatteryParams| {
                let ohm = p.polarization_fast_resistance_ohm + p.polarization_resistance_ohm;
                p.settled_polarization_v(amps, ohm) * 1e3
            };
            let sets = [agm_92ah_proportional(), agm_92ah()].map(calculated);
            list([amps, amps * ohm * 1e3, sets[0], sets[1]], 0)
        })
        .join(",")
}

/// 始動の1つの気温。
///
/// - `rest`, `v`, `d`, `f`: 満充電に近い2〜11回目の平均。流す直前と、流している間の10点。
/// - `ah`, `ev`, `ed`, `ef`: 1回ごとの、それまでに使った量と3秒後の電圧。
fn crank_json(temperature_c: f64) -> String {
    let all: Vec<crank::Pulse> =
        crank::pulses().into_iter().filter(|p| p.temperature_c == temperature_c).collect();
    let near: Vec<&crank::Pulse> = all.iter().filter(|p| p.is_near_full()).collect();
    let after = crank::sli_15ah_crank(temperature_c);
    let before = crank::sli_15ah_before(temperature_c);

    // 1回ごとの10点を、時刻をそろえて平均する
    let mean = |curve: &dyn Fn(&crank::Pulse) -> [f64; 10]| {
        let curves: Vec<[f64; 10]> = near.iter().map(|p| curve(p)).collect();
        list((0..10).map(|i| curves.iter().map(|c| c[i]).sum::<f64>() / near.len() as f64), 3)
    };
    format!(
        "{{\"temp\":{temperature_c},\"rest\":{:.3},\"v\":{},\"d\":{},\"f\":{},\
         \"ah\":{},\"ev\":{},\"ed\":{},\"ef\":{}}}",
        near.iter().map(|p| p.rest_v).sum::<f64>() / near.len() as f64,
        mean(&|p| p.load_v),
        mean(&|p| crank::predict_v(&before, p)),
        mean(&|p| crank::predict_v(&after, p)),
        list(all.iter().map(|p| p.before_ah), 2),
        list(all.iter().map(|p| p.load_v[9]), 3),
        list(all.iter().map(|p| crank::predict_v(&before, p)[9]), 3),
        list(all.iter().map(|p| crank::predict_v(&after, p)[9]), 3),
    )
}

/// 気温3つでの始動電流の比。`[0℃, −18℃]` の組。
fn rated_json() -> String {
    let pair = |r: [f64; 2]| list(r, 3);
    format!(
        "{{\"all\":[{}],\"d\":{},\"f\":{}}}",
        rated::rated_ratios().into_iter().map(pair).collect::<Vec<_>>().join(","),
        pair(rated::calculated_ratios(crank::sli_15ah_before)),
        pair(rated::calculated_ratios(crank::sli_15ah_crank)),
    )
}

/// `web/spread.html`（条件を2000通り振った計算と、実測の比べ）に埋める数字を、JSONの1行で返す。
///
/// | 名前 | 中身 |
/// |---|---|
/// | `now` | いまの式。気温ごとの1回ごとの幅と、まとめ |
/// | `before` | 直す前の式。気温ごとのまとめだけ |
/// | `groups` | 幅に入った回数。`[入った回数, 回数]` を、合わせに使った30回、同じ気温の12回目以降、使っていない気温の順に |
/// | `width` | 1つだけ振ったときの、差の幅の広さ (V)。係数、残量、液の温度、容量の順に、気温5つずつ |
/// | `missing` | 残量を振る上限（％） |
/// | `published` | 公開している式の外れ。`[0.2V以内の回数, いちばん大きい外れ (V)]` |
/// | `ifright` | `[差の大きさ (V), 式が正しいときにそこまで届く割合（％）, 5℃を抜いて当てたときの外れ (V)]` |
///
/// 気温ごとのまとめ `parts` は [`PARTS`] の順で、1つが次の並び。該当する回がなければ `null`。
///
/// - `n`, `inside`: 回数と、95%の幅に入った回数
/// - `gap`: 計算−実測の平均 (V)。`[下の端, 真ん中, 上の端]`
/// - `lower`: 計算のほうが低かった割合（％）
/// - `sd`: 1回ごとのばらつき (V)。`[実測, 計算の下の端, 真ん中, 上の端]`
pub fn spread_data() -> String {
    let p = crank::pulses();
    let now = spread::simulate(&p, Formula::Now, Vary::ALL, RUNS, SEED);
    let before = spread::simulate(&p, Formula::Before, Vary::ALL, RUNS, SEED);

    let fitted = |p: &crank::Pulse| crank::FIT_TEMPS_C.contains(&p.temperature_c);
    let group = |keep: &dyn Fn(&crank::Pulse) -> bool| {
        let c = spread::compare(&p, &now, keep);
        format!("[{},{}]", c.inside, c.count)
    };
    let width = spread::one_at_a_time(&p).map(|(_, runs)| {
        let one = TEMPS_C.map(|t| {
            let gap = spread::compare(&p, &runs, spread::near_full_at(t)).gap_v;
            gap.high - gap.low
        });
        list(one, 2)
    });
    let (within, most) = spread::published_error(&p, 0.2);
    format!(
        "{{\"now\":[{}],\"before\":[{}],\"groups\":[{}],\"width\":[{}],\"missing\":{},\
         \"published\":[{within},{most:.2}],\"ifright\":{}}}",
        TEMPS_C.map(|t| format!("{{{},{}}}", bands_json(&p, &now, t), parts_json(&p, &now, t))).join(","),
        TEMPS_C.map(|t| format!("{{{}}}", parts_json(&p, &before, t))).join(","),
        [
            group(&|p| fitted(p) && Part::NearFull.holds(p)),
            group(&|p| fitted(p) && Part::Later.holds(p)),
            group(&|p| !fitted(p) && Part::All.holds(p)),
        ]
        .join(","),
        width.join(","),
        list(TEMPS_C.map(|t| spread::missing_limit(&p, t) * 100.0), 1),
        list(
            [
                spread::gap_size_v(&p),
                spread::chance_if_right(5000, SEED) * 100.0,
                spread::left_out_error_v(&p),
            ],
            2,
        ),
    )
}

/// 1つの気温の、2回目以降の1回ごと。`ah` はそれまでに使った量、`v` は実測の3秒後の電圧、
/// `lo`, `mid`, `hi` は計算の2.5%、50%、97.5%の電圧 (V)。
fn bands_json(p: &[crank::Pulse], runs: &[spread::Run], temperature_c: f64) -> String {
    let bands = spread::bands(runs);
    let chosen: Vec<usize> = (0..p.len())
        .filter(|&i| p[i].temperature_c == temperature_c && Part::All.holds(&p[i]))
        .collect();
    let pick = |f: &dyn Fn(usize) -> f64, digits| list(chosen.iter().map(|&i| f(i)), digits);
    format!(
        "\"temp\":{temperature_c},\"ah\":{},\"v\":{},\"lo\":{},\"mid\":{},\"hi\":{}",
        pick(&|i| p[i].before_ah, 2),
        pick(&|i| p[i].load_v[9], 3),
        pick(&|i| bands[i].low, 3),
        pick(&|i| bands[i].middle, 3),
        pick(&|i| bands[i].high, 3),
    )
}

/// 1つの気温のまとめ。並びは [`PARTS`]。
fn parts_json(p: &[crank::Pulse], runs: &[spread::Run], temperature_c: f64) -> String {
    let parts = PARTS.map(|part| {
        let c = spread::compare(p, runs, |p| p.temperature_c == temperature_c && part.holds(p));
        if c.count == 0 { return "null".to_string(); }
        let (gap, sd) = (c.gap_v, c.calculated_sd_v);
        format!(
            "{{\"n\":{},\"inside\":{},\"gap\":{},\"lower\":{:.0},\"sd\":{}}}",
            c.count, c.inside, list([gap.low, gap.middle, gap.high], 3), c.lower_share * 100.0,
            list([c.measured_sd_v, sd.low, sd.middle, sd.high], 3),
        )
    });
    format!("\"parts\":[{}]", parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 文字列の中の数だけを、出てくる順に拾う。
    fn numbers(text: &str) -> Vec<f64> {
        text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .filter_map(|x| x.parse().ok())
            .collect()
    }

    /// ページの `const DATA =` の行と、いま計算した数字が同じか。
    ///
    /// 計算する機械が変わると、最後の桁の丸めが1つずれることがある。そこまでは同じとみなす。
    /// 整数で書いた数のうち、大きさが `whole` を超えるもの（mV、回数、％）は1まで、ほかは
    /// 小数3桁まで。
    fn same_numbers(page: &str, now: &str, whole: f64, command: &str) {
        let line = page.lines().find(|l| l.starts_with("const DATA = ")).expect("DATAの行");
        let (written, now) = (numbers(line), numbers(now));
        assert_eq!(written.len(), now.len(), "数の個数が違う。{command} で作り直すこと");
        for (w, n) in written.iter().zip(&now) {
            let last_digit = if w.fract() == 0.0 && w.abs() > whole { 1.0 } else { 0.0015 };
            assert!((w - n).abs() <= last_digit, "ページ {w}、計算 {n}。{command} で作り直すこと");
        }
    }

    #[test]
    fn the_pages_hold_the_same_numbers() {
        let measured = include_str!("../../../../web/measured.html");
        same_numbers(measured, &page_data(), 20.0, "measured_page");
        let spread = include_str!("../../../../web/spread.html");
        same_numbers(spread, &spread_data(), 0.0, "spread_page");
    }
}
