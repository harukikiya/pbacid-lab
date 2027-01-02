//! 図の部品: 色、文字、線、動き。

use std::fmt::Write;

/// 明るい画面用と暗い画面用の色。意味ごとに名前をつける。
///
/// 背景は塗らない。GitHubの背景は設定で何種類かあり、塗ると四角い縁が見えてしまう。
pub struct Theme {
    /// 大事な文字と線。
    pub ink: &'static str,
    /// 説明の文字と、比べるための線。
    pub soft: &'static str,
    /// 目盛りの線と枠。
    pub line: &'static str,
    /// 電流を流している時間、弱いセル。
    pub hot: &'static str,
    /// 硫酸が濃い（流す前の）色。赤、緑、青。
    pub acid: [f64; 3],
    /// 硫酸が薄くなった色。`app/` の「薄い」と同じ青。
    pub water: [f64; 3],
    /// 負極（鉛）と正極（二酸化鉛）の板。
    pub lead: &'static str,
    pub oxide: &'static str,
}

pub const LIGHT: Theme = Theme {
    ink: "#1f2328",
    soft: "#59636e",
    line: "#d1d9e0",
    hot: "#c2243f",
    acid: [221.0, 232.0, 245.0],
    water: [20.0, 103.0, 200.0],
    lead: "#7d848e",
    oxide: "#7a5c40",
};

pub const DARK: Theme = Theme {
    ink: "#f0f6fc",
    soft: "#a3adb8",
    line: "#3d444d",
    hot: "#ff6b7f",
    acid: [33.0, 47.0, 66.0],
    water: [79.0, 157.0, 255.0],
    lead: "#98a0ab",
    oxide: "#ad8560",
};

/// 何も描かない、大きさ0の画像。READMEの `<picture>` で、使わない配置を消すのに使う。
pub const NOTHING: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"0\" height=\"0\"/>\n";

impl Theme {
    /// 比重の色。濃いほうの端 `high` から薄いほうの端 `low` まで、まっすぐ混ぜる。
    pub fn acid_color(&self, gravity: f64, low: f64, high: f64) -> String {
        let used = ((high - gravity) / (high - low)).clamp(0.0, 1.0);
        let mix = |i: usize| (self.acid[i] + (self.water[i] - self.acid[i]) * used).round() as u8;
        format!("#{:02x}{:02x}{:02x}", mix(0), mix(1), mix(2))
    }
}

/// 座標を短く書く。小数1桁で足りる（1マス＝画面の1点より細かい）。
pub fn n(x: f64) -> String {
    let s = format!("{x:.1}");
    let s = s.strip_suffix(".0").unwrap_or(&s);
    if s == "-0" { "0".into() } else { s.into() }
}

/// 折れ線の `d`。
pub fn path(points: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        let _ = write!(d, "{}{} {}", if i == 0 { "M" } else { "L" }, n(*x), n(*y));
    }
    d
}

/// ほとんどまっすぐな所の点を減らす（ダグラス・ポイカー法）。
///
/// 両端を結んだ線からいちばん離れた点を探す。`tolerance` より近ければ間の点を全部捨て、
/// 遠ければその点で2つに分けて、同じことをくり返す。
pub fn simplify(points: &[(f64, f64)], tolerance: f64) -> Vec<(f64, f64)> {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else { return Vec::new() };
    if points.len() < 3 { return points.to_vec(); }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy).max(1e-9);
    let off = |p: &(f64, f64)| ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / length;
    let middle = 1..points.len() - 1;
    let far = middle.max_by(|i, j| off(&points[*i]).total_cmp(&off(&points[*j]))).expect("3点以上ある");
    if off(&points[far]) <= tolerance { return vec![a, b]; }
    let mut left = simplify(&points[..=far], tolerance);
    left.pop(); // 分けた点が2回入らないように
    left.extend(simplify(&points[far..], tolerance));
    left
}

/// 文字の置き方。
#[derive(Clone, Copy)]
pub enum Anchor { Start, Middle, End }

/// 図の中身をためる入れ物。
pub struct Figure {
    pub w: f64,
    pub h: f64,
    css: String,
    body: String,
}

impl Figure {
    pub fn new(w: f64, h: f64) -> Self { Self { w, h, css: String::new(), body: String::new() } }

