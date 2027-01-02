//! 図2「弱いセル」: 6つのうち1つだけ容量が小さいと、残りがあるのに使えなくなる。
//!
//! 左（スマホでは上）は6つのセルの残量、右（下）は端子電圧。どちらも同じ時刻を見せる。

use super::numbers::{Weak, WEAK_RATIO};
use super::svg::{n, Anchor, Clock, Figure, Plot, Theme};
use super::Width;

/// 120分を10秒で見せ、終わりで4秒止まる。
const CLOCK: Clock = Clock { wait_s: 1.0, min_per_s: 12.0, loop_s: 15.0 };
/// 放電を終える電圧 (V)。
const CUTOFF_V: f64 = pbacid_core::patterns::weak_cell::CUTOFF_V;

/// 並べ方ごとの寸法。
struct Place {
    w: f64,
    h: f64,
    /// 見出しの行と大きさ。
    title: &'static [&'static str],
    title_px: f64,
    /// 説明の文字の大きさ。縮んで表示されても12.5を下回らないように決めた。
    px: f64,
    /// セルの列の、上の高さと、セル1つの幅と高さ、すき間。
    cells_y: f64,
    cell: (f64, f64),
    gap: f64,
    /// グラフの枠の、左上と大きさ。
    plot: (f64, f64, f64, f64),
}

fn place(width: Width) -> Place {
    match width {
        Width::Narrow => Place {
            w: 342.0, h: 424.0, title: &["1つ弱いだけで、", "39%早く終わる"], title_px: 27.0, px: 14.5,
            cells_y: 110.0, cell: (44.0, 78.0), gap: 9.0, plot: (52.0, 272.0, 284.0, 120.0),
        },
        Width::Mid => Place {
            w: 560.0, h: 290.0, title: &["1つ弱いだけで、39%早く終わる"], title_px: 27.0, px: 16.0,
            cells_y: 92.0, cell: (27.0, 120.0), gap: 6.0, plot: (304.0, 116.0, 248.0, 140.0),
        },
        Width::Wide => Place {
            w: 838.0, h: 312.0, title: &["1つ弱いだけで、39%早く終わる"], title_px: 32.0, px: 16.0,
            cells_y: 100.0, cell: (44.0, 140.0), gap: 10.0, plot: (442.0, 124.0, 388.0, 154.0),
        },
    }
}

pub fn draw(weak: &Weak, width: Width, t: &Theme) -> String {
    let (p, end) = (place(width), weak.end());
    // 見出しの39%は手で書いた字なので、計算と食い違ったら図を作らない
    assert_eq!(format!("{:.0}%", weak.lost_percent()), "39%", "見出しの数字を直すこと");
    let mut f = Figure::new(p.w, p.h);
    for (i, line) in p.title.iter().enumerate() {
        f.text(0.0, p.title_px * (1.0 + 1.22 * i as f64), p.title_px, t.ink, Anchor::Start, "class=\"b\"", line);
    }
    let below_title = p.title_px * (1.0 + 1.22 * (p.title.len() - 1) as f64);
    f.text(0.0, below_title + p.px * 1.75, p.px, t.soft, Anchor::Start, "",
        &format!("6つのうち1つだけ、容量が{:.0}%のとき", WEAK_RATIO * 100.0));
    cells(&mut f, weak, &p, t);
    chart(&mut f, weak, &p, t);
    f.finish(&format!("弱いセルが1つある電池は{}分、全部健康なら{}分", end.t_min, weak.healthy_end_min()))
}

/// 6つのセル。いちばん左が弱いセル。
fn cells(f: &mut Figure, weak: &Weak, p: &Place, t: &Theme) {
    let (w, h) = p.cell;
    let end = weak.end();
    let weak_x = (p.px * 4.0 - w) / 2.0 + 2.0; // 下の「弱いセル」の字が、左にはみ出さない位置
    let others_x = weak_x + w + p.px * 2.0;
    let x = |i: usize| if i == 0 { weak_x } else { others_x + (w + p.gap) * (i - 1) as f64 };
    let bottom = p.cells_y + h;

    // 直列のつなぎ。6つが1本の線でつながっていることを見せる
    let straps: String = (0..5).map(|i| format!("M{} {}V{}H{}v8", n(x(i) + w * 0.7), n(p.cells_y), n(p.cells_y - 8.0), n(x(i + 1) + w * 0.3))).collect();
    f.add(&format!("<path d=\"{straps}\" fill=\"none\" stroke=\"{}\" stroke-width=\"3\"/>", t.soft));

    // 残量の帯。高さ1の四角を、残量の割合だけ縦に伸ばす。動かないときは終わりの残量
    for i in 0..6 {
        let (soc, name, color) = if i == 0 {
            (end.weak_soc, "weak", t.hot)
        } else {
            (end.good_soc, "good", t.soft)
        };
        f.add(&format!(
            "<g transform=\"translate({} {}) scale(1 -1)\"><rect class=\"{name}\" width=\"{}\" height=\"{}\" fill=\"{color}\" opacity=\"{}\" transform=\"scale(1 {:.3})\"/></g>",
            n(x(i)), n(bottom), n(w), n(h), if i == 0 { ".9" } else { ".55" }, soc,
        ));
        f.add(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"3\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\"/>",
            n(x(i)), n(p.cells_y), n(w), n(h),
        ));
    }
    // 残量は時間にまっすぐ比例して減るので、始めと終わりだけ決めればよい
    for (name, soc) in [("weak", end.weak_soc), ("good", end.good_soc)] {
        let scale = |soc: f64| format!("transform:scale(1,{soc:.3})");
        f.animate(name, CLOCK.loop_s, &[
            (0.0, scale(1.0)), (CLOCK.s(0.0), scale(1.0)),
            (CLOCK.s(end.t_min), scale(soc)), (CLOCK.back_s(), scale(soc)), (CLOCK.loop_s, scale(1.0)),
        ]);
    }

    let weak_mid = weak_x + w / 2.0;
    let others_mid = (x(1) + x(5) + w) / 2.0;
    let name_y = bottom + p.px * 1.35;
    f.text(weak_mid, name_y, p.px, t.hot, Anchor::Middle, "class=\"b\"", "弱いセル");
    f.text(others_mid, name_y, p.px, t.soft, Anchor::Middle, "", "ほかの5つ");
    let value_y = name_y + p.px * 1.4;
    let percent = |soc: f64| format!("{:.0}%", soc * 100.0);
    let mut values = |class: &str, soc: (f64, f64)| {
        f.text(weak_mid, value_y, p.px * 1.1, t.hot, Anchor::Middle, &format!("class=\"b {class}\""), &percent(soc.0));
        f.text(others_mid, value_y, p.px * 1.1, t.ink, Anchor::Middle, &format!("class=\"b {class}\""), &percent(soc.1));
    };
    values("still", (end.weak_soc, end.good_soc));
    for (i, min) in steps(end.t_min).into_iter().enumerate() {
        let point = weak.weak[min as usize];
        values(&format!("motion r{i}{}", hide_unless(min == end.t_min)), (point.weak_soc, point.good_soc));
    }
}

