use super::*;
use crate::app::{texts, Action};
use crate::grid::Cell;

const COLUMNS: [(&str, f32, bool); 8] = [
    ("テーブル", 84.0, false),
    ("名前", 140.0, false),
    ("スロット", 80.0, true),
    ("部位制限", 100.0, false),
    ("追加スキル", 230.0, false),
    ("削除スキル", 130.0, false),
    ("有効化", 70.0, false),
    ("必須化", 70.0, false),
];
const ENABLED: usize = 6;
const COSTS: [&str; 5] = ["c3", "c6", "c9", "c12", "c15"];

const HOWTO: &str = "■ナニコレ
テーブル単位で、「ここまでなら引くまで錬成する」のような、自分が理想とする錬成を登録できます。
スキル選択タブにて「理想錬成を使う」をオンにすると、登録した理想錬成情報を使って検索します。

■注意
・「理想錬成を使う」をオンにしないと機能しません。
・理想錬成を適用した装備の固定・除外設定はベース防具の固定・除外設定に準じます。
・特定の理想錬成自体を有効・無効にしたい場合はこの画面で行ってください。
・装飾品と錬成追加スキルのパターンは1種類しか提示されません(つまり、入れ替えが可能な場合があります)。
・本来存在しない錬成も登録できてしまいます。

■使用例１
「T6で『スキル1つ欠けのs3』『スキル1つ欠けのs2c3』『スキル1つ欠けのs1c15』『s2』『c3s1』『c15』までなら頑張る。何を錬成するといい？」
部位制限を『全部位可』にして、これらを登録してシミュしてください。
(スキルの欠けは、『どれか1つをLv-1』を選択すれば全パターン検索します。)
候補に出てきた装備が狙い目です。

■使用例２
「T6で6番目欠けのs4引いたけど何に移植すればいい？」
部位制限を『一部位のみ』にして、これを登録してシミュしてください。
候補に出てきた装備が狙い目です。
ただし、検索結果は『移植が成功した場合』の結果であり、移植が成功することを保証するものではありません。

■備考
・指定したコストより低コストのスキルも計算対象です(例えばc9を1つ指定した場合、その枠に回復量UP(c3)が入ることもあります)。";

pub struct IdealTab {
    grid: Grid,
    skill_names: Vec<String>,
    levels: Vec<String>,
    tables: Vec<String>,
    slot_counts: Vec<String>,
    minus_choices: Vec<String>,

    table: usize,
    include_lower: bool,
    name: String,
    slots: usize,
    costs: [String; 5],
    skills: Vec<AddedSkill>,
    // Index in `minus_choices`: nothing, any skill, or the skill at a place.
    minuses: Vec<usize>,
    is_one: bool,
    show_howto: bool,
    data_version: u64,
}

impl IdealTab {
    pub fn new(core: &Core) -> IdealTab {
        let levels = strings([3, 2, 1]);
        let count = core.sim.logic.max_augmentation_skill_count_actual.max(1) as usize;
        let mut minus_choices = strings(["-", "どれか1つをLv-1"]);
        minus_choices.extend((1..=12).map(|place| format!("{place}番目をLv-1")));
        IdealTab {
            grid: Grid::new("ideals", &COLUMNS, true),
            skill_names: skill_names(core),
            skills: AddedSkill::list(&[], &levels, count),
            levels,
            tables: strings([1, 2, 3, 4, 5, 6, 13]),
            slot_counts: strings(0..=6),
            minus_choices,
            table: 5,
            include_lower: false,
            name: String::new(),
            slots: 0,
            costs: COSTS.map(|_| "0".to_string()),
            minuses: vec![0; count],
            is_one: false,
            show_howto: false,
            data_version: 0,
        }
    }