    pub fn add(&mut self, markup: &str) { self.body.push_str(markup); self.body.push('\n'); }

    /// 文字を1行。`style` には `class="b"`（太字）などを渡す。
    pub fn text(&mut self, x: f64, y: f64, px: f64, color: &str, anchor: Anchor, style: &str, words: &str) {
        let anchor = match anchor {
            Anchor::Start => "",
            Anchor::Middle => " text-anchor=\"middle\"",
            Anchor::End => " text-anchor=\"end\"",
        };
        let gap = if style.is_empty() { "" } else { " " };
        self.add(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{color}\"{anchor}{gap}{style}>{words}</text>",
            n(x), n(y), n(px),
        ));
    }

    /// 動きを1つ足す。`name` はクラスの名前、`stops` は (秒, その時のCSS)。
    pub fn animate(&mut self, name: &str, loop_s: f64, stops: &[(f64, String)]) {
        let _ = write!(self.css, "@keyframes {name}{{");
        for (second, css) in stops {
            let _ = write!(self.css, "{}%{{{css}}}", percent(*second, loop_s));
        }
        let _ = writeln!(self.css, "}}\n.{name}{{animation:{name} {loop_s}s linear infinite}}");
    }

    /// `from` 秒から `to` 秒のあいだだけ見せる。
    pub fn show_between(&mut self, name: &str, loop_s: f64, from: f64, to: f64) {
        let css = |on: bool| format!("opacity:{}", u8::from(on));
        let blink = loop_s * 1e-4; // 切りかえにかける時間。一瞬
        let mut stops = Vec::new();
        if from > 0.0 { stops.extend([(0.0, css(false)), (from, css(false))]); }
        stops.extend([(if from > 0.0 { from + blink } else { 0.0 }, css(true)), (to.min(loop_s), css(true))]);
        if to < loop_s { stops.extend([(to + blink, css(false)), (loop_s, css(false))]); }
        self.animate(name, loop_s, &stops);
    }

    /// SVGのファイルにする。
    ///
    /// 動きを減らす設定の人には `motion` の組を消して `still` の組を出す。`still` には、
    /// 動く図が見せる中身を、止まった絵で全部入れておく。
    pub fn finish(self, title: &str) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">\n\
             <title>{title}</title>\n<style>\n\
             text{{font-family:system-ui,-apple-system,\"Hiragino Sans\",\"Noto Sans JP\",\"Yu Gothic UI\",Meiryo,sans-serif}}\n\
             .b{{font-weight:700}}\n.still{{display:none}}\n{css}\
             @media (prefers-reduced-motion:reduce){{*{{animation:none!important}}.motion{{display:none}}.still{{display:inline}}}}\n\
             </style>\n{body}</svg>\n",
            w = n(self.w), h = n(self.h), css = self.css, body = self.body,
        )
    }
}

/// くり返しの中の何%か。
fn percent(second: f64, loop_s: f64) -> String {
    let s = format!("{:.2}", second / loop_s * 100.0);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// 電池の中の時間（分）と、図の中の時間（秒）の対応。
///
/// 始めに少し止まり、同じ速さで進み、終わりでも止まってから、頭に戻る。途中で速さを
/// 変えると、電圧の戻る速さが実際と違って見えてしまうので、変えない。
pub struct Clock {
    /// 始めに止まる時間 (秒)。
    pub wait_s: f64,
    /// 図の1秒で、電池の何分が過ぎるか。
    pub min_per_s: f64,
    /// 1回りの長さ (秒)。
    pub loop_s: f64,
}

impl Clock {
    /// 電池の `min` 分が、図の何秒にあたるか。
    pub fn s(&self, min: f64) -> f64 { self.wait_s + min / self.min_per_s }

    /// 最後の、頭に戻り始める時刻 (秒)。
    pub fn back_s(&self) -> f64 { self.loop_s - 0.5 }
}

/// 折れ線グラフの枠。時刻と電圧を、図の位置に直す。
pub struct Plot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// 横軸の右端 (分)。左端は0。
    pub end_min: f64,
    /// 縦軸の下と上 (V)。
    pub low_v: f64,
    pub high_v: f64,
}

