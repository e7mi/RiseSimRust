use super::*;
use crate::app::Action;
use eframe::egui::{
    vec2, CollapsingHeader, ComboBox, Label, Layout, Rect, RichText, ScrollArea, UiBuilder,
};

const NAME_WIDTH: f32 = 206.0;
const FIXED_WIDTH: f32 = 64.0;
const GAP: f32 = 4.0;
const ROW_HEIGHT: f32 = 30.0;
const PANES: [&str; 3] = ["最近使った", "追加できる", "マイ検索条件"];

#[derive(Clone, Copy, Default, PartialEq)]
struct Choice {
    level: i32,
    fixed: bool,
}

impl Choice {
    fn is_set(self) -> bool {
        self != Choice::default()
    }
}

pub struct SkillTab {
    // By skill of the masters.
    choices: Vec<Choice>,
    // Category and its skills.
    categories: Vec<(String, Vec<usize>)>,
    filter: String,

    slot_choices: Vec<String>,
    slots: usize,
    female: bool,
    def: String,
    // Fire, water, thunder, ice, dragon.
    resists: [String; 5],
    limit: String,
    ideal: bool,
    prefer_real: bool,
    skip_abstract: bool,

    pane: usize,
    // Skills found by the extra search, with their levels.
    extra: Vec<(String, Vec<i32>)>,
    extra_version: u64,
    // Index and new name of the condition being renamed.
    rename: Option<(usize, String)>,
}

impl SkillTab {
    pub fn new(core: &Core) -> SkillTab {
        let skills = &core.sim.masters.skills;
        let mut categories: Vec<(String, Vec<usize>)> = Vec::new();
        for (index, skill) in skills.iter().enumerate() {
            match categories
                .iter_mut()
                .find(|(name, _)| *name == skill.category)
            {
                Some((_, list)) => list.push(index),
                None => categories.push((skill.category.clone(), vec![index])),
            }
        }
        SkillTab {
            choices: vec![Choice::default(); skills.len()],
            categories,
            filter: String::new(),
            slot_choices: slot_choices(core.view.max_slot_size),
            slots: 0,
            female: core.view.default_sex == Sex::Female,
            def: String::new(),
            resists: Default::default(),
            limit: core.view.default_limit.clone(),
            ideal: false,
            prefer_real: false,
            skip_abstract: false,
            pane: 0,
            extra: Vec::new(),
            extra_version: 0,
            rename: None,
        }
    }

    pub fn reset(&mut self) {
        self.choices.fill(Choice::default());
        self.slots = 0;
        self.def.clear();
        self.resists = Default::default();
    }

    // Skills with a level or a fixed level, in the order of the masters.
    pub fn skills(&self, core: &Core) -> Vec<Skill> {
        let skills = core.sim.masters.skills.iter().zip(&self.choices);
        skills
            .filter(|(_, choice)| choice.is_set())
            .map(|(skill, choice)| Skill {
                level: choice.level,
                is_fixed: choice.fixed,
                ..skill.clone()
            })
            .collect()
    }

    fn set(&mut self, core: &Core, name: &str, level: i32, fixed: bool) {
        let mut skills = core.sim.masters.skills.iter();
        if let Some(index) = skills.position(|skill| skill.name == name) {
            let level = level.clamp(0, core.sim.masters.skills[index].level);
            self.choices[index] = Choice { level, fixed };
        }
    }

    fn make_condition(&self, core: &Core) -> SearchCondition {
        let [slot1, slot2, slot3] = parse_slots(&self.slot_choices[self.slots]);
        let number = |text: &String| text.trim().parse::<i32>().ok();
        let [fire, water, thunder, ice, dragon] = self.resists.each_ref().map(number);
        SearchCondition {
            skills: self.skills(core),
            weapon_slot1: slot1,
            weapon_slot2: slot2,
            weapon_slot3: slot3,
            def: number(&self.def),
            fire,
            water,
            thunder,
            ice,
            dragon,
            sex: if self.female { Sex::Female } else { Sex::Male },
            include_ideal_augmentation: self.ideal,
            prioritize_no_ideal: self.prefer_real,
            exclude_abstract: self.skip_abstract,
            id: simmodel::Uuid::new_v4().to_string(),
            disp_name: "検索条件".to_string(),
            additional_fix_data: None,
        }
    }