    // The input as an ideal augmentation with the id and flags of `old`.
    fn make(&self, core: &Core, old: IdealAugmentation) -> IdealAugmentation {
        let masters = &core.sim.masters;
        let table = number(&self.tables[self.table]);
        let mut disp_name = self.name.trim().to_string();
        if disp_name.is_empty() {
            disp_name = masters.make_ideal_augmentation_default_disp_name(table);
        }
        let minuses = self.minuses.iter().filter(|choice| **choice > 0);
        IdealAugmentation {
            disp_name,
            table,
            is_include_lower: self.include_lower,
            slot_increment: number(&self.slot_counts[self.slots]),
            skills: AddedSkill::collect(&self.skills, &self.levels, masters),
            generic_skills: self.costs.each_ref().map(|text| number(text).max(0)),
            skill_minuses: minuses.map(|choice| *choice as i32 - 1).collect(),
            is_one: self.is_one,
            ..old
        }
    }

    fn fill(&mut self, ideal: &IdealAugmentation) {
        let table = index_of(&self.tables, &ideal.table.to_string());
        self.table = table.unwrap_or(self.table);
        self.include_lower = ideal.is_include_lower;
        self.name.clone_from(&ideal.disp_name);
        let slots = index_of(&self.slot_counts, &ideal.slot_increment.to_string());
        self.slots = slots.unwrap_or(0);
        self.costs = ideal.generic_skills.map(|count| count.to_string());
        self.skills = AddedSkill::list(&ideal.skills, &self.levels, self.skills.len());
        self.minuses.fill(0);
        for (choice, place) in self.minuses.iter_mut().zip(&ideal.skill_minuses) {
            let index = usize::try_from(place + 1).unwrap_or(0);
            *choice = index.min(self.minus_choices.len() - 1);
        }
        self.is_one = ideal.is_one;
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        if self.data_version != core.data_version {
            self.data_version = core.data_version;
            let rows = core.sim.masters.ideals.iter().map(|ideal| {
                let tables = if ideal.is_include_lower {
                    "以下"
                } else {
                    "のみ"
                };
                let parts = if ideal.is_one {
                    "一部位のみ"
                } else {
                    "全部位可"
                };
                let mut cells = texts([
                    format!("{}{tables}", ideal.table),
                    ideal.disp_name.clone(),
                    ideal.slot_increment.to_string(),
                    parts.to_string(),
                    ideal.simple_skill_description(),
                    ideal.simple_skill_minus_description(),
                ]);
                cells.push(Cell::Check(ideal.is_enabled));
                cells.push(Cell::Check(ideal.is_required));
                cells
            });
            self.grid.set_rows(rows.collect());
        }
        input_panel(ui, "ideal_input", 390.0, |ui| {
            self.show_input(core, ui);
            self.show_buttons(core, ui);
        });
        self.show_table(core, ui);
        egui::Window::new("理想錬成の使い方")
            .open(&mut self.show_howto)
            .default_size([560.0, 480.0])
            .default_pos([420.0, 80.0])
            .show(ui.ctx(), |ui| text_area(ui, "howto", HOWTO));
    }