/// 動きが使えない環境で数字が重ならないよう、終わりの数字のほかは初めから隠す。
/// `class="…"` の閉じる前に続けて書く。
fn hide_unless(last: bool) -> &'static str { if last { "" } else { "\" opacity=\"0" } }

/// 数字を出す時刻 (分)。10分ごと。
fn steps(end_min: f64) -> Vec<f64> { (0..=(end_min / 10.0) as usize).map(|i| i as f64 * 10.0).collect() }

fn chart(f: &mut Figure, weak: &Weak, p: &Place, t: &Theme) {
    let (x, y, w, h) = p.plot;
    let plot = Plot { x, y, w, h, end_min: 200.0, low_v: 10.0, high_v: 12.5 };
    let end = weak.end();
    plot.volt_ticks(f, t, p.px, &[CUTOFF_V, 11.5, 12.5]);
    plot.time_ticks(f, t, p.px, &[(0.0, "0分"), (60.0, "60分"), (120.0, "120分"), (200.0, "200分")]);

    let (cut_x, cut_y) = plot.at(0.0, CUTOFF_V);
    f.add(&format!("<path d=\"M{} {}h{}\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"6 4\"/>", n(cut_x), n(cut_y), n(w), t.soft));
    f.text(cut_x + 4.0, cut_y + p.px * 1.15, p.px, t.soft, Anchor::Start, "", "ここで終わり");

    // 比べる相手: 全部が健康な電池。動かさない
    let healthy: Vec<_> = weak.healthy.iter().map(|c| plot.at(c.t_min, c.healthy_v())).collect();
    f.add(&format!(
        "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"2 4\" stroke-linecap=\"round\"/>",
        super::svg::path(&super::svg::simplify(&healthy, 0.2)), t.ink,
    ));
    // 弱いセルがある電池。最後の1分は、1つのセルの電圧がなくなって落ちる
    let points: Vec<_> = weak.weak.iter().filter(|c| c.t_min % 10.0 == 0.0 || c.t_min > end.t_min - 4.0)
        .map(|c| (c.t_min, c.pack_v())).collect();
    plot.growing_line(f, &CLOCK, &points, t.hot, "pack");

    let label_y = plot.at(0.0, 11.0).1;
    let (end_x, _) = plot.at(end.t_min, CUTOFF_V);
    f.text(end_x - 8.0, label_y, p.px, t.hot, Anchor::End, "class=\"b\"", &format!("{}分で終わり", end.t_min));
    let (_, above_y) = plot.at(0.0, 11.95); // 点線の右上の、空いている所
    f.text(x + w, above_y, p.px, t.ink, Anchor::End, "", &format!("全部健康なら{}分", weak.healthy_end_min()));

    // グラフの上に、いまの時刻と電圧
    let read_y = y - p.px * 0.75;
    f.text(x, read_y, p.px, t.soft, Anchor::Start, "", "端子電圧");
    let mut reading = |class: &str, min: f64, volt: f64| {
        f.text(x + p.px * 4.4, read_y, p.px * 1.25, t.ink, Anchor::Start, &format!("class=\"b {class}\""), &format!("{volt:.2}V"));
        f.text(x + w, read_y, p.px, t.soft, Anchor::End, &format!("class=\"{class}\""), &format!("10Aで{min}分"));
    };
    reading("still", end.t_min, end.pack_v());
    let steps = steps(end.t_min);
    for (i, min) in steps.iter().enumerate() {
        reading(&format!("motion r{i}{}", hide_unless(*min == end.t_min)), *min, weak.weak[*min as usize].pack_v());
    }
    for (i, min) in steps.iter().enumerate() {
        let from = if i == 0 { 0.0 } else { CLOCK.s(*min) };
        let to = steps.get(i + 1).map_or(CLOCK.back_s(), |next| CLOCK.s(*next));
        f.show_between(&format!("r{i}"), CLOCK.loop_s, from, to);
    }
}
