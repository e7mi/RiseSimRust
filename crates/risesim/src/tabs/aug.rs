use super::*;
use crate::app::{texts, Action};

const KINDS: [EquipKind; 5] = [
    EquipKind::Head,
    EquipKind::Body,
    EquipKind::Arm,
    EquipKind::Waist,
    EquipKind::Leg,
];

const COLUMNS: [(&str, f32, bool); 11] = [
    ("部位", 52.0, false),
    ("ベース防具", 150.0, false),
    ("名前", 160.0, false),
    ("防御", 52.0, true),
    ("スロット", 80.0, false),
    ("火", 40.0, true),
    ("水", 40.0, true),
    ("雷", 40.0, true),
    ("氷", 40.0, true),
    ("龍", 40.0, true),
    ("追加スキル", 230.0, false),
];

pub struct AugTab {
    pub grid: Grid,
    skill_names: Vec<String>,
    levels: Vec<String>,
    slot_choices: Vec<String>,
    kind_names: Vec<String>,
    kind: usize,
    // Armor of the chosen part that can be augmented.
    bases: Vec<Equipment>,
    base_names: Vec<String>,
    base: String,
    name: String,
    def: String,
    slots: usize,
    // Fire, water, thunder, ice, dragon.
    resists: [String; 5],
    skills: Vec<AddedSkill>,
    data_version: u64,
}

impl AugTab {
    pub fn new(core: &Core) -> AugTab {
        let levels = strings([3, 2, 1, -1, -2, -3]);
        let count = core.sim.logic.max_augmentation_skill_count_actual.max(1);
        let mut tab = AugTab {
            grid: Grid::new("augmentations", &COLUMNS, true),
            skill_names: skill_names(core),
            skills: AddedSkill::list(&[], &levels, count as usize),
            levels,
            slot_choices: slot_choices(core.view.max_slot_size),
            kind_names: strings(KINDS.map(|kind| kind.str_ja())),
            kind: 0,
            bases: Vec::new(),
            base_names: Vec::new(),
            base: String::new(),
            name: String::new(),
            def: String::new(),
            slots: 0,
            resists: Default::default(),
            data_version: 0,
        };
        tab.offer_bases(core);
        tab
    }

    fn offer_bases(&mut self, core: &Core) {
        let masters = &core.sim.masters;
        let armors = match KINDS[self.kind] {
            EquipKind::Head => &masters.original_heads,
            EquipKind::Body => &masters.original_bodys,
            EquipKind::Arm => &masters.original_arms,
            EquipKind::Waist => &masters.original_waists,
            _ => &masters.original_legs,
        };
        let armors = armors.iter().filter(|e| e.rare == 0 || e.rare >= 8);
        self.bases = armors.cloned().collect();
        self.base_names = strings(self.bases.iter().map(|equip| equip.disp_name()));
        self.base.clear();
    }

    fn base(&self) -> Option<&Equipment> {
        let index = index_of(&self.base_names, self.base.trim())?;
        self.bases.get(index)
    }

    fn make(&self, core: &Core, id: String) -> Option<Augmentation> {
        let base = self.base()?;
        let masters = &core.sim.masters;
        let mut disp_name = self.name.trim().to_string();
        if disp_name.is_empty() {
            disp_name = masters.make_augmentation_default_disp_name(&base.name);
        }
        let [slot1, slot2, slot3] = parse_slots(&self.slot_choices[self.slots]);
        let [fire, water, thunder, ice, dragon] = self.resists.each_ref().map(|t| number(t));
        Some(Augmentation {
            name: id,
            disp_name,
            kind: KINDS[self.kind],
            base_name: base.name.clone(),
            slot1,
            slot2,
            slot3,
            def: number(&self.def),
            fire,
            water,
            thunder,
            ice,
            dragon,
            skills: AddedSkill::collect(&self.skills, &self.levels, masters),
        })
    }

    fn fill(&mut self, core: &Core, aug: &Augmentation) {
        self.kind = KINDS.iter().position(|k| *k == aug.kind).unwrap_or(0);
        self.offer_bases(core);
        let base = self.bases.iter().find(|equip| equip.name == aug.base_name);
        self.base = base.map(|equip| equip.disp_name()).unwrap_or_default();
        self.name.clone_from(&aug.disp_name);
        self.def = aug.def.to_string();
        self.slots = index_of(&self.slot_choices, &aug.slot_disp()).unwrap_or(0);
        let resists = [aug.fire, aug.water, aug.thunder, aug.ice, aug.dragon];
        self.resists = resists.map(|value| value.to_string());
        self.skills = AddedSkill::list(&aug.skills, &self.levels, self.skills.len());
    }

