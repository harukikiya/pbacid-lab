//! 図1「電圧の戻り」: 電流を止めても、電圧はすぐに戻らない。
//!
//! 左（スマホでは上）は、極板2枚のあいだの電解液。右（下）は端子電圧。どちらも同じ時刻を見せる。
//!
//! ## 濃さを等高線で塗る
//!
//! マスを1つずつ塗ると、1コマで1800個の四角が要り、ファイルが大きくなりすぎる。かわりに、
//! 「この比重より濃い所」の形を、薄いほうから順に重ねて塗る。
//!
//! この図の条件では、どの横位置でも下ほど濃い。だから「比重がcより濃い所」は、どの横位置でも
//! 「底から高さhまで」になり、高さhを左から右へ結ぶ1本の線で形が決まる。

use super::numbers::{Relax, Volt, END_MIN, FLOW_A, FLOW_MIN, PHOTO_MIN, SHAPE};
use super::svg::{n, path, simplify, Anchor, Clock, Figure, Plot, Theme};
use super::Width;

/// 90分を12秒で見せ、終わりで3秒止まる。
const CLOCK: Clock = Clock { wait_s: 1.0, min_per_s: 7.5, loop_s: 16.0 };
/// 色の両端の比重。
const THIN: f64 = 1.17;
const THICK: f64 = 1.25;
/// 等高線の間隔（比重）。
const CONTOUR: f64 = 0.005;

struct Place {
    w: f64,
    h: f64,
    title: &'static [&'static str],
    title_px: f64,
    px: f64,
    /// 電解液の、左上と大きさ。両側に極板がつく。
    acid: (f64, f64, f64, f64),
    plate_w: f64,
    plot: (f64, f64, f64, f64),
}

fn place(width: Width) -> Place {
    match width {
        Width::Narrow => Place {
            w: 342.0, h: 532.0, title: &["止めても、電圧は", "すぐ戻らない"], title_px: 27.0, px: 14.5,
            acid: (28.0, 126.0, 286.0, 132.0), plate_w: 20.0, plot: (52.0, 370.0, 284.0, 130.0),
        },
        Width::Mid => Place {
            w: 560.0, h: 346.0, title: &["止めても、電圧はすぐ戻らない"], title_px: 28.0, px: 16.0,
            acid: (22.0, 118.0, 196.0, 138.0), plate_w: 18.0, plot: (300.0, 130.0, 252.0, 182.0),
        },
        Width::Wide => Place {
            w: 838.0, h: 372.0, title: &["止めても、電圧はすぐ戻らない"], title_px: 32.0, px: 16.0,
            acid: (28.0, 126.0, 300.0, 156.0), plate_w: 24.0, plot: (442.0, 138.0, 388.0, 200.0),
        },
    }
}

pub fn draw(relax: &Relax, width: Width, t: &Theme) -> String {
    let p = place(width);
    let mut f = Figure::new(p.w, p.h);
    for (i, line) in p.title.iter().enumerate() {
        f.text(0.0, p.title_px * (1.0 + 1.22 * i as f64), p.title_px, t.ink, Anchor::Start, "class=\"b\"", line);
    }
    let below_title = p.title_px * (1.0 + 1.22 * (p.title.len() - 1) as f64);
    f.text(0.0, below_title + p.px * 1.75, p.px, t.soft, Anchor::Start, "",
        &format!("{FLOW_A}Aを{FLOW_MIN}分流して止めた、電池の中と電圧"));
    circuit(&mut f, &p, t);
    electrolyte(&mut f, relax, &p, t);
    chart(&mut f, relax, &p, t);
    let (stop, end) = (relax.at(FLOW_MIN), relax.at(END_MIN));
    f.finish(&format!("止めた直後は{:.2}V、60分後は{:.2}V", stop.terminal, end.terminal))
}

