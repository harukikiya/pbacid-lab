//! READMEに貼る、動く図（SVG）を作る。
//!
//! `cargo run --example readme_figures`
//!
//! `docs/readme/` に、2つの図を3つの配置と明暗の2色で書き出す（12枚と、隠すときに使う1枚）。
//! 図の数字と形は、どれも `pbacid-core` の計算から作る。手で書いた数字はない。
//! 式を変えたら作り直す。忘れると `tests/readme_figures.rs` が失敗する。
//!
//! ## 読む順番
//!
//! 1. `numbers.rs` 図にする数字を計算する
//! 2. `svg.rs`     色、文字、動きの部品
//! 3. `weak.rs`    図2「弱いセル」。四角と線だけなので、先に読むとやさしい
//! 4. `relax.rs`   図1「電圧の戻り」。硫酸の濃さの等高線がある
//!
//! ## GitHubのREADMEで動かすための決まり
//!
//! READMEの図は `<img>` として表示される。だから、次のことができない。
//!
//! - JavaScriptは動かない。動きはCSSの `@keyframes` だけで作る。
//! - 外のファイル（文字の形、写真）は読めない。文字は、見る人の端末にある字で出る。
//! - ページの色を知る方法がない。明るい色と暗い色で、別の画像を作る。
//! - 画面の幅で並べ方を変えるには、幅ごとに別の画像を作り、READMEの `<picture>` で選ぶ。

mod numbers;
mod relax;
mod svg;
mod weak;

use svg::{Theme, DARK, LIGHT};

/// 図の並べ方。READMEの本文の幅に合わせて3つ作る。
#[derive(Clone, Copy, PartialEq)]
pub enum Width {
    /// スマホ。上から下へ積む。幅342で描く。
    Narrow,
    /// タブレットや、半分の幅で開いたパソコン。左右に並べる。幅560で描く。
    Mid,
    /// パソコン。左右に並べる。幅838（GitHubの本文の最大）で描く。
    Wide,
}

impl Width {
    const ALL: [(Width, &'static str); 3] =
        [(Width::Narrow, "narrow"), (Width::Mid, "mid"), (Width::Wide, "wide")];
}

/// 作るファイルの名前と中身。テストからも呼ぶ。
pub fn files() -> Vec<(String, String)> {
    let (relax_numbers, weak_numbers) = (numbers::Relax::run(), numbers::Weak::run());
    let themes: [(&Theme, &str); 2] = [(&LIGHT, "light"), (&DARK, "dark")];
    let mut files = vec![("hide.svg".to_string(), svg::NOTHING.to_string())];
    for (width, width_name) in Width::ALL {
        for (theme, theme_name) in themes {
            let name = |figure: &str| format!("{figure}-{width_name}-{theme_name}.svg");
            files.push((name("relax"), relax::draw(&relax_numbers, width, theme)));
            files.push((name("weak-cell"), weak::draw(&weak_numbers, width, theme)));
        }
    }
    files
}

/// READMEの文に書いてある数字。計算が変わったら文も直すように、テストで突き合わせる。
#[allow(dead_code)] // テストだけが使う
pub fn words() -> Vec<String> {
    let (r, w) = (numbers::Relax::run(), numbers::Weak::run());
    let (stop, end) = (r.at(numbers::FLOW_MIN), r.at(numbers::END_MIN));
    // 表の1行。時刻、電圧、比重の差
    let row = |when: &str, volt: f64, min: f64| {
        let (sides, heights) = r.uneven(min);
        // 0のすぐ下の値が「-0.000」にならないように、丸めてから0を足す
        let tidy = |x: f64| (x * 1000.0).round() / 1000.0 + 0.0;
        format!("| {when} | {volt:.2}V | {:.3} | {:.3} |", tidy(sides), tidy(heights))
    };
    vec![
        row("流す前", r.volts[0].terminal, 0.0),
        row("止めた直後", stop.terminal, numbers::FLOW_MIN),
        row("60分後", end.terminal, numbers::END_MIN),
        format!("{:.2}V", r.last_flowing().terminal),
        format!("{:.2}V", stop.terminal),
        format!("{:.2}V", end.ocv),
        format!("{:.0}分", r.minutes_to_settle(0.005)),
        format!("{}分", w.end().t_min),
        format!("{}分", w.healthy_end_min()),
        format!("{:.0}%", w.lost_percent()),
        format!("残り{:.0}%", w.end().good_soc * 100.0),
        format!("{:.2}V", w.gap_v(w.end().t_min - 30.0)),
    ]
}

#[allow(dead_code)] // テストから読み込んだときは使わない
fn main() -> std::io::Result<()> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/readme");
    std::fs::create_dir_all(folder)?;
    for (name, body) in files() {
        std::fs::write(format!("{folder}/{name}"), &body)?;
        println!("{:>6.1} KB  docs/readme/{name}", body.len() as f64 / 1024.0);
    }
    numbers::print();
    Ok(())
}
