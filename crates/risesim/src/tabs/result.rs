use super::*;
use crate::app::texts;

pub struct ResultTab {
    pub grid: Grid,
    detail: Option<EquipSet>,
    description: String,
    result_version: u64,
}

impl ResultTab {
    pub fn new() -> ResultTab {
        ResultTab {
            grid: Grid::new("results", &SET_COLUMNS, false),
            detail: None,
            description: String::new(),
            result_version: 0,
        }
    }

    #[cfg(test)]
    pub fn detail(&self) -> Option<&EquipSet> {
        self.detail.as_ref()
    }

    fn select(&mut self, core: &Core, row: Option<usize>) {
        self.grid.selected = row.filter(|row| *row < core.results.len());
        self.detail = self.grid.selected.map(|row| core.results[row].clone());
        self.description = set_description(core, self.detail.as_ref());
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        if self.result_version != core.result_version {
            self.result_version = core.result_version;
            let rows = core.results.iter().map(|set| texts(set_texts(core, set)));
            self.grid.set_rows(rows.collect());
            self.select(core, self.grid.first());
        }
        Panel::right("result_side")
            .resizable(false)
            .exact_size(SIDE_WIDTH)
            .show(ui, |ui| self.show_detail(core, ui));
        Panel::bottom("result_buttons").show(ui, |ui| {
            ui.horizontal(|ui| {
                if core.remaining && ui.button("もっと検索する").clicked() {
                    core.start_search_more();
                }
                let copy = egui::Button::new("一覧をTSVコピー");
                let hint = "表示中の列順と行順のまま、表計算ソフトに貼り付けられる形でコピーします";
                let copy = ui.add_enabled(!core.results.is_empty(), copy);
                if copy.on_hover_text(hint).clicked() {
                    ui.ctx().copy_text(self.grid.to_tsv());
                    let count = core.results.len();
                    core.status = format!("検索結果{count}件をTSV形式でコピーしました");
                }
                ui.label(format!("{}件", core.results.len()));
                if core.remaining {
                    ui.weak("まだ続きがあるかもしれません")
                        .on_hover_text("件数の上限に達したか、途中で中断しました");
                }
            });
        });
        let rect = ui.available_rect_before_wrap();
        if let Some(GridEvent::Select(row)) = self.grid.show(ui, rect) {
            self.select(core, Some(row));
        }
        if core.results.is_empty() {
            let text = if core.searched {
                "条件に合う組み合わせはありませんでした"
            } else {
                "スキル選択タブで検索すると、ここに結果が並びます"
            };
            let place = egui::Rect::from_center_size(rect.center(), egui::vec2(420.0, 40.0));
            ui.place(place, egui::Label::new(egui::RichText::new(text).weak()));
        }
    }

    fn show_detail(&mut self, core: &mut Core, ui: &mut Ui) {
        let Some(set) = &self.detail else {
            ui.weak("結果を選ぶと詳細が出ます");
            return;
        };
        if wide_button(ui, true, "この装備をマイセットに登録する") {
            let result = core.sim.add_myset(set.clone());
            core.report(result, format!("マイセット登録完了：{}", set.name));
        }
        if wide_button(ui, true, "この装備で錬成スキルパターンを検索する") {
            core.ask_pattern_search(set);
        }
        if wide_button(ui, true, "詳細をコピー") {
            ui.ctx().copy_text(self.description.clone());
            core.status = "詳細をクリップボードにコピーしました".to_string();
        }
        ui.separator();
        piece_rows(core, ui, set);
        ui.separator();
        text_area(ui, "result_text", &self.description);
    }
}