/// 極板と、電流を流す回路。流しているあいだだけランプがつく。
/// 止まった絵では、回路の場所に「流す前」などの字を置くので、回路は出さない。
fn circuit(f: &mut Figure, p: &Place, t: &Theme) {
    let (x, y, w, h) = p.acid;
    let top = y - 24.0; // 電線の高さ
    let (left, right, middle) = (x - p.plate_w / 2.0, x + w + p.plate_w / 2.0, x + w / 2.0);
    let r = p.px * 0.62;
    f.add(&format!(
        "<path class=\"motion\" d=\"M{} {}V{}H{}M{} {}H{}V{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
        n(left), n(y), n(top), n(middle - r), n(middle + r), n(top), n(right), n(y), t.soft,
    ));
    for (plate_x, color) in [(x - p.plate_w, t.lead), (x + w, t.oxide)] {
        f.add(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"2\" fill=\"{color}\"/>", n(plate_x), n(y - 4.0), n(p.plate_w), n(h + 8.0)));
    }
    let lamp = |class: &str, fill: &str, stroke: &str| format!(
        "<circle{class} cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"2\"/>",
        n(middle), n(top), n(r),
    );
    f.add(&lamp(" class=\"motion\"", "none", t.soft));
    f.add(&lamp(" class=\"motion flowing\" opacity=\"0\"", t.hot, t.hot));
    f.text(middle + r + 6.0, top + p.px * 1.2, p.px, t.hot, Anchor::Start, "class=\"b motion flowing\" opacity=\"0\"", &format!("{FLOW_A}A"));
    f.text(middle + r + 6.0, top + p.px * 1.2, p.px, t.soft, Anchor::Start, "class=\"motion resting\"", "切");
    f.show_between("flowing", CLOCK.loop_s, CLOCK.s(0.0), CLOCK.s(FLOW_MIN));
    f.animate("resting", CLOCK.loop_s, &[
        (0.0, "opacity:1".into()), (CLOCK.s(0.0), "opacity:1".into()), (CLOCK.s(0.0) + 0.01, "opacity:0".into()),
        (CLOCK.s(FLOW_MIN), "opacity:0".into()), (CLOCK.s(FLOW_MIN) + 0.01, "opacity:1".into()), (CLOCK.loop_s, "opacity:1".into()),
    ]);
    let name_y = y + h + 4.0 + p.px * 1.25;
    f.text(x - p.plate_w, name_y, p.px, t.soft, Anchor::Start, "", "負極");
    f.text(x + w + p.plate_w, name_y, p.px, t.soft, Anchor::End, "", "正極");
}

/// 電解液の濃さ。
fn electrolyte(f: &mut Figure, relax: &Relax, p: &Place, t: &Theme) {
    let (x, y, w, h) = p.acid;

    // 動く絵: 時刻ごとの絵を下から重ね、次の絵を少しずつ濃く出す。すると、あいだの時刻の色は
    // 前後の色を混ぜたものになる
    f.add("<g class=\"motion\">");
    for (i, photo) in relax.photos.iter().enumerate() {
        // 動きが使えない環境では、止めた瞬間の絵で止まって見えるようにする
        let seen = if PHOTO_MIN[i] <= FLOW_MIN { 1 } else { 0 };
        f.add(&format!("<g class=\"p{i}\" opacity=\"{seen}\">{}</g>", contours(photo, (x, y, w, h), t)));
        if i == 0 { continue; }
        let css = |on: u8| format!("opacity:{on}");
        f.animate(&format!("p{i}"), CLOCK.loop_s, &[
            (0.0, css(0)), (CLOCK.s(PHOTO_MIN[i - 1]), css(0)), (CLOCK.s(PHOTO_MIN[i]), css(1)),
            (CLOCK.back_s(), css(1)), (CLOCK.loop_s, css(0)),
        ]);
    }
    f.add("</g>");

    // 止まった絵: 流す前、止めた瞬間、60分後を横に並べる。あいだに極板を細く描く
    f.add("<g class=\"still\">");
    let gap = 14.0;
    let part = (w - gap * 2.0) / 3.0;
    for (i, (min, words)) in [(0.0, "流す前"), (FLOW_MIN, "直後"), (END_MIN, "60分後")].into_iter().enumerate() {
        let photo = PHOTO_MIN.iter().position(|m| *m == min).expect("写しとった時刻");
        let part_x = x + (part + gap) * i as f64;
        f.add(&contours(&relax.photos[photo], (part_x, y, part, h), t));
        f.text(part_x + part / 2.0, y - 7.0, p.px, t.ink, Anchor::Middle, "", words);
        if i == 2 { continue; }
        for (plate_x, color) in [(part_x + part, t.oxide), (part_x + part + gap - 5.0, t.lead)] {
            f.add(&format!("<rect x=\"{}\" y=\"{}\" width=\"5\" height=\"{}\" fill=\"{color}\"/>", n(plate_x), n(y), n(h)));
        }
    }
    f.add("</g>");

    // 下の説明
    let words_y = y + h + 4.0 + p.px * 1.25;
    let middle = x + w / 2.0;
    f.text(middle, words_y, p.px, t.ink, Anchor::Middle, "class=\"b still\"", "上下の差は残る");
    let scenes = [
        (0.0, 0.0, "硫酸はむらなし"),
        (0.0, FLOW_MIN, "極板の横が薄まる"),
        (FLOW_MIN, 62.0, "左右がならされる"),
        (62.0, END_MIN, "上下の差は残る"),
    ];
    for (i, (from, to, words)) in scenes.into_iter().enumerate() {
        let from_s = if i == 0 { 0.0 } else { CLOCK.s(from) };
        let to_s = if i == scenes.len() - 1 { CLOCK.loop_s } else { CLOCK.s(to) };
        let hide = if i == 1 { "" } else { " opacity=\"0\"" };
        f.text(middle, words_y, p.px, t.ink, Anchor::Middle, &format!("class=\"b motion s{i}\"{hide}"), words);
        f.show_between(&format!("s{i}"), CLOCK.loop_s, from_s, to_s);
    }

    // 色の見方
    let bar_y = words_y + p.px * 0.95;
    let bar_x = x + w / 2.0 - w * 0.2;
    f.add(&format!(
        "<defs><linearGradient id=\"scale\"><stop stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs>\
         <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"10\" rx=\"2\" fill=\"url(#scale)\" stroke=\"{}\"/>",
        t.acid_color(THICK, THIN, THICK), t.acid_color(THIN, THIN, THICK), n(bar_x), n(bar_y), n(w * 0.4), t.line,
    ));
    let words_y = bar_y + 5.0 + p.px * 0.35;
    f.text(bar_x - 6.0, words_y, p.px, t.soft, Anchor::End, "", &format!("比重{THICK:.2}"));
    f.text(bar_x + w * 0.4 + 6.0, words_y, p.px, t.soft, Anchor::Start, "", &format!("{THIN:.2}"));
}

