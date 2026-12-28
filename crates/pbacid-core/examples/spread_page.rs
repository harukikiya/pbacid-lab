//! `web/spread.html` に埋める数字を、1行で書き出す。
//!
//! `cargo run --release --example spread_page`
//!
//! 出力を、ページの `const DATA =` の行に置きかえる。理由は `measured/page.rs` の先頭。

fn main() {
    println!("const DATA = {};", pbacid_core::measured::page::spread_data());
}