    fn show_input(&mut self, core: &Core, ui: &mut Ui) {
        if wide_button(ui, true, "使い方を見る") {
            self.show_howto = !self.show_howto;
        }
        egui::Grid::new("ideal_grid").num_columns(2).show(ui, |ui| {
            ui.label("テーブル");
            ui.horizontal(|ui| {
                combo(ui, 70.0, "ideal_table", &mut self.table, &self.tables);
                ui.checkbox(&mut self.include_lower, "下位テーブルを含む");
            });
            ui.end_row();
            ui.label("名前");
            line_edit(ui, 230.0, &mut self.name).on_hover_text("空欄なら自動で付けます");
            ui.end_row();
            ui.label("スロット追加数");
            combo(ui, 70.0, "ideal_slots", &mut self.slots, &self.slot_counts);
            ui.end_row();
            ui.label("部位制限");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.is_one, false, "全部位可");
                ui.radio_value(&mut self.is_one, true, "一部位のみ");
            });
            ui.end_row();
        });
        ui.separator();
        ui.label("追加スキル (コスト別の数)");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (name, value) in COSTS.iter().zip(&mut self.costs) {
                ui.label(*name);
                line_edit(ui, 32.0, value);
            }
        });
        ui.label("追加スキル (具体的に指定)");
        let (names, levels) = (&self.skill_names, &self.levels);
        AddedSkill::show(ui, core, "ideal_skill", &mut self.skills, names, levels);
        ui.separator();
        ui.label("削除スキル (ベース防具のスキルの位置)");
        ui.horizontal_wrapped(|ui| {
            for (index, choice) in self.minuses.iter_mut().enumerate() {
                combo(
                    ui,
                    160.0,
                    ("ideal_minus", index),
                    choice,
                    &self.minus_choices,
                );
            }
        });
    }

    fn show_buttons(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.add_space(6.0);
        if wide_button(ui, true, "追加する") {
            let new = IdealAugmentation {
                name: simmodel::Uuid::new_v4().to_string(),
                ..Default::default()
            };
            let ideal = self.make(core, new);
            let done = format!("理想錬成追加完了：{}", ideal.disp_name);
            let result = core.sim.add_ideal_augmentation(ideal);
            core.report(result, done);
        }
        let row = self.grid.selected;
        let old = row
            .and_then(|row| core.sim.masters.ideals.get(row))
            .cloned();
        let on = old.is_some();
        ui.separator();
        let fill = wide_button(ui, on, "選択中の理想錬成の内容を入力欄に反映");
        let overwrite = wide_button(ui, on, "入力欄の内容を選択中の理想錬成に上書き");
        if let Some(old) = old {
            if fill {
                self.fill(&old);
                core.status = format!("理想錬成読込完了：{}", old.disp_name);
            }
            if overwrite {
                let ideal = self.make(core, old);
                let result = core.sim.update_ideal_augmentation(&ideal);
                let done = format!("理想錬成上書き完了：{}", ideal.disp_name);
                if core.report(result, done).is_some() {
                    core.drop_stale_results();
                }
            }
        }
        ui.separator();
        for on in [true, false] {
            let word = if on { "有効化" } else { "無効化" };
            if wide_button(ui, true, &format!("全ての理想錬成を{word}")) {
                let result = core.sim.enable_all_ideals(on);
                core.report(result, format!("理想錬成の全{word}完了"));
            }
        }
    }

    fn show_table(&mut self, core: &mut Core, ui: &mut Ui) {
        let count = core.sim.masters.ideals.len();
        let event = table_with_buttons(ui, &mut self.grid, count, "選択中の理想錬成を削除");
        match event {
            Some(GridEvent::Move(from, to)) => {
                let result = core.sim.move_ideals(from, to);
                if core.report(result, "理想錬成移動完了").is_some() {
                    self.grid.selected = Some(to);
                }
            }
            Some(GridEvent::Check(row, column, value)) => {
                let ideal = &core.sim.masters.ideals[row];
                let (name, disp) = (ideal.name.clone(), ideal.disp_name.clone());
                let (enabled, required) = if column == ENABLED {
                    (value, ideal.is_required)
                } else {
                    (ideal.is_enabled, value)
                };
                let result = core.sim.set_ideal_flags(&name, enabled, required);
                core.report(result, format!("理想錬成設定完了：{disp}"));
            }
            Some(GridEvent::Delete(row)) => {
                let ideal = core.sim.masters.ideals[row].clone();
                let uses = |equip: &&Equipment| matches!(&equip.ideal, Some(used) if used.name == ideal.name);
                let mut sets = core.sim.masters.my_sets.iter();
                let mut message = format!("理想錬成「{}」を削除します。\n", ideal.disp_name);
                if sets.any(|set| set.equipments().iter().any(uses)) {
                    message += "この理想錬成を利用しているマイセットも同時に削除されます。\n";
                }
                message += "よろしいですか？";
                core.ask("理想錬成削除", message, Action::DeleteIdeal(ideal));
            }
            _ => {}
        }
    }
}