/// 1コマぶんの等高線。`(x, y, w, h)` の四角を塗る。
fn contours(photo: &[f64], (x, y, w, h): (f64, f64, f64, f64), t: &Theme) -> String {
    let (nx, ny) = (SHAPE.nx, SHAPE.ny);
    let column = |i: usize| -> Vec<f64> { (0..ny).map(|j| photo[j * nx + i]).collect() };
    let columns: Vec<_> = (0..nx).map(column).collect();
    // 「下ほど濃い」が成り立たないと、この塗り方は間違った絵になる
    for c in &columns {
        assert!(c.windows(2).all(|pair| pair[1] <= pair[0] + 2e-4), "下ほど濃くない所がある");
    }
    let lowest = photo.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = photo.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let level = |k: usize| THIN + CONTOUR * k as f64;
    let count = ((THICK - THIN) / CONTOUR).round() as usize;
    assert!(lowest >= THIN && highest <= THICK, "比重が色の両端を超えた: {lowest} {highest}");

    // いちばん薄い所の色で、まず全部を塗る。底だけ少し手前で止めるのは、上に重ねる形と底の線が
    // そろうと、重なりの境目に下の色が細くにじむため
    let start = (0..count).rfind(|k| level(*k) <= lowest).expect("両端の中にある");
    let color = |k: usize| t.acid_color(level(k) + CONTOUR / 2.0, THIN, THICK);
    let mut out = format!("<path d=\"M{} {}h{}v{}h-{}z\" fill=\"{}\"/>", n(x), n(y), n(w), n(h - 0.6), n(w), color(start));
    for k in start + 1..count {
        if level(k) > highest { break; }
        // 各列で、濃さが level(k) を下回る高さ（0が底、1が上）
        let heights: Vec<f64> = columns.iter().map(|c| height_above(c, level(k))).collect();
        let spot = |i: usize, up: f64| (x + w * (i as f64 + 0.5) / nx as f64, y + h * (1.0 - up));
        let mut line = vec![(x, spot(0, heights[0]).1)];
        line.extend(heights.iter().enumerate().map(|(i, up)| spot(i, *up)));
        line.push((x + w, spot(nx - 1, heights[nx - 1]).1));
        out += &format!("<path d=\"{}V{}H{}z\" fill=\"{}\"/>", path(&simplify(&line, 0.2)), n(y + h), n(x), color(k));
    }
    out
}