    fn apply(&mut self, core: &Core, condition: &SearchCondition) {
        self.reset();
        for skill in &condition.skills {
            self.set(core, &skill.name, skill.level, skill.is_fixed);
        }
        let c = condition;
        let slots = format!("{}-{}-{}", c.weapon_slot1, c.weapon_slot2, c.weapon_slot3);
        self.slots = index_of(&self.slot_choices, &slots).unwrap_or(0);
        self.female = c.sex == Sex::Female;
        let numbers = [c.def, c.fire, c.water, c.thunder, c.ice, c.dragon];
        let texts = numbers.map(|value| value.map_or(String::new(), |v| v.to_string()));
        let [def, resists @ ..] = texts;
        self.def = def;
        self.resists = resists;
    }

    fn refresh(&mut self, core: &mut Core) {
        if let Some((skills, slots)) = core.to_condition.take() {
            self.choices.fill(Choice::default());
            for skill in skills {
                self.set(core, &skill.name, skill.level, false);
            }
            self.slots = index_of(&self.slot_choices, &slots).unwrap_or(self.slots);
        }
        if self.extra_version != core.extra_version {
            self.extra_version = core.extra_version;
            self.extra.clear();
            for skill in &core.extra {
                match self.extra.last_mut() {
                    Some((name, levels)) if *name == skill.name => levels.push(skill.level),
                    _ => self.extra.push((skill.name.clone(), vec![skill.level])),
                }
            }
            self.pane = 1;
        }
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        self.refresh(core);
        Panel::right("skill_side")
            .resizable(false)
            .exact_size(SIDE_WIDTH)
            .show(ui, |ui| self.show_side(core, ui));
        Panel::bottom("skill_controls").show(ui, |ui| self.show_controls(core, ui));
        ui.horizontal(|ui| {
            ui.label("絞り込み");
            line_edit(ui, 200.0, &mut self.filter);
            if ui
                .add_enabled(!self.filter.is_empty(), egui::Button::new("クリア"))
                .clicked()
            {
                self.filter.clear();
            }
        });
        ScrollArea::vertical()
            .id_salt("skill_list")
            .auto_shrink([false; 2])
            .show(ui, |ui| self.show_skills(core, ui));
    }

    fn show_skills(&mut self, core: &Core, ui: &mut Ui) {
        let skills = &core.sim.masters.skills;
        let filter = self.filter.trim().to_lowercase();
        for (category, list) in &self.categories {
            let shown = list.iter().copied();
            let shown: Vec<usize> = shown
                .filter(|index| skills[*index].name.to_lowercase().contains(&filter))
                .collect();
            if shown.is_empty() {
                continue;
            }
            CollapsingHeader::new(RichText::new(category).strong())
                .id_salt(category)
                .default_open(true)
                // A filter shows what it finds, folded or not.
                .open((!filter.is_empty()).then_some(true))
                .show(ui, |ui| {
                    let cell = NAME_WIDTH + GAP + FIXED_WIDTH + 14.0;
                    let columns = (ui.available_width() / cell).floor().max(1.0) as usize;
                    let rows = shown.len().div_ceil(columns);
                    let size = vec2(ui.available_width(), rows as f32 * ROW_HEIGHT);
                    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    for (place, index) in shown.into_iter().enumerate() {
                        let (column, row) = (place % columns, place / columns);
                        let at = vec2(column as f32 * cell, row as f32 * ROW_HEIGHT);
                        let rect = Rect::from_min_size(area.min + at, vec2(cell, ROW_HEIGHT));
                        if ui.is_rect_visible(rect) {
                            let layout = Layout::left_to_right(egui::Align::Center);
                            let builder = UiBuilder::new().max_rect(rect).layout(layout);
                            let mut ui = ui.new_child(builder.id_salt(index));
                            ui.spacing_mut().item_spacing.x = GAP;
                            show_skill(&mut ui, &skills[index], &mut self.choices[index]);
                        }
                    }
                });
        }
    }

