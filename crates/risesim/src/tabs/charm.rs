use super::*;
use crate::app::Action;
use crate::grid::Cell;
use simmodel::csv_util::read_text;

const IMPORT: &str = "護石インポート";

struct SkillInput {
    name: String,
    levels: Vec<String>,
    level: usize,
}

impl SkillInput {
    fn new() -> SkillInput {
        SkillInput {
            name: String::new(),
            levels: strings([0]),
            level: 0,
        }
    }
}

// The box the charm export of the web simulator is pasted into.
#[derive(Default)]
struct Paste {
    text: String,
    error: String,
    focused: bool,
}

pub struct CharmTab {
    grid: Grid,
    names: Vec<String>,
    skills: Vec<SkillInput>,
    slot_choices: Vec<String>,
    slots: usize,
    paste: Option<Paste>,
    data_version: u64,
}

impl CharmTab {
    pub fn new(core: &Core) -> CharmTab {
        let count = core.sim.logic.max_charm_skill_count.max(1);
        let columns = [
            ("スキル1", 220.0, false),
            ("スキル2", 220.0, false),
            ("スロット", 100.0, false),
            ("削除", 80.0, false),
        ];
        CharmTab {
            grid: Grid::new("charms", &columns, true),
            names: skill_names(core),
            skills: (0..count).map(|_| SkillInput::new()).collect(),
            slot_choices: slot_choices(core.view.max_slot_size),
            slots: 0,
            paste: None,
            data_version: 0,
        }
    }

    #[cfg(test)]
    pub fn pasted(&self) -> Option<&str> {
        self.paste.as_ref().map(|paste| paste.text.as_str())
    }

    #[cfg(test)]
    pub fn input(&self) -> Vec<(String, i32)> {
        let value = |s: &SkillInput| (s.name.clone(), number(&s.levels[s.level]));
        self.skills.iter().map(value).collect()
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        if self.data_version != core.data_version {
            self.data_version = core.data_version;
            let rows = core.sim.masters.charms.iter().map(|charm| {
                let skill = |index| {
                    let skill: Option<&Skill> = charm.skills.get(index);
                    Cell::Text(skill.map(|s| s.description()).unwrap_or_default())
                };
                let slots = format!("{}-{}-{}", charm.slot1, charm.slot2, charm.slot3);
                vec![skill(0), skill(1), Cell::Text(slots), Cell::Button("削除")]
            });
            self.grid.set_rows(rows.collect());
        }
        input_panel(ui, "charm_input", 300.0, |ui| self.show_input(core, ui));
        let count = core.sim.masters.charms.len();
        match table_with_buttons(ui, &mut self.grid, count, "選択中の護石を削除") {
            Some(GridEvent::Move(from, to)) => {
                let result = core.sim.move_charm(from, to);
                if core.report(result, "護石移動完了").is_some() {
                    self.grid.selected = Some(to);
                }
            }
            Some(GridEvent::Button(row) | GridEvent::Delete(row)) => ask_delete(core, row),
            _ => {}
        }
    }