    fn add(&mut self, core: &mut Core) {
        let Some(aug) = self.make(core, simmodel::Uuid::new_v4().to_string()) else {
            core.status = "ベース防具を選択してください".to_string();
            return;
        };
        let done = format!("錬成防具追加完了：{}", aug.disp_name);
        let result = core.sim.add_augmentation(aug);
        core.report(result, done);
    }

    fn overwrite(&mut self, core: &mut Core, old: &Augmentation) {
        let Some(aug) = self.make(core, old.name.clone()) else {
            core.status = "ベース防具を選択してください".to_string();
            return;
        };
        if aug.kind != old.kind || aug.base_name != old.base_name {
            self.add(core);
            return;
        }
        let result = core.sim.update_augmentation(&aug);
        let done = format!("錬成防具上書き完了：{}", aug.disp_name);
        if core.report(result, done).is_some() {
            core.drop_stale_results();
        }
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        if self.data_version != core.data_version {
            self.data_version = core.data_version;
            let rows = core.sim.masters.augmentations.iter().map(|aug| {
                texts([
                    aug.kind_str().to_string(),
                    aug.base_name.clone(),
                    aug.disp_name.clone(),
                    aug.def.to_string(),
                    aug.slot_disp(),
                    aug.fire.to_string(),
                    aug.water.to_string(),
                    aug.thunder.to_string(),
                    aug.ice.to_string(),
                    aug.dragon.to_string(),
                    aug.skills_disp(),
                ])
            });
            self.grid.set_rows(rows.collect());
        }
        input_panel(ui, "aug_input", 390.0, |ui| {
            self.show_input(core, ui);
            self.show_buttons(core, ui);
        });
        let count = core.sim.masters.augmentations.len();
        let event = table_with_buttons(ui, &mut self.grid, count, "選択中の錬成防具を削除");
        match event {
            Some(GridEvent::Move(from, to)) => {
                let result = core.sim.move_augmentation(from, to);
                if core.report(result, "錬成防具移動完了").is_some() {
                    self.grid.selected = Some(to);
                }
            }
            Some(GridEvent::Delete(row)) => ask_delete(core, row),
            _ => {}
        }
    }

    fn show_input(&mut self, core: &Core, ui: &mut Ui) {
        egui::Grid::new("aug_grid").num_columns(2).show(ui, |ui| {
            ui.label("部位");
            if combo(ui, 110.0, "aug_kind", &mut self.kind, &self.kind_names) {
                self.offer_bases(core);
            }
            ui.end_row();
            ui.label("ベース防具");
            let id = field("aug_base", 0);
            if search_edit(ui, 230.0, id, "防具名", &mut self.base, &self.base_names) {
                if let Some(base) = self.base() {
                    let slots = format!("{}-{}-{}", base.slot1, base.slot2, base.slot3);
                    self.slots = index_of(&self.slot_choices, &slots).unwrap_or(0);
                }
            }
            ui.end_row();
            ui.label("名前");
            line_edit(ui, 230.0, &mut self.name).on_hover_text("空欄なら自動で付けます");
            ui.end_row();
            ui.label("防御力増減");
            line_edit(ui, 70.0, &mut self.def);
            ui.end_row();
            ui.label("スロット(変更後)");
            combo(ui, 110.0, "aug_slots", &mut self.slots, &self.slot_choices);
            ui.end_row();
        });
        ui.label("属性値増減");
        resist_edits(ui, 40.0, &mut self.resists);
        ui.label("追加スキル");
        let (names, levels) = (&self.skill_names, &self.levels);
        AddedSkill::show(ui, core, "aug_skill", &mut self.skills, names, levels);
    }

    fn show_buttons(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.add_space(6.0);
        if wide_button(ui, true, "追加する") {
            self.add(core);
        }
        ui.separator();
        let row = self.grid.selected;
        let old = row.and_then(|row| core.sim.masters.augmentations.get(row));
        let old = old.cloned();
        let on = old.is_some();
        let fill = wide_button(ui, on, "選択中の錬成防具の内容を入力欄に反映");
        let overwrite = wide_button(ui, on, "入力欄の内容を選択中の錬成防具に上書き");
        ui.weak("ベース防具が違う場合は、上書きせず新規に追加します。");
        let Some(old) = old else {
            return;
        };
        if fill {
            self.fill(core, &old);
            core.status = format!("錬成防具読込完了：{}", old.disp_name);
        }
        if overwrite {
            self.overwrite(core, &old);
        }
    }
}

fn ask_delete(core: &mut Core, row: usize) {
    let aug = core.sim.masters.augmentations[row].clone();
    let mut message = format!("錬成防具「{}」を削除します。\n", aug.disp_name);
    let mut sets = core.sim.masters.my_sets.iter();
    if sets.any(|set| set.has_equipment(&aug.name)) {
        message += "この錬成防具を利用しているマイセットも同時に削除されます。\n";
    }
    message += "よろしいですか？";
    core.ask("錬成防具削除", message, Action::DeleteAugmentation(aug));
}
