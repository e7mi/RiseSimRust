use super::*;
use crate::app::{texts, Action, Tab};

pub struct MySetTab {
    pub grid: Grid,
    detail: Option<EquipSet>,
    description: String,
    name: String,
    data_version: u64,
}

impl MySetTab {
    pub fn new() -> MySetTab {
        let mut columns = vec![("名前", 150.0, false)];
        columns.extend(SET_COLUMNS);
        MySetTab {
            grid: Grid::new("mysets", &columns, false),
            detail: None,
            description: String::new(),
            name: String::new(),
            data_version: 0,
        }
    }

    fn select(&mut self, core: &Core, row: usize) {
        let set = core.sim.masters.my_sets.get(row);
        self.grid.selected = set.map(|_| row);
        self.description = set_description(core, set);
        self.name = set.map_or(String::new(), |set| set.name.clone());
        self.detail = set.cloned();
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        if self.data_version != core.data_version {
            self.data_version = core.data_version;
            let rows = core.sim.masters.my_sets.iter().map(|set| {
                let name = std::iter::once(set.name.clone());
                texts(name.chain(set_texts(core, set)))
            });
            self.grid.set_rows(rows.collect());
            self.select(core, self.grid.selected.unwrap_or(0));
        }
        Panel::right("myset_side")
            .resizable(false)
            .exact_size(SIDE_WIDTH)
            .show(ui, |ui| self.show_detail(core, ui));
        let count = core.sim.masters.my_sets.len();
        Panel::bottom("myset_buttons").show(ui, |ui| {
            ui.horizontal(|ui| {
                let copy = egui::Button::new("一覧をTSVコピー");
                if ui.add_enabled(count > 0, copy).clicked() {
                    ui.ctx().copy_text(self.grid.to_tsv());
                    core.status = format!("マイセット{count}件をTSV形式でコピーしました");
                }
                ui.label(format!("{count}件"));
            });
        });
        let rect = ui.available_rect_before_wrap();
        if let Some(GridEvent::Select(row)) = self.grid.show(ui, rect) {
            self.select(core, row);
        }
    }

    fn show_detail(&mut self, core: &mut Core, ui: &mut Ui) {
        let (Some(set), Some(row)) = (self.detail.clone(), self.grid.selected) else {
            ui.weak("検索結果からマイセットを登録すると、ここに詳細が出ます");
            return;
        };
        if wide_button(ui, true, "この装備のスキルを検索条件に入力する") {
            let furai = &core.sim.logic.furai_name;
            let skills = set.skills(&core.sim.masters, furai);
            core.to_condition = Some((skills, set.weapon_slot_disp()));
            core.tab = Tab::Skill;
            core.status = format!("マイセット読込完了：{}", set.name);
        }
        if wide_button(ui, true, "この装備をマイセットから削除する") {
            let message = format!("マイセット「{}」を削除します。\nよろしいですか？", set.name);
            core.ask("マイセット削除", message, Action::DeleteMySet(set.clone()));
        }
        ui.horizontal(|ui| {
            ui.label("名前");
            let edit = line_edit(ui, 180.0, &mut self.name);
            let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            let name = self.name.trim().to_string();
            let on = !name.is_empty() && name != set.name;
            let rename = ui.add_enabled(on, egui::Button::new("名前変更")).clicked();
            if on && (rename || edit.lost_focus() && enter) {
                let result = core.sim.rename_myset(row, &name);
                core.report(result, format!("マイセット名前変更完了：{name}"));
            }
        });
        ui.separator();
        piece_rows(core, ui, &set);
        ui.separator();
        text_area(ui, "myset_text", &self.description);
    }
}
