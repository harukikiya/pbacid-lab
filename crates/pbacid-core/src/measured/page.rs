//! 公開ページ `web/measured.html` に埋める数字を作る。
//!
//! ページのグラフは、ここで計算した結果をそのまま描く。ページの側に式を書き写すと、片方だけ
//! 直したときに食い違うため。係数やデータを変えたら、次の順で作り直す。
//!
//! 1. `cargo run --example measured_page` の出力（1行）をコピーする
//! 2. `web/measured.html` の `const DATA =` の行を、その1行に置きかえる
//!
//! 置きかえを忘れると、テスト `the_page_holds_the_same_numbers` が失敗して気づける。

use super::crank;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 文字列の中の数だけを、出てくる順に拾う。
    fn numbers(text: &str) -> Vec<f64> {
        text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .filter_map(|x| x.parse().ok())
            .collect()
    }

    #[test]
    fn the_page_holds_the_same_numbers() {
        let page = include_str!("../../../../web/measured.html");
        let line = page.lines().find(|l| l.starts_with("const DATA = ")).expect("DATAの行");
        let (written, now) = (numbers(line), numbers(&page_data()));
        assert_eq!(written.len(), now.len(), "数の個数が違う。measured_page で作り直すこと");
        for (w, n) in written.iter().zip(&now) {
            // 計算する機械が変わると、最後の桁の丸めが1つずれることがある。そこまでは同じとみなす。
            // 20より大きい整数は、1mV刻みで書いたずれの大きさ。ほかは小数3桁まで
            let last_digit = if w.fract() == 0.0 && w.abs() > 20.0 { 1.0 } else { 0.0015 };
            assert!((w - n).abs() <= last_digit, "ページ {w}、計算 {n}。measured_page で作り直すこと");
        }
    }
}