impl Plot {
    pub fn at(&self, min: f64, volt: f64) -> (f64, f64) {
        let up = (volt - self.low_v) / (self.high_v - self.low_v);
        (self.x + self.w * min / self.end_min, self.y + self.h * (1.0 - up.clamp(0.0, 1.0)))
    }

    /// 電圧の目盛り。
    pub fn volt_ticks(&self, f: &mut Figure, t: &Theme, px: f64, volts: &[f64]) {
        for v in volts {
            let (x, y) = self.at(0.0, *v);
            f.add(&format!("<path d=\"M{} {}h-5\" stroke=\"{}\"/>", n(x), n(y), t.soft));
            f.text(x - 8.0, y + px * 0.35, px, t.soft, Anchor::End, "", &format!("{v:.1}V"));
        }
    }

    /// 時刻の目盛り。`words` は (分, 文字)。右端の字だけは、図からはみ出さないよう右にそろえる。
    pub fn time_ticks(&self, f: &mut Figure, t: &Theme, px: f64, words: &[(f64, &str)]) {
        let base = self.y + self.h;
        f.add(&format!("<path d=\"M{} {}h{}\" stroke=\"{}\"/>", n(self.x), n(base), n(self.w), t.soft));
        for (min, word) in words {
            let (x, _) = self.at(*min, self.low_v);
            f.add(&format!("<path d=\"M{} {}v5\" stroke=\"{}\"/>", n(x), n(base), t.soft));
            let (x, anchor) = if *min >= self.end_min { (x + 4.0, Anchor::End) } else { (x, Anchor::Middle) };
            f.text(x, base + 8.0 + px, px, t.soft, anchor, "", word);
        }
    }

    /// 時間とともに伸びる線と、先端の丸。
    ///
    /// 薄い線で全体を先に見せておき、濃い線を、先端の丸と同じ速さで重ねる。濃い線は、
    /// 長い破線を1本だけにして、その長さを変えることで伸ばす。点と点のあいだは直線なので、
    /// 点ごとに「始めからの線の長さ」を渡せば、丸と線の先がいつも重なる。
    pub fn growing_line(&self, f: &mut Figure, clock: &Clock, points: &[(f64, f64)], color: &str, name: &str) {
        let spots: Vec<_> = points.iter().map(|(min, v)| self.at(*min, *v)).collect();
        let d = path(&spots);
        let mut lengths = vec![0.0];
        for pair in spots.windows(2) {
            lengths.push(lengths[lengths.len() - 1] + (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1));
        }
        let total = lengths[lengths.len() - 1];
        let line = |class: &str, more: &str| format!(
            "<path{class} d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"3\" stroke-linejoin=\"round\" stroke-linecap=\"round\"{more}/>"
        );
        f.add(&line("", " opacity=\".28\""));
        f.add(&line(&format!(" class=\"{name}-line\""), &format!(" stroke-dasharray=\"{} 9999\"", n(total))));
        let (x, y) = spots[spots.len() - 1];
        f.add(&format!("<circle class=\"motion {name}-dot\" r=\"6\" fill=\"{color}\" transform=\"translate({} {})\"/>", n(x), n(y)));

        let dash = |i: usize| format!("stroke-dasharray:{}px 9999px", n(lengths[i]));
        let spot = |i: usize| format!("transform:translate({}px,{}px)", n(spots[i].0), n(spots[i].1));
        let mut dashes = vec![(0.0, dash(0))];
        let mut moves = vec![(0.0, spot(0))];
        for (i, (min, _)) in points.iter().enumerate() {
            // 同じ時刻に点が2つあるとき（電流を止めた瞬間）は、ほんの少しずらして縦に跳ばす
            let jump = i > 0 && points[i - 1].0 == *min;
            let second = clock.s(*min) + if jump { clock.loop_s * 2e-4 } else { 0.0 };
            dashes.push((second, dash(i)));
            moves.push((second, spot(i)));
        }
        let last = points.len() - 1;
        dashes.push((clock.loop_s, dash(last)));
        moves.push((clock.loop_s, spot(last)));
        f.animate(&format!("{name}-line"), clock.loop_s, &dashes);
        f.animate(&format!("{name}-dot"), clock.loop_s, &moves);
    }
}
