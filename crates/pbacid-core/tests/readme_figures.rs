//! READMEの図と文の数字が、いまの計算と同じかを確かめる。
//!
//! 式や係数を変えたあとで図を作り直し忘れると、ここが失敗する。
//! そのときは `cargo run --example readme_figures` で作り直し、READMEの文の数字も直す。

#[path = "../examples/readme_figures/main.rs"]
mod readme_figures;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// 文字列を、数とそれ以外に分けて、数だけを出てくる順に拾う。
fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter_map(|x| x.parse().ok()).collect()
}

#[test]
fn figures_are_up_to_date() {
    for (name, now) in readme_figures::files() {
        let saved = read(&format!("docs/readme/{name}"));
        if saved == now { continue; }
        // 計算する機械が変わると、最後の桁の丸めが1つずれることがある。そこまでは同じとみなす
        let (saved, now) = (numbers(&saved), numbers(&now));
        assert_eq!(saved.len(), now.len(), "{name} が古い");
        let close = saved.iter().zip(&now).all(|(s, n)| (s - n).abs() < 0.11);
        assert!(close, "{name} が古い");
    }
}

#[test]
fn readme_mentions_the_same_numbers() {
    let readme = read("README.md");
    for words in readme_figures::words() {
        assert!(readme.contains(&words), "READMEに「{words}」がない");
    }
}

#[test]
fn readme_shows_every_figure() {
    let readme = read("README.md");
    for (name, _) in readme_figures::files() {
        assert!(readme.contains(&format!("docs/readme/{name}")), "READMEに {name} がない");
    }
}
