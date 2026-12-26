use super::text_area;
use eframe::egui::{Label, Panel, ScrollArea, TextStyle, Ui};
use std::path::Path;

const CREDITS: &str = "
■このソフトウェア
RiseSim Rust: RiseSim の Rust 移植版

■ライセンス
MIT License

■原本
RiseSim (EXXXI) - MIT License
https://github.com/EXXXI/RiseSim

■スペシャルサンクス
・5chモンハン板シミュスレの方々
特にVer.13の >> 480様の以下論文を大いに参考にしました
https://github.com/13-480/lp-doc

・先人のシミュ作成者様
特に頑シミュ様に大きく影響を受けています

■MIT License 全文
";

const EXPLANATION: &str = "■ライセンスって何？
普通にスキルシミュとして使う分には気にしないでOK

■もっと詳しく
こういう使い方までならOKだよ、ってのを定める取り決め
今回のは大体こんな感じ
・基本は好きに使ってOK
・このシミュのせいで何か起きても開発者は責任取らんよ
・改変や再配布するときだけはよく調べてルールに従ってね";

pub struct LicenseTab {
    lines: Vec<String>,
}

impl LicenseTab {
    pub fn new() -> LicenseTab {
        let version = env!("CARGO_PKG_VERSION");
        let text = format!(
            "■バージョン\n{version}\n{CREDITS}{}\n\n■使用しているライブラリの許諾文\n{}",
            include_str!("../../../../LICENSE"),
            include_str!("../../../../THIRD-PARTY-LICENSES.txt"),
        );
        // Too long to lay out as one text, so it is broken into lines of fixed height.
        let mut lines = Vec::new();
        for line in text.lines() {
            wrap(line, 100, &mut lines);
        }
        LicenseTab { lines }
    }

    pub fn show(&self, ui: &mut Ui, data_dir: &Path) {
        Panel::right("explanation")
            .resizable(false)
            .exact_size(300.0)
            .show(ui, |ui| {
                ui.label(format!("データフォルダ\n{}", data_dir.display()));
                ui.separator();
                text_area(ui, "explanation", EXPLANATION);
            });
        let height = ui.text_style_height(&TextStyle::Body);
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::both()
            .id_salt("license")
            .auto_shrink([false; 2])
            .show_rows(ui, height, self.lines.len(), |ui, range| {
                for line in &self.lines[range] {
                    ui.add(Label::new(line).selectable(true).extend());
                }
            });
    }
}

// Breaks at spaces. Japanese letters take two columns and have no spaces to break at.
fn wrap(line: &str, columns: usize, lines: &mut Vec<String>) {
    let width = |c: char| if c.is_ascii() { 1 } else { 2 };
    let mut rest = line;
    loop {
        let mut used = 0;
        let mut space = None;
        let end = rest.char_indices().find(|(index, c)| {
            if *c == ' ' && *index > 0 {
                space = Some(*index);
            }
            used += width(*c);
            used > columns
        });
        let Some((end, _)) = end else {
            lines.push(rest.to_string());
            return;
        };
        let end = space.unwrap_or(end);
        lines.push(rest[..end].to_string());
        rest = rest[end..].trim_start();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(line: &str) -> Vec<String> {
        let mut lines = Vec::new();
        wrap(line, 6, &mut lines);
        lines
    }

    #[test]
    fn long_lines_are_broken_without_losing_words() {
        assert_eq!(wrapped(""), [""]);
        assert_eq!(wrapped("abcdef"), ["abcdef"]);
        assert_eq!(wrapped("ab cd ef gh"), ["ab cd", "ef gh"]);
        assert_eq!(wrapped("abcdefgh"), ["abcdef", "gh"]);
        assert_eq!(wrapped("攻撃見切り"), ["攻撃見", "切り"]);
        assert_eq!(wrapped("abcdef      "), ["abcdef", ""]);
    }

    #[test]
    fn every_license_is_shown() {
        let text = LicenseTab::new().lines.join("\n");
        for part in ["Copyright 2022 EXXXI", "rayon", "egui"] {
            assert!(text.contains(part), "{part}");
        }
    }
}