/// 下から積んだ1列で、`level` より濃いのは高さの何割までか。
fn height_above(column: &[f64], level: f64) -> f64 {
    let ny = column.len() as f64;
    match column.iter().position(|c| *c <= level) {
        Some(0) => 0.0,
        None => 1.0,
        // マスの真ん中どうしのあいだを、まっすぐつないで求める
        Some(j) => (j as f64 - 0.5 + (column[j - 1] - level) / (column[j - 1] - column[j])) / ny,
    }
}

fn chart(f: &mut Figure, relax: &Relax, p: &Place, t: &Theme) {
    let (x, y, w, h) = p.plot;
    let plot = Plot { x, y, w, h, end_min: END_MIN, low_v: 12.0, high_v: 12.6 };
    // 流している時間の帯
    let (stop_x, _) = plot.at(FLOW_MIN, 12.0);
    f.add(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" opacity=\".12\"/>", n(x), n(y), n(stop_x - x), n(h), t.hot));
    plot.volt_ticks(f, t, p.px, &[12.1, 12.3, 12.5]);
    plot.time_ticks(f, t, p.px, &[(0.0, "0分"), (FLOW_MIN, "30分"), (60.0, "60分"), (END_MIN, "90分")]);

    // 落ち着いたときの電圧
    let ocv: Vec<_> = relax.volts.iter().map(|v| plot.at(v.min, v.ocv)).collect();
    f.add(&format!(
        "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"6 4\"/>",
        path(&simplify(&ocv, 0.2)), t.soft,
    ));
    let (_, ocv_y) = plot.at(END_MIN, relax.at(END_MIN).ocv);
    f.text(x + w, ocv_y - p.px * 0.55, p.px, t.soft, Anchor::End, "", "落ち着く先（OCV）");

    // 端子電圧。1分ごとの点のうち、変わり方がゆるい所は5分ごとに間引く
    let keep = |v: &&Volt| v.min < 2.0 || (v.min - FLOW_MIN).abs() < 10.0 || v.min % 5.0 == 0.0;
    let points: Vec<_> = relax.volts.iter().filter(keep).map(|v| (v.min, v.terminal)).collect();
    plot.growing_line(f, &CLOCK, &points, t.ink, "volt");

    f.text(x + 6.0, y + h - 7.0, p.px, t.hot, Anchor::Start, "class=\"b\"", &format!("{FLOW_A}A"));
    let (_, note_y) = plot.at(FLOW_MIN, relax.at(FLOW_MIN).terminal);
    f.text(stop_x + 14.0, note_y, p.px, t.ink, Anchor::Start, "class=\"b\"",
        &format!("ほぼ戻るまで{:.0}分", relax.minutes_to_settle(0.005)));

    let read_y = y - p.px * 0.75;
    f.text(x, read_y, p.px, t.soft, Anchor::Start, "", "端子電圧");
    let mut reading = |class: &str, when: &str, volt: &str| {
        f.text(x + p.px * 4.4, read_y, p.px * 1.25, t.ink, Anchor::Start, &format!("class=\"b {class}\""), &format!("{volt}V"));
        f.text(x + w, read_y, p.px, t.soft, Anchor::End, &format!("class=\"{class}\""), when);
    };
    let (stop, end) = (relax.at(FLOW_MIN), relax.at(END_MIN));
    reading("still", "", &format!("{:.2}→{:.2}", stop.terminal, end.terminal));
    // 流しているあいだは6分ごと、止めてからは5分ごとに出す
    let mut readings = vec![(0.0, "流す前".to_string(), relax.volts[0].terminal)];
    readings.extend([1.0, 6.0, 12.0, 18.0, 24.0].map(|m| (m, format!("流して{m}分"), relax.at(m).terminal)));
    readings.push((FLOW_MIN, "止めた直後".into(), stop.terminal));
    readings.extend((1..=12).map(|i| f64::from(i) * 5.0).map(|m| (FLOW_MIN + m, format!("止めて{m}分"), relax.at(FLOW_MIN + m).terminal)));
    assert_eq!(readings.last().map(|r| r.2), Some(end.terminal));
    for (i, (_, when, volt)) in readings.iter().enumerate() {
        let hide = if when == "止めた直後" { "" } else { "\" opacity=\"0" };
        reading(&format!("motion r{i}{hide}"), when, &format!("{volt:.2}"));
    }
    for (i, (min, _, _)) in readings.iter().enumerate() {
        let from = if i == 0 { 0.0 } else { CLOCK.s(*min) };
        let to = readings.get(i + 1).map_or(CLOCK.back_s(), |next| CLOCK.s(next.0));
        f.show_between(&format!("r{i}"), CLOCK.loop_s, from, to);
    }
}