    fn show_input(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.strong("護石を登録");
        for (index, input) in self.skills.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let id = field("charm_skill", index);
                let hint = &core.view.no_skill_name;
                if search_edit(ui, 190.0, id, hint, &mut input.name, &self.names) {
                    let max = core.sim.masters.skill_max_level(input.name.trim());
                    input.levels = strings(max.min(1)..=max);
                    input.level = input.levels.len() - 1;
                }
                let combo_id = ("charm_level", index);
                combo(ui, 64.0, combo_id, &mut input.level, &input.levels);
            });
        }
        ui.horizontal(|ui| {
            ui.label("スロット");
            combo(
                ui,
                100.0,
                "charm_slots",
                &mut self.slots,
                &self.slot_choices,
            );
        });
        if wide_button(ui, true, "登録する") {
            self.add(core);
        }
        ui.add_space(12.0);
        ui.separator();
        ui.strong("まとめて読み込む");
        if wide_button(ui, true, IMPORT) {
            self.paste = Some(Paste::default());
        }
        ui.weak("泣シミュの「お守りコピペ」でエクスポートした内容を読み込みます。");
    }

    fn add(&mut self, core: &mut Core) {
        let mut skills: Vec<Skill> = Vec::new();
        for input in &self.skills {
            let (name, level) = (input.name.trim(), number(&input.levels[input.level]));
            if name.is_empty() {
                continue;
            }
            if level <= 0 || !core.sim.masters.is_skill_name(name) {
                core.status = format!("スキル {name} は登録されていません");
                return;
            }
            if skills.iter().any(|skill| skill.name == name) {
                core.status = format!("スキル {name} が重複しています");
                return;
            }
            skills.push(Skill::new(name, level));
        }
        let [slot1, slot2, slot3] = parse_slots(&self.slot_choices[self.slots]);
        let result = core.sim.add_charm(skills, slot1, slot2, slot3);
        if let Some(charm) = core.report(result, "") {
            core.status = format!("護石追加完了：{}", charm.disp_name());
            self.skills.fill_with(SkillInput::new);
        }
    }

    pub fn show_paste(&mut self, core: &mut Core, ctx: &egui::Context) {
        let Some(paste) = &mut self.paste else {
            return;
        };
        let (mut read, mut close) = (false, false);
        egui::Modal::new(Id::unique("charm_paste")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.heading(IMPORT);
            ui.label("泣シミュの「お守りコピペ」でエクスポートした内容を貼り付けてください。");
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    let edit = egui::TextEdit::multiline(&mut paste.text)
                        .desired_rows(12)
                        .desired_width(f32::INFINITY);
                    let response = ui.add(edit);
                    if !std::mem::replace(&mut paste.focused, true) {
                        response.request_focus();
                    }
                });
            if !paste.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &paste.error);
            }
            ui.horizontal(|ui| {
                read = ui.button("読み込む").clicked();
                if ui.button("ファイルから読み込む").clicked() {
                    let path = rfd::FileDialog::new()
                        .add_filter("泣シミュ形式の護石データ", &["txt", "csv"])
                        .pick_file();
                    match path.map(|path| read_text(&path)) {
                        Some(Ok(text)) => {
                            paste.text = text;
                            read = true;
                        }
                        Some(Err(error)) => paste.error = error.to_string(),
                        None => {}
                    }
                }
                close = ui.button("キャンセル").clicked();
            });
        });
        // Not on a click outside, which would lose what was pasted.
        close |= ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if close {
            self.paste = None;
        } else if read {
            match core.sim.read_charms(&paste.text) {
                Ok(import) => {
                    self.paste = None;
                    let mut message = format!(
                        "{}件の護石を読み込みます。\n登録済みの護石{}件は置き換えられます。\n無くなる護石を使うマイセットと除外・固定の設定も削除されます。\nよろしいですか？",
                        import.charms.len(),
                        core.sim.masters.charms.len()
                    );
                    if !import.unknown_skills.is_empty() {
                        let names = import.unknown_skills.join(", ");
                        message += &format!("\n\n警告: 登録されていないスキルがあります：{names}");
                    }
                    core.ask(IMPORT, message, Action::ImportCharms(import));
                }
                Err(error) => paste.error = error.to_string(),
            }
        }
    }
}

fn ask_delete(core: &mut Core, row: usize) {
    let charm = &core.sim.masters.charms[row];
    let mut message = format!("護石「{}」を削除します。\n", charm.disp_name());
    let mut sets = core.sim.masters.my_sets.iter();
    if sets.any(|set| set.charm.name == charm.name) {
        message += "この護石を利用しているマイセットも同時に削除されます。\n";
    }
    message += "よろしいですか？";
    let action = Action::DeleteCharm(charm.name.clone());
    core.ask("護石削除", message, action);
}