    fn show_controls(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.add_space(4.0);
        let mut removed = None;
        ui.horizontal(|ui| {
            ui.label("選択中");
            // Always as high, so nothing moves when the first skill is picked.
            ScrollArea::horizontal()
                .id_salt("chosen")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_min_height(28.0);
                    let mut any = false;
                    for skill in self.skills(core) {
                        any = true;
                        let fixed = if skill.is_fixed { " 固定" } else { "" };
                        let text = format!("{} Lv{}{fixed}  ×", skill.name, skill.level);
                        if ui
                            .button(text)
                            .on_hover_text("クリックで選択を外します")
                            .clicked()
                        {
                            removed = Some(skill.name);
                        }
                    }
                    if !any {
                        ui.weak("スキルを選んでください");
                    }
                });
        });
        if let Some(name) = removed {
            self.set(core, &name, 0, false);
        }
        ui.separator();
        ui.horizontal(|ui| {
            egui::Grid::new("condition")
                .num_columns(4)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("武器スロ");
                    combo(ui, 90.0, "slots", &mut self.slots, &self.slot_choices);
                    ui.label("防御力");
                    line_edit(ui, 60.0, &mut self.def);
                    ui.end_row();
                    ui.label("性別");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.female, false, "男性");
                        ui.radio_value(&mut self.female, true, "女性");
                    });
                    ui.label("頑張り度");
                    line_edit(ui, 60.0, &mut self.limit).on_hover_text("1 回の検索で出す件数です");
                    ui.end_row();
                });
            ui.separator();
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label("耐性");
                    resist_edits(ui, 34.0, &mut self.resists);
                });
                ui.checkbox(&mut self.ideal, "理想錬成を使う");
                self.prefer_real &= self.ideal;
                self.skip_abstract &= self.prefer_real;
                ui.add_enabled_ui(self.ideal, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.prefer_real, "既存装備を優先");
                        let skip = &mut self.skip_abstract;
                        let skip = egui::Checkbox::new(skip, "既存装備で組めれば除外");
                        ui.add_enabled(self.prefer_real, skip)
                            .on_hover_text("同等の既存装備で組める場合を除外します");
                    });
                });
            });
        });
        ui.horizontal(|ui| {
            let size = vec2(150.0, 32.0);
            let search = egui::Button::new(RichText::new("検索する").strong());
            let search = search.fill(ui.visuals().selection.bg_fill).min_size(size);
            if ui.add(search).clicked() {
                let default = number(&core.view.default_limit);
                let limit = self.limit.trim().parse().unwrap_or(default);
                core.start_search(self.make_condition(core), limit);
            }
            let extra = egui::Button::new("追加スキル検索する").min_size(size);
            let hint = "今の条件にさらに足せるスキルとレベルを調べます";
            if ui.add(extra).on_hover_text(hint).clicked() {
                core.start_extra_search(self.make_condition(core));
            }
            let reset = egui::Button::new("検索条件をリセット").min_size(size);
            if ui.add(reset).clicked() {
                let message = "選択中の検索条件を全てリセットします。\nよろしいですか？";
                core.ask(
                    "検索条件リセット",
                    message.to_string(),
                    Action::ResetCondition,
                );
            }
        });
        ui.add_space(4.0);
    }

    fn show_side(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (index, name) in PANES.iter().enumerate() {
                ui.selectable_value(&mut self.pane, index, *name);
            }
        });
        ui.separator();
        ScrollArea::vertical()
            .id_salt(("side", self.pane))
            .auto_shrink([false; 2])
            .show(ui, |ui| match self.pane {
                0 => {
                    let masters = &core.sim.masters;
                    let recent = masters.recent_skill_names.iter().map(|name| {
                        let max = masters.skill_max_level(name);
                        (name.clone(), (1..=max).collect())
                    });
                    let recent: Vec<(String, Vec<i32>)> = recent.collect();
                    self.show_levels(core, ui, &recent, "検索に使ったスキルがここに並びます。");
                }
                1 => {
                    let extra = std::mem::take(&mut self.extra);
                    let text = "「追加スキル検索する」の結果がここに並びます。";
                    self.show_levels(core, ui, &extra, text);
                    self.extra = extra;
                }
                _ => self.show_conditions(core, ui),
            });
    }

    // Skills with a button for each level, which picks it.
    fn show_levels(
        &mut self,
        core: &Core,
        ui: &mut Ui,
        skills: &[(String, Vec<i32>)],
        empty: &str,
    ) {
        if skills.is_empty() {
            ui.weak(empty);
        }
        for (name, levels) in skills {
            let mut masters = core.sim.masters.skills.iter();
            let index = masters.position(|skill| skill.name == *name);
            let now = index.map_or(0, |index| self.choices[index].level);
            ui.horizontal(|ui| {
                // A fixed width lines the levels up.
                let size = vec2(134.0, 24.0);
                let left = Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(size, left, |ui| {
                    ui.set_min_width(size.x);
                    ui.add(Label::new(name).truncate());
                });
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.spacing_mut().button_padding.x = 6.0;
                for level in levels {
                    let text = level.to_string();
                    if ui.selectable_label(now == *level, text).clicked() {
                        self.set(core, name, *level, false);
                    }
                }
            });
        }
    }

    fn show_conditions(&mut self, core: &mut Core, ui: &mut Ui) {
        if wide_button(ui, true, "現在の検索条件を保存する") {
            let known = &core.sim.masters.my_conditions;
            let mut names = (1..).map(|index| format!("検索条件{index}"));
            let free = |name: &String| !known.iter().any(|c| c.disp_name == *name);
            let name = names.find(free).unwrap_or_default();
            let mut condition = self.make_condition(core);
            condition.disp_name.clone_from(&name);
            let result = core.sim.add_my_condition(condition);
            core.report(result, format!("マイ検索条件登録完了：{name}"));
        }
        let conditions = core.sim.masters.my_conditions.clone();
        for (index, condition) in conditions.iter().enumerate() {
            ui.separator();
            let name = &condition.disp_name;
            match &mut self.rename {
                Some((renamed, text)) if *renamed == index => {
                    let mut done = false;
                    let mut cancel = false;
                    ui.horizontal(|ui| {
                        let edit = line_edit(ui, 150.0, text);
                        let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                        done = ui.button("確定").clicked() || edit.lost_focus() && enter;
                        cancel = ui.button("取消").clicked();
                    });
                    let text = text.trim().to_string();
                    if done && !text.is_empty() {
                        let mut condition = condition.clone();
                        condition.disp_name.clone_from(&text);
                        let result = core.sim.update_my_condition(&condition);
                        core.report(result, format!("マイ検索条件名前変更完了：{text}"));
                    }
                    if done || cancel {
                        self.rename = None;
                    }
                }
                _ => {
                    ui.strong(name);
                }
            }
            ui.horizontal(|ui| {
                if ui.button("適用").clicked() {
                    self.apply(core, condition);
                    core.status = format!("マイ検索条件反映完了：{name}");
                }
                if ui.button("名前変更").clicked() {
                    self.rename = Some((index, name.clone()));
                }
                if ui.button("削除").clicked() {
                    // The index would name another condition afterwards.
                    self.rename = None;
                    let message = format!("マイ検索条件「{name}」を削除します。\nよろしいですか？");
                    let action = Action::DeleteCondition(condition.clone());
                    core.ask("マイ検索条件削除", message, action);
                }
            });
            CollapsingHeader::new("詳細")
                .id_salt(("condition", index))
                .show(ui, |ui| ui.label(condition.description()));
        }
    }
}

fn show_skill(ui: &mut Ui, skill: &Skill, choice: &mut Choice) {
    let label = |level: i32| match level {
        0 => skill.name.clone(),
        _ => format!("{} Lv{level}", skill.name),
    };
    let mut text = RichText::new(label(choice.level));
    if choice.is_set() {
        text = text.color(if ui.visuals().dark_mode {
            HIGHLIGHT_DARK
        } else {
            HIGHLIGHT_LIGHT
        });
    }
    ComboBox::from_id_salt("level")
        .width(NAME_WIDTH)
        .truncate()
        .selected_text(text)
        .show_ui(ui, |ui| {
            for level in 0..=skill.level {
                ui.selectable_value(&mut choice.level, level, label(level));
            }
        });
    ComboBox::from_id_salt("fixed")
        .width(FIXED_WIDTH)
        .selected_text(if choice.fixed { "固定" } else { "以上" })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut choice.fixed, false, "以上");
            ui.selectable_value(&mut choice.fixed, true, "固定");
        });
}
