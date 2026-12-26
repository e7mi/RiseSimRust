// C# SimModel/Model 相当のモデル群。Masters は static ではなく struct として保持し、
// C# で Masters 静的参照に依存していたメソッドは &Masters を引数に取る。
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sex {
    All = 0,
    Male = 1,
    Female = 2,
}

impl Sex {
    pub fn str_ja(&self) -> &'static str {
        match self {
            Sex::Male => "男性",
            Sex::Female => "女性",
            Sex::All => "",
        }
    }

    pub fn from_str_ja(s: &str) -> Sex {
        if Sex::Male.str_ja() == s {
            Sex::Male
        } else if Sex::Female.str_ja() == s {
            Sex::Female
        } else {
            Sex::All
        }
    }

    // condition.csv には C# の enum 名 (male/female/all) で書き出されている
    pub fn to_csv_str(&self) -> &'static str {
        match self {
            Sex::Male => "male",
            Sex::Female => "female",
            Sex::All => "all",
        }
    }

    pub fn from_csv_str(s: &str) -> Sex {
        // C# は "male" なら male、それ以外はすべて female として読んでいる
        if s == "male" {
            Sex::Male
        } else {
            Sex::Female
        }
    }

    pub fn from_i32(v: i32) -> Sex {
        match v {
            1 => Sex::Male,
            2 => Sex::Female,
            _ => Sex::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EquipKind {
    Head,
    Body,
    Arm,
    Waist,
    Leg,
    Deco,
    Charm,
    GSkill,
    Error,
}

impl EquipKind {
    pub fn str_ja(&self) -> &'static str {
        match self {
            EquipKind::Head => "頭",
            EquipKind::Body => "胴",
            EquipKind::Arm => "腕",
            EquipKind::Waist => "腰",
            EquipKind::Leg => "足",
            EquipKind::Deco => "装飾品",
            EquipKind::Charm => "護石",
            EquipKind::GSkill => "錬成",
            EquipKind::Error => "",
        }
    }

    pub fn str_with_colon(&self) -> String {
        format!("{}：", self.str_ja())
    }

    pub fn from_str_ja(s: &str) -> EquipKind {
        match s {
            "頭" => EquipKind::Head,
            "胴" => EquipKind::Body,
            "腕" => EquipKind::Arm,
            "腰" => EquipKind::Waist,
            "足" | "脚" => EquipKind::Leg, // 脚は誤記だが受け付ける
            _ => EquipKind::Error,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CludeKind {
    Exclude = 0,
    Include = 1,
}

impl CludeKind {
    pub fn from_i32(v: i32) -> CludeKind {
        if v == 1 {
            CludeKind::Include
        } else {
            CludeKind::Exclude
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clude {
    pub name: String,
    pub kind: CludeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub level: i32,
    pub is_additional: bool,
    pub is_fixed: bool,
    pub category: String,
    pub specific_names: BTreeMap<i32, String>,
}

impl Skill {
    pub fn new(name: &str, level: i32) -> Skill {
        Skill {
            name: name.to_string(),
            level,
            is_additional: false,
            is_fixed: false,
            category: "未分類".to_string(),
            specific_names: BTreeMap::new(),
        }
    }

    pub fn with_category(name: &str, level: i32, category: Option<&str>) -> Skill {
        let mut s = Skill::new(name, level);
        if let Some(c) = category {
            if !c.is_empty() {
                s.category = c.to_string();
            }
        }
        s
    }

    pub fn additional(name: &str, level: i32) -> Skill {
        let mut s = Skill::new(name, level);
        s.is_additional = true;
        s
    }

    // C# の Skill.Category は空なら "未分類" にフォールバックする
    pub fn normalize_category(category: &str) -> String {
        if category.is_empty() {
            "未分類".to_string()
        } else {
            category.to_string()
        }
    }

    // C# Skill.Description。Name が空白か Level==0 なら空文字列
    pub fn description(&self) -> String {
        if self.name.trim().is_empty() || self.level == 0 {
            return String::new();
        }
        format!(
            "{}{}Lv{}",
            if self.is_additional { "(追加)" } else { "" },
            self.name,
            self.level
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Augmentation {
    pub name: String,
    pub disp_name: String,
    pub kind: EquipKind,
    pub base_name: String,
    pub slot1: i32,
    pub slot2: i32,
    pub slot3: i32,
    pub def: i32,
    pub fire: i32,
    pub water: i32,
    pub thunder: i32,
    pub ice: i32,
    pub dragon: i32,
    pub skills: Vec<Skill>,
}

impl Default for Augmentation {
    fn default() -> Self {
        Augmentation {
            name: String::new(),
            disp_name: String::new(),
            kind: EquipKind::Error,
            base_name: String::new(),
            slot1: 0,
            slot2: 0,
            slot3: 0,
            def: 0,
            fire: 0,
            water: 0,
            thunder: 0,
            ice: 0,
            dragon: 0,
            skills: Vec::new(),
        }
    }
}

impl Augmentation {
    pub fn kind_str(&self) -> &'static str {
        self.kind.str_ja()
    }

    pub fn slot_disp(&self) -> String {
        format!("{}-{}-{}", self.slot1, self.slot2, self.slot3)
    }

    pub fn skills_disp(&self) -> String {
        let mut sb = String::new();
        let mut first = true;
        for skill in &self.skills {
            if !first {
                sb.push_str(", ");
            }
            sb.push_str(&skill.description());
            first = false;
        }
        sb
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IdealAugmentation {
    pub name: String,
    pub disp_name: String,
    pub table: i32,
    pub is_include_lower: bool,
    pub slot_increment: i32,
    pub skills: Vec<Skill>,
    pub generic_skills: [i32; 5],
    pub skill_minuses: Vec<i32>,
    pub is_one: bool,
    pub is_enabled: bool,
    pub is_required: bool,
}

impl Default for IdealAugmentation {
    fn default() -> Self {
        IdealAugmentation {
            name: String::new(),
            disp_name: String::new(),
            table: 0,
            is_include_lower: false,
            slot_increment: 0,
            skills: Vec::new(),
            generic_skills: [0; 5],
            skill_minuses: Vec::new(),
            is_one: false,
            is_enabled: true,
            is_required: false,
        }
    }
}

impl IdealAugmentation {
    // C# SimpleSkillDiscription (原文の綴り Discription に合わせず Rust らしく description)
    pub fn simple_skill_description(&self) -> String {
        let mut first = true;
        let mut sb = String::new();
        for skill in &self.skills {
            if !first {
                sb.push_str(", ");
            }
            first = false;
            sb.push_str(&skill.description());
        }
        for (i, &g) in self.generic_skills.iter().enumerate() {
            if g > 0 {
                if !first {
                    sb.push_str(", ");
                }
                first = false;
                sb.push_str(&format!("c{}スキル +{}", i * 3 + 3, g));
            }
        }
        sb
    }

    pub fn simple_skill_minus_description(&self) -> String {
        let mut first = true;
        let mut sb = String::new();
        for index in &self.skill_minuses {
            if !first {
                sb.push_str(", ");
            }
            first = false;
            if *index == 0 {
                sb.push_str("どれか1つ");
            } else {
                sb.push_str(&format!("{index}番目"));
            }
        }
        sb
    }
}

// C# Equipment.cs 相当。
#[derive(Debug, Clone, PartialEq)]
pub struct Equipment {
    pub name: String,
    pub disp_name_override: Option<String>,
    pub sex: Sex,
    pub rare: i32,
    pub slot1: i32,
    pub slot2: i32,
    pub slot3: i32,
    pub mindef: i32,
    pub maxdef: i32,
    pub fire: i32,
    pub water: i32,
    pub thunder: i32,
    pub ice: i32,
    pub dragon: i32,
    pub row_no: i32,
    pub skills: Vec<Skill>,
    pub kind: EquipKind,
    pub base_equipment: Option<Box<Equipment>>,
    pub augmentation_table: i32,
    pub generic_skills: [i32; 5],
    pub ideal: Option<Box<IdealAugmentation>>,
}

impl Default for Equipment {
    fn default() -> Self {
        Equipment {
            name: String::new(),
            disp_name_override: None,
            sex: Sex::All,
            rare: 0,
            slot1: 0,
            slot2: 0,
            slot3: 0,
            mindef: 0,
            maxdef: 0,
            fire: 0,
            water: 0,
            thunder: 0,
            ice: 0,
            dragon: 0,
            row_no: i32::MAX,
            skills: Vec::new(),
            kind: EquipKind::Error,
            base_equipment: None,
            augmentation_table: 0,
            generic_skills: [0; 5],
            ideal: None,
        }
    }
}

impl Equipment {
    pub fn with_kind(kind: EquipKind) -> Equipment {
        Equipment {
            kind,
            ..Default::default()
        }
    }

    // C# MargedSkills (原文の綴り Marged)。同名スキルはレベル加算。
    // ただしコピー元は Skill(name, level) で is_additional 等は引き継がない。
    pub fn merged_skills(&self) -> Vec<Skill> {
        let mut merged: Vec<Skill> = Vec::new();
        for skill in &self.skills {
            let mut is_exist = false;
            for m in merged.iter_mut() {
                if skill.name == m.name {
                    m.level += skill.level;
                    is_exist = true;
                }
            }
            if !is_exist {
                merged.push(Skill::new(&skill.name, skill.level));
            }
        }
        merged
    }

    // C# DispName。護石はスキル・スロットからの特殊生成。
    pub fn disp_name(&self) -> String {
        if let Some(d) = &self.disp_name_override {
            if !d.trim().is_empty() {
                return d.clone();
            }
        }
        if self.kind != EquipKind::Charm || self.name.trim().is_empty() {
            return self.name.clone();
        }
        let mut sb = String::new();
        let mut is_first = true;
        for skill in &self.skills {
            if !is_first {
                sb.push(',');
            }
            sb.push_str(&skill.name);
            sb.push_str(&skill.level.to_string());
            is_first = false;
        }
        if !is_first {
            sb.push(',');
        }
        sb.push_str(&format!("{}-{}-{}", self.slot1, self.slot2, self.slot3));
        sb
    }

    pub fn set_disp_name(&mut self, value: &str) {
        self.disp_name_override = Some(value.to_string());
    }

    // C# DetailDispName。AppendLine は Windows で \r\n だが、
    // 表示用文字列なので \n に統一する (C# との差異は改行のみ・意図的)。
    pub fn detail_disp_name(&self) -> String {
        let base = match &self.base_equipment {
            Some(b) => b,
            None => return self.disp_name(),
        };
        let mut sb = String::new();
        sb.push_str(&self.disp_name());
        sb.push('\n');

        let add_slot_sum =
            (self.slot1 + self.slot2 + self.slot3) - (base.slot1 + base.slot2 + base.slot3);
        sb.push_str(&format!("スロット追加：{add_slot_sum}"));
        sb.push('\n');

        let mut is_first = true;
        for skill in &self.skills {
            if skill.is_additional {
                if is_first {
                    is_first = false;
                } else {
                    sb.push_str(", ");
                }
                sb.push_str(&format!("{}{}", skill.name, signed_num(skill.level)));
            }
        }
        for (i, &level) in self.generic_skills.iter().enumerate() {
            if level != 0 {
                if is_first {
                    is_first = false;
                } else {
                    sb.push_str(", ");
                }
                sb.push_str(&format!("c{}{}", i * 3 + 3, signed_num(level)));
            }
        }
        sb
    }

    pub fn description(&self) -> String {
        if self.name.trim().is_empty() {
            return String::new();
        }
        let mut sb = String::new();
        sb.push_str(&self.disp_name());
        if self.kind != EquipKind::Deco && self.kind != EquipKind::Charm {
            sb.push(',');
            sb.push_str(&format!("{}-{}-{}", self.slot1, self.slot2, self.slot3));
            sb.push('\n');
            sb.push_str(&format!(
                "防御:{}→{},火:{},水:{},雷:{},氷:{},龍:{}",
                self.mindef,
                self.maxdef,
                self.fire,
                self.water,
                self.thunder,
                self.ice,
                self.dragon
            ));
        }
        for skill in &self.skills {
            sb.push('\n');
            sb.push_str(&skill.description());
        }
        for (i, &g) in self.generic_skills.iter().enumerate() {
            if g > 0 {
                sb.push('\n');
                sb.push_str(&format!("c{}スキル +{}", i * 3 + 3, g));
            }
        }

        if let Some(ideal) = &self.ideal {
            sb.push('\n');
            sb.push_str("-----------");
            sb.push('\n');
            sb.push_str("(理想錬成の内容)");
            sb.push('\n');
            sb.push_str(&format!("スロット追加：{}", ideal.slot_increment));
            for skill in &self.skills {
                if skill.is_additional {
                    sb.push('\n');
                    sb.push_str(&skill.description());
                }
            }
            for (i, &g) in self.generic_skills.iter().enumerate() {
                if g > 0 {
                    sb.push('\n');
                    sb.push_str(&format!("c{}スキル +{}", i * 3 + 3, g));
                }
            }
        }

        if let Some(base) = &self.base_equipment {
            sb.push('\n');
            sb.push_str("-----------");
            sb.push('\n');
            sb.push_str("(ベース防具)");
            sb.push('\n');
            sb.push_str(&base.description());
        }

        sb
    }

    pub fn simple_description(&self) -> String {
        let mut sb = String::new();
        sb.push_str(&self.kind.str_with_colon());
        if !self.name.trim().is_empty() {
            sb.push_str(&self.disp_name());
            if self.kind != EquipKind::Deco && self.kind != EquipKind::Charm {
                sb.push(',');
                sb.push_str(&format!("{}-{}-{}", self.slot1, self.slot2, self.slot3));
            }
            for (i, &g) in self.generic_skills.iter().enumerate() {
                for _ in 0..g {
                    sb.push(',');
                    sb.push_str(&format!("c{}", i * 3 + 3));
                }
            }
        }
        sb
    }
}

// C# の $"{$value:+#;-#;}" 相当。正なら +n、負なら -n、0 は "0" ではなく空になる。
// C# カスタム書式 "+#;-#;" はゼロのとき空文字列。
fn signed_num(v: i32) -> String {
    if v > 0 {
        format!("+{v}")
    } else if v < 0 {
        format!("{v}")
    } else {
        String::new()
    }
}

const INVALID_SLOT: &str = "invalid";
const INVALID_GSKILL: &str = "invalid";

// 錬成スキルのコスト帯 (c3..c15) で、高コスト帯の枠を低コストのスキルに回して足りるか。
pub(crate) fn covers_cost(has: &[i32; 5], req: &[i32; 5]) -> bool {
    let mut short = 0;
    for (has, req) in has.iter().zip(req) {
        short = (req - has + short).max(0);
    }
    short == 0
}

// C# EquipSet.cs 相当。Masters 静的依存のあるメソッドは &Masters を取る。
#[derive(Debug, Clone, PartialEq)]
pub struct EquipSet {
    pub head: Equipment,
    pub body: Equipment,
    pub arm: Equipment,
    pub waist: Equipment,
    pub leg: Equipment,
    pub charm: Equipment,
    pub decos: Vec<Equipment>,
    pub generic_skills: Vec<Equipment>,
    pub weapon_slot1: i32,
    pub weapon_slot2: i32,
    pub weapon_slot3: i32,
    pub name: String,
}

impl Default for EquipSet {
    fn default() -> Self {
        EquipSet {
            head: Equipment::with_kind(EquipKind::Head),
            body: Equipment::with_kind(EquipKind::Body),
            arm: Equipment::with_kind(EquipKind::Arm),
            waist: Equipment::with_kind(EquipKind::Waist),
            leg: Equipment::with_kind(EquipKind::Leg),
            charm: Equipment::with_kind(EquipKind::Charm),
            decos: Vec::new(),
            generic_skills: Vec::new(),
            weapon_slot1: 0,
            weapon_slot2: 0,
            weapon_slot3: 0,
            name: "マイセット".to_string(),
        }
    }
}

impl EquipSet {
    pub fn pieces(&self) -> [&Equipment; 6] {
        [
            &self.head,
            &self.body,
            &self.arm,
            &self.waist,
            &self.leg,
            &self.charm,
        ]
    }

    pub(crate) fn pieces_mut(&mut self) -> [&mut Equipment; 6] {
        [
            &mut self.head,
            &mut self.body,
            &mut self.arm,
            &mut self.waist,
            &mut self.leg,
            &mut self.charm,
        ]
    }

    pub fn equipments(&self) -> Vec<&Equipment> {
        let mut ret: Vec<&Equipment> = vec![
            &self.head,
            &self.body,
            &self.arm,
            &self.waist,
            &self.leg,
            &self.charm,
        ];
        for deco in &self.decos {
            ret.push(deco);
        }
        for gskill in &self.generic_skills {
            ret.push(gskill);
        }
        ret
    }

    pub fn mindef(&self) -> i32 {
        self.equipments().iter().map(|e| e.mindef).sum()
    }

    pub fn maxdef(&self) -> i32 {
        self.equipments().iter().map(|e| e.maxdef).sum()
    }

    pub fn fire(&self) -> i32 {
        self.equipments().iter().map(|e| e.fire).sum()
    }

    pub fn water(&self) -> i32 {
        self.equipments().iter().map(|e| e.water).sum()
    }

    pub fn thunder(&self) -> i32 {
        self.equipments().iter().map(|e| e.thunder).sum()
    }

    pub fn ice(&self) -> i32 {
        self.equipments().iter().map(|e| e.ice).sum()
    }

    pub fn dragon(&self) -> i32 {
        self.equipments().iter().map(|e| e.dragon).sum()
    }

    // C# EquipSet.Skills。風雷合一 Lv4 で対象スキル+1、Lv5 で+2。
    // 対象は 5 部位防具の非追加 (IsAdditional=false) スキル。風雷合一自身も対象に含まれる (C# 準拠)。
    pub fn skills(&self, masters: &Masters, furai_name: &str) -> Vec<Skill> {
        let mut ret: Vec<Skill> = Vec::new();
        for equip in self.equipments() {
            join_skill(&mut ret, &equip.skills);
        }

        let mut furai_plus = 0;
        for skill in &ret {
            if furai_name == skill.name {
                match skill.level {
                    4 => furai_plus = 1,
                    5.. => furai_plus = 2,
                    _ => {}
                }
            }
        }

        if furai_plus > 0 {
            let mut furai_target: Vec<Skill> = Vec::new();
            join_skill_excluding_additional(&mut furai_target, &self.head.skills);
            join_skill_excluding_additional(&mut furai_target, &self.body.skills);
            join_skill_excluding_additional(&mut furai_target, &self.arm.skills);
            join_skill_excluding_additional(&mut furai_target, &self.waist.skills);
            join_skill_excluding_additional(&mut furai_target, &self.leg.skills);

            for skill in furai_target.iter_mut() {
                skill.level = furai_plus;
            }
            join_skill(&mut ret, &furai_target);
        }

        for skill in ret.iter_mut() {
            let max = masters.skill_max_level(&skill.name);
            if skill.level > max {
                skill.level = max;
            }
        }

        ret.sort_by_key(|s| std::cmp::Reverse(s.level));
        ret
    }

    pub fn glpk_row_name(&self) -> String {
        format!(
            "{},{},{},{},{},{}",
            self.head.name,
            self.body.name,
            self.arm.name,
            self.waist.name,
            self.leg.name,
            self.charm.name
        )
    }

    pub fn existing_equips_without_decos(&self) -> Vec<&Equipment> {
        let mut list = Vec::new();
        for equip in [
            &self.head,
            &self.body,
            &self.arm,
            &self.waist,
            &self.leg,
            &self.charm,
        ] {
            if !equip.name.trim().is_empty() {
                list.push(equip);
            }
        }
        list
    }

    pub fn deco_name_csv(&self) -> String {
        let mut sb = String::new();
        let mut is_first = true;
        for deco in &self.decos {
            if !is_first {
                sb.push(',');
            }
            sb.push_str(&deco.name);
            is_first = false;
        }
        sb
    }

    pub fn set_deco_name_csv(&mut self, masters: &Masters, value: &str) {
        self.decos = Vec::new();
        for deco_name in value.split(',') {
            if deco_name.trim().is_empty() {
                continue;
            }
            let deco = masters.get_equip_by_name(deco_name, false);
            if !deco.name.is_empty() {
                self.decos.push(deco);
            }
        }
        self.sort_decos();
    }

    pub fn deco_name_csv_multiline(&self) -> String {
        let mut sb = String::new();
        let second_line_idx = self.decos.len() / 3;
        let third_line_idx = self.decos.len() * 2 / 3;
        for (i, deco) in self.decos.iter().enumerate() {
            if i == 0 {
                // 処理なし
            } else if i == second_line_idx || i == third_line_idx {
                sb.push(',');
                sb.push('\n');
            } else {
                sb.push(',');
            }
            sb.push_str(&deco.name);
        }
        sb
    }

    pub fn gskill_name_csv(&self) -> String {
        let mut sb = String::new();
        let mut is_first = true;
        for gskill in &self.generic_skills {
            if !is_first {
                sb.push(',');
            }
            sb.push_str(&gskill.disp_name());
            is_first = false;
        }
        sb
    }

    pub fn set_gskill_name_csv(&mut self, masters: &Masters, value: &str) {
        self.generic_skills = Vec::new();
        for label in value.split(',') {
            if label.trim().is_empty() {
                continue;
            }
            let gskill = masters.get_equip_by_name(label, false);
            if !gskill.name.is_empty() {
                self.generic_skills.push(gskill);
            }
        }
        self.sort_gskills();
    }

    pub fn weapon_slot_disp(&self) -> String {
        format!(
            "{}-{}-{}",
            self.weapon_slot1, self.weapon_slot2, self.weapon_slot3
        )
    }

    pub fn skills_disp(&self, masters: &Masters, furai_name: &str) -> String {
        let skills = self.skills(masters, furai_name);
        let mut sb = String::new();
        let mut first = true;
        for skill in skills.iter().filter(|s| s.level > 0) {
            if !first {
                sb.push_str(", ");
            }
            sb.push_str(&skill.description());
            first = false;
        }
        sb
    }

    pub fn skills_disp_multiline(&self, masters: &Masters, furai_name: &str) -> String {
        let skills = self.skills(masters, furai_name);
        let exist: Vec<&Skill> = skills.iter().filter(|s| s.level > 0).collect();
        let mut sb = String::new();
        let second_line_idx = exist.len() / 3;
        let third_line_idx = exist.len() * 2 / 3;
        for (i, skill) in exist.iter().enumerate() {
            if i == 0 {
                // 処理なし
            } else if i == second_line_idx || i == third_line_idx {
                sb.push(',');
                sb.push('\n');
            } else {
                sb.push(',');
            }
            sb.push_str(&skill.description());
        }
        sb
    }

    // 防具の空きスロット合計。不足なら "invalid"。
    pub fn empty_slot_num(&self) -> String {
        let mut req_slots = [0i32; 4];
        let mut has_slots = [0i32; 4];
        let mut rest_slots = [0i32; 4];

        for deco in &self.decos {
            if (1..=4).contains(&deco.slot1) {
                req_slots[(deco.slot1 - 1) as usize] += 1;
            }
        }
        for wslot in [self.weapon_slot1, self.weapon_slot2, self.weapon_slot3] {
            if (1..=4).contains(&wslot) {
                has_slots[(wslot - 1) as usize] += 1;
            }
        }
        for equip in [
            &self.head,
            &self.body,
            &self.arm,
            &self.waist,
            &self.leg,
            &self.charm,
        ] {
            calc_equip_has_slot(&mut has_slots, equip);
        }

        for i in 0..4 {
            rest_slots[i] = has_slots[i] - req_slots[i];
        }
        for i in 0..3 {
            if rest_slots[i] < 0 {
                rest_slots[i + 1] += rest_slots[i];
                rest_slots[i] = 0;
            }
        }
        if rest_slots[3] < 0 {
            return INVALID_SLOT.to_string();
        }
        format!(
            "Lv1:{}, Lv2:{}, Lv3:{}, Lv4:{}",
            rest_slots[0], rest_slots[1], rest_slots[2], rest_slots[3]
        )
    }

    // 理想錬成スキルの空き。c3..c15 の 5 コスト帯で計算。
    pub fn empty_gskill_num(&self) -> String {
        let mut req = [0i32; 5];
        let mut has = [0i32; 5];
        let mut rest = [0i32; 5];

        for gskill in &self.generic_skills {
            for (r, g) in req.iter_mut().zip(gskill.generic_skills.iter()) {
                *r += g;
            }
        }
        for equip in [&self.head, &self.body, &self.arm, &self.waist, &self.leg] {
            for (h, g) in has.iter_mut().zip(equip.generic_skills.iter()) {
                *h += g;
            }
        }

        for ((r, h), q) in rest.iter_mut().zip(has.iter()).zip(req.iter()) {
            *r = h - q;
        }
        for i in 0..4 {
            if rest[i] < 0 {
                rest[i + 1] += rest[i];
                rest[i] = 0;
            }
        }
        if rest[4] < 0 {
            return INVALID_GSKILL.to_string();
        }
        format!(
            "c3:{}, c6:{}, c9:{}, c12:{}, c15:{}",
            rest[0], rest[1], rest[2], rest[3], rest[4]
        )
    }

    pub fn is_deco_valid(&self) -> bool {
        self.empty_slot_num() != INVALID_SLOT
    }

    pub fn is_gskill_valid(&self) -> bool {
        self.empty_gskill_num() != INVALID_GSKILL
    }

    pub fn has_augmentation(&self) -> bool {
        self.equipments().iter().any(|e| e.base_equipment.is_some())
    }

    pub fn has_ideal(&self) -> bool {
        self.equipments().iter().any(|e| e.ideal.is_some())
    }

    pub fn sort_decos(&mut self) {
        let mut new_decos = Vec::new();
        for i in (1..=4).rev() {
            for deco in &self.decos {
                if deco.slot1 == i {
                    new_decos.push(deco.clone());
                }
            }
        }
        self.decos = new_decos;
    }

    pub fn sort_gskills(&mut self) {
        let mut new_gskills = Vec::new();
        for i in (0..5).rev() {
            for gskill in &self.generic_skills {
                if gskill.generic_skills[i] == 1 {
                    new_gskills.push(gskill.clone());
                }
            }
        }
        self.generic_skills = new_gskills;
    }

    pub fn has_equipment(&self, name: &str) -> bool {
        self.equipments().iter().any(|e| e.name == name)
    }

    // 装飾品をはめ込む例。装飾品情報がソートされていることを前提としている。
    fn deco_example_setting(&self) -> String {
        let mut weapon_sb = String::from("・武器スロ\n");
        let mut head_sb = String::from("・頭\n");
        let mut body_sb = String::from("・胴\n");
        let mut arm_sb = String::from("・腕\n");
        let mut waist_sb = String::from("・腰\n");
        let mut leg_sb = String::from("・脚\n");
        let mut charm_sb = String::from("・護石\n");

        let mut deco_index = 0usize;
        for slot_lv in (1..=4).rev() {
            if self.weapon_slot1 == slot_lv && deco_index < self.decos.len() {
                weapon_sb.push_str(&self.decos[deco_index].disp_name());
                weapon_sb.push('\n');
                deco_index += 1;
            }
            if self.weapon_slot2 == slot_lv && deco_index < self.decos.len() {
                weapon_sb.push_str(&self.decos[deco_index].disp_name());
                weapon_sb.push('\n');
                deco_index += 1;
            }
            if self.weapon_slot3 == slot_lv && deco_index < self.decos.len() {
                weapon_sb.push_str(&self.decos[deco_index].disp_name());
                weapon_sb.push('\n');
                deco_index += 1;
            }
            deco_index =
                append_deco_example(deco_index, slot_lv, &self.head, &mut head_sb, &self.decos);
            deco_index =
                append_deco_example(deco_index, slot_lv, &self.body, &mut body_sb, &self.decos);
            deco_index =
                append_deco_example(deco_index, slot_lv, &self.arm, &mut arm_sb, &self.decos);
            deco_index =
                append_deco_example(deco_index, slot_lv, &self.waist, &mut waist_sb, &self.decos);
            deco_index =
                append_deco_example(deco_index, slot_lv, &self.leg, &mut leg_sb, &self.decos);
            deco_index =
                append_deco_example(deco_index, slot_lv, &self.charm, &mut charm_sb, &self.decos);
        }

        weapon_sb + &head_sb + &body_sb + &arm_sb + &waist_sb + &leg_sb + &charm_sb
    }

    pub fn description(&self, masters: &Masters, furai_name: &str) -> String {
        let mut sb = String::new();
        if !self.is_deco_valid() {
            sb.push_str("※傀異錬成防具のスロットを減らしたため、\n");
            sb.push_str("※このマイセットの装飾品は装備しきれません\n");
        }
        if !self.is_gskill_valid() {
            sb.push_str("※理想錬成防具の追加スキル数を減らしたため、\n");
            sb.push_str("※このマイセットの追加スキルは実現できません\n");
        }
        sb.push_str(&format!("武器スロ：{}", self.weapon_slot_disp()));
        sb.push('\n');
        sb.push_str(&format!(
            "防御:{}→{},火:{},水:{},雷:{},氷:{},龍:{}",
            self.mindef(),
            self.maxdef(),
            self.fire(),
            self.water(),
            self.thunder(),
            self.ice(),
            self.dragon()
        ));
        sb.push('\n');
        sb.push_str(&self.head.simple_description());
        sb.push('\n');
        sb.push_str(&self.body.simple_description());
        sb.push('\n');
        sb.push_str(&self.arm.simple_description());
        sb.push('\n');
        sb.push_str(&self.waist.simple_description());
        sb.push('\n');
        sb.push_str(&self.leg.simple_description());
        sb.push('\n');
        sb.push_str(&self.charm.simple_description());
        sb.push('\n');
        sb.push_str(&EquipKind::Deco.str_with_colon());
        sb.push_str(&self.deco_name_csv());
        if !self.generic_skills.is_empty() {
            sb.push('\n');
            sb.push_str(&EquipKind::GSkill.str_with_colon());
            sb.push_str(&self.gskill_name_csv());
        }
        sb.push('\n');
        sb.push_str(&format!("空きスロ：{}", self.empty_slot_num()));
        sb.push('\n');
        sb.push_str("-----------");
        if self.has_augmentation() {
            sb.push('\n');
            sb.push_str("(錬成詳細)");
            for equip in [&self.head, &self.body, &self.arm, &self.waist, &self.leg] {
                if equip.base_equipment.is_some() {
                    sb.push('\n');
                    sb.push_str(&format!("■{}", equip.kind.str_ja()));
                    sb.push('\n');
                    sb.push_str(&equip.detail_disp_name());
                }
            }
            sb.push('\n');
            sb.push_str("-----------");
        }
        if self.is_deco_valid() {
            sb.push('\n');
            sb.push_str("装飾品装備例");
            sb.push('\n');
            sb.push_str(&self.deco_example_setting());
            sb.push_str("-----------");
        }
        for skill in self.skills(masters, furai_name) {
            if skill.level > 0 {
                sb.push('\n');
                sb.push_str(&skill.description());
            }
        }
        sb
    }
}

fn append_deco_example(
    mut deco_index: usize,
    slot_lv: i32,
    equip: &Equipment,
    sb: &mut String,
    decos: &[Equipment],
) -> usize {
    for slot in [equip.slot1, equip.slot2, equip.slot3] {
        if slot == slot_lv && deco_index < decos.len() {
            sb.push_str(&decos[deco_index].disp_name());
            sb.push('\n');
            deco_index += 1;
        }
    }
    deco_index
}

fn calc_equip_has_slot(has_slots: &mut [i32; 4], equip: &Equipment) {
    for slot in [equip.slot1, equip.slot2, equip.slot3] {
        if (1..=4).contains(&slot) {
            has_slots[(slot - 1) as usize] += 1;
        }
    }
}

// 同名スキルはレベル加算。空白名はスキップ。最大値チェックはしない。
fn join_skill(base_skills: &mut Vec<Skill>, new_skills: &[Skill]) {
    for new_skill in new_skills {
        if new_skill.name.trim().is_empty() {
            continue;
        }
        let mut exist = false;
        for base in base_skills.iter_mut() {
            if base.name == new_skill.name {
                exist = true;
                base.level += new_skill.level;
            }
        }
        if !exist {
            base_skills.push(Skill::new(&new_skill.name, new_skill.level));
        }
    }
}

fn join_skill_excluding_additional(base_skills: &mut Vec<Skill>, new_skills: &[Skill]) {
    let filtered: Vec<Skill> = new_skills
        .iter()
        .filter(|s| !s.is_additional)
        .cloned()
        .collect();
    join_skill(base_skills, &filtered);
}

// C# SearchCondition.cs 相当。
#[derive(Debug, Clone, PartialEq)]
pub struct SearchCondition {
    pub skills: Vec<Skill>,
    pub weapon_slot1: i32,
    pub weapon_slot2: i32,
    pub weapon_slot3: i32,
    pub def: Option<i32>,
    pub fire: Option<i32>,
    pub water: Option<i32>,
    pub thunder: Option<i32>,
    pub ice: Option<i32>,
    pub dragon: Option<i32>,
    pub sex: Sex,
    pub include_ideal_augmentation: bool,
    pub prioritize_no_ideal: bool,
    pub exclude_abstract: bool,
    pub id: String,
    pub disp_name: String,
    pub additional_fix_data: Option<BTreeMap<String, i32>>,
}

impl Default for SearchCondition {
    fn default() -> Self {
        SearchCondition {
            skills: Vec::new(),
            weapon_slot1: 0,
            weapon_slot2: 0,
            weapon_slot3: 0,
            def: None,
            fire: None,
            water: None,
            thunder: None,
            ice: None,
            dragon: None,
            sex: Sex::All,
            include_ideal_augmentation: false,
            prioritize_no_ideal: false,
            exclude_abstract: false,
            id: String::new(),
            disp_name: String::new(),
            additional_fix_data: None,
        }
    }
}

impl SearchCondition {
    pub fn skill_csv(&self) -> String {
        let mut sb = String::new();
        let mut is_first = true;
        for skill in &self.skills {
            if !is_first {
                sb.push(',');
            }
            sb.push_str(&skill.name);
            sb.push(',');
            sb.push_str(&skill.level.to_string());
            if skill.is_fixed {
                sb.push_str("固定");
            }
            is_first = false;
        }
        sb
    }

    // C# SkillCSV setter。空白要素で即 return する早期脱出も再現。
    pub fn parse_skill_csv(&mut self, value: &str) {
        self.skills = Vec::new();
        let splitted: Vec<&str> = value.split(',').collect();
        let mut i = 0usize;
        while i < splitted.len() {
            if splitted[i].trim().is_empty() {
                return;
            }
            let name = splitted[i];
            i += 1;
            if i >= splitted.len() {
                // C# では配列外アクセスで例外になるが、ここでは穏当に打ち切る
                return;
            }
            let level_str_raw = splitted[i];
            i += 1;
            let is_fixed = level_str_raw.ends_with("固定");
            let level_str = level_str_raw.replace("固定", "");
            let mut skill = Skill::new(name, crate::parse_util::parse_int_zero(&level_str));
            skill.is_fixed = is_fixed;
            self.skills.push(skill);
        }
    }

    pub fn description(&self) -> String {
        let none = "なし";
        let opt = |v: Option<i32>| v.map(|x| x.to_string()).unwrap_or_else(|| none.to_string());
        let mut sb = String::new();
        // C# AppendLine は \r\n だが表示用なので \n に統一
        sb.push_str(&format!(
            "武器スロ:{}-{}-{}\n",
            self.weapon_slot1, self.weapon_slot2, self.weapon_slot3
        ));
        sb.push_str(&format!(
            "防御力:{}, 性別:{}\n",
            opt(self.def),
            self.sex.str_ja()
        ));
        sb.push_str(&format!("火:{},", opt(self.fire)));
        sb.push_str(&format!("水:{},", opt(self.water)));
        sb.push_str(&format!("雷:{},", opt(self.thunder)));
        sb.push_str(&format!("氷:{},", opt(self.ice)));
        sb.push_str(&format!("龍:{}", opt(self.dragon)));
        for skill in &self.skills {
            sb.push('\n');
            sb.push_str(&format!(
                "{}Lv{}{}",
                skill.name,
                skill.level,
                if skill.is_fixed { "(固定)" } else { "" }
            ));
        }
        sb
    }

    // 同名スキルはレベルが高い方のみ採用、固定がある場合は固定が優先 (C# SearchCondition.cs:209-241)。
    pub fn add_skill(&mut self, additional_skill: Skill) -> bool {
        for skill in self.skills.iter_mut() {
            if skill.name == additional_skill.name {
                if !skill.is_fixed && additional_skill.is_fixed {
                    skill.level = additional_skill.level;
                    skill.is_fixed = additional_skill.is_fixed;
                    return true;
                }
                if skill.is_fixed && !additional_skill.is_fixed {
                    return false;
                }
                if skill.level < additional_skill.level {
                    skill.level = additional_skill.level;
                    return true;
                }
                return false;
            }
        }
        self.skills.push(additional_skill);
        true
    }
}

// C# Masters 相当。static ではなく Simulator ごとのインスタンスとして保持する。
// GetEquipByName は O(1) の HashMap ルックアップ (refresh/load 時に再構築)。
#[derive(Debug, Default, Clone)]
pub struct Masters {
    pub skills: Vec<Skill>,
    pub generic_skills: Vec<Equipment>,
    pub original_heads: Vec<Equipment>,
    pub original_bodys: Vec<Equipment>,
    pub original_arms: Vec<Equipment>,
    pub original_waists: Vec<Equipment>,
    pub original_legs: Vec<Equipment>,
    pub augmentations: Vec<Augmentation>,
    pub ideals: Vec<IdealAugmentation>,
    pub heads: Vec<Equipment>,
    pub bodys: Vec<Equipment>,
    pub arms: Vec<Equipment>,
    pub waists: Vec<Equipment>,
    pub legs: Vec<Equipment>,
    pub ideal_heads: Vec<Equipment>,
    pub ideal_bodys: Vec<Equipment>,
    pub ideal_arms: Vec<Equipment>,
    pub ideal_waists: Vec<Equipment>,
    pub ideal_legs: Vec<Equipment>,
    pub charms: Vec<Equipment>,
    pub decos: Vec<Equipment>,
    pub cludes: Vec<Clude>,
    pub my_sets: Vec<EquipSet>,
    pub recent_skill_names: Vec<String>,
    pub my_conditions: Vec<SearchCondition>,
    // use_ideal=false / true それぞれの名前索引。装備は Clone で返すので所有権の問題はない。
    lookup: HashMap<String, Equipment>,
    lookup_ideal: HashMap<String, Equipment>,
}

impl Masters {
    pub fn new() -> Masters {
        Masters::default()
    }

    // 部位ごとの装備 (頭・胴・腕・腰・足・護石)
    pub(crate) fn part_lists(&self, use_ideal: bool) -> [&[Equipment]; 6] {
        if use_ideal {
            [
                &self.ideal_heads,
                &self.ideal_bodys,
                &self.ideal_arms,
                &self.ideal_waists,
                &self.ideal_legs,
                &self.charms,
            ]
        } else {
            [
                &self.heads,
                &self.bodys,
                &self.arms,
                &self.waists,
                &self.legs,
                &self.charms,
            ]
        }
    }

    pub fn refresh_equipment_masters(&mut self) {
        self.heads = self.make_equipment_master(&self.original_heads, EquipKind::Head);
        self.bodys = self.make_equipment_master(&self.original_bodys, EquipKind::Body);
        self.arms = self.make_equipment_master(&self.original_arms, EquipKind::Arm);
        self.waists = self.make_equipment_master(&self.original_waists, EquipKind::Waist);
        self.legs = self.make_equipment_master(&self.original_legs, EquipKind::Leg);

        self.ideal_heads = self.make_ideal_equipment_master(&self.heads);
        self.ideal_bodys = self.make_ideal_equipment_master(&self.bodys);
        self.ideal_arms = self.make_ideal_equipment_master(&self.arms);
        self.ideal_waists = self.make_ideal_equipment_master(&self.waists);
        self.ideal_legs = self.make_ideal_equipment_master(&self.legs);

        self.rebuild_lookup();
    }

    // 名前索引の再構築。C# の走査順 (head,body,arm,waist,leg,charm,deco,gskill) を
    // そのまま反映し、同名なら先勝ち (C# の前方一致検索と同じ)。
    pub fn rebuild_lookup(&mut self) {
        self.lookup = build_lookup(
            &self.heads,
            &self.bodys,
            &self.arms,
            &self.waists,
            &self.legs,
            &self.charms,
            &self.decos,
            &self.generic_skills,
        );
        self.lookup_ideal = build_lookup(
            &self.ideal_heads,
            &self.ideal_bodys,
            &self.ideal_arms,
            &self.ideal_waists,
            &self.ideal_legs,
            &self.charms,
            &self.decos,
            &self.generic_skills,
        );
    }

    fn make_equipment_master(
        &self,
        original_equips: &[Equipment],
        kind: EquipKind,
    ) -> Vec<Equipment> {
        let mut equips: Vec<Equipment> = original_equips.to_vec();
        for aug in &self.augmentations {
            if aug.kind == kind {
                let base_equip = self.get_equip_by_name(&aug.base_name, false);
                let mut new_equip = base_equip.clone();
                new_equip.name = aug.name.clone();
                new_equip.set_disp_name(&aug.disp_name);
                new_equip.mindef += aug.def;
                new_equip.maxdef += aug.def;
                new_equip.fire += aug.fire;
                new_equip.water += aug.water;
                new_equip.thunder += aug.thunder;
                new_equip.ice += aug.ice;
                new_equip.dragon += aug.dragon;
                new_equip.slot1 = aug.slot1;
                new_equip.slot2 = aug.slot2;
                new_equip.slot3 = aug.slot3;
                for skill in &aug.skills {
                    new_equip.skills.push(skill.clone());
                }
                new_equip.base_equipment = Some(Box::new(base_equip));
                equips.push(new_equip);
            }
        }
        equips
    }

    fn make_ideal_equipment_master(&self, equips: &[Equipment]) -> Vec<Equipment> {
        let mut ideal_equips: Vec<Equipment> = Vec::new();
        for equip in equips {
            ideal_equips.push(equip.clone());
            // 錬成済み(ベース防具がある)の防具の場合追加処理なし
            if equip.base_equipment.is_some() {
                continue;
            }
            for ideal in &self.ideals {
                if ideal.table == equip.augmentation_table
                    || (ideal.is_include_lower && equip.augmentation_table < ideal.table)
                {
                    let base_skill_count = equip.skills.len() as i32;
                    let minus_patterns =
                        make_minus_patterns(&ideal.skill_minuses, base_skill_count, 0);

                    let mut pattern_index = 0i32;
                    for minus_pattern in &minus_patterns {
                        // C# では baseSkillCount==0 かつマイナスパターン非空で
                        // ゼロ除算になる。ここでは安全にスキップする。
                        if base_skill_count == 0 && !minus_pattern.is_empty() {
                            pattern_index += 1;
                            continue;
                        }

                        let mut new_equip = equip.clone();
                        new_equip.name = format!("{}_{}_{}", equip.name, pattern_index, ideal.name);
                        new_equip.set_disp_name(&format!(
                            "{}_{}({})",
                            equip.disp_name(),
                            ideal.disp_name,
                            pattern_index
                        ));
                        // C# は patternIndex++ を DispName 代入の中で行い、
                        // バリデーション却下のパターンでもインクリメントされる。
                        pattern_index += 1;

                        let mut slot = [equip.slot1, equip.slot2, equip.slot3];
                        slot = calc_ideal_slot(slot, ideal.slot_increment);
                        new_equip.slot1 = slot[0];
                        new_equip.slot2 = slot[1];
                        new_equip.slot3 = slot[2];
                        for skill in &ideal.skills {
                            new_equip.skills.push(skill.clone());
                        }
                        for index in minus_pattern {
                            let minus_skill_index = ((index - 1) % base_skill_count) as usize;
                            new_equip
                                .skills
                                .push(Skill::additional(&equip.skills[minus_skill_index].name, -1));
                        }
                        new_equip.generic_skills = ideal.generic_skills;
                        new_equip.base_equipment = Some(Box::new(equip.clone()));
                        new_equip.ideal = Some(Box::new(ideal.clone()));

                        // スキル値がマイナスのスキルがある場合、そのパターンは却下
                        let merged = new_equip.merged_skills();
                        let mut is_valid = true;
                        for skill in &merged {
                            if skill.level < 0 {
                                is_valid = false;
                            }
                        }
                        if !is_valid {
                            continue;
                        }

                        // スキル数が6以上の場合、そのパターンは却下
                        let mut skill_list: Vec<&str> = Vec::new();
                        for skill in &equip.skills {
                            if skill.level > 0 && !skill_list.contains(&skill.name.as_str()) {
                                skill_list.push(&skill.name);
                            }
                        }
                        for skill in &merged {
                            if skill.level > 0 && !skill_list.contains(&skill.name.as_str()) {
                                skill_list.push(&skill.name);
                            }
                        }
                        if skill_list.len() > 5 {
                            continue;
                        }

                        ideal_equips.push(new_equip);
                    }
                }
            }
        }
        ideal_equips
    }

    // 装備名から装備を取得。見つからない場合は空の Equipment (C# 準拠)。
    pub fn get_equip_by_name(&self, equip_name: &str, use_ideal: bool) -> Equipment {
        let name = equip_name.trim();
        let map = if use_ideal {
            &self.lookup_ideal
        } else {
            &self.lookup
        };
        if let Some(e) = map.get(name) {
            return e.clone();
        }
        Equipment::default()
    }

    // 装備そのものとその理想錬成の装備名を取得 (除外固定検索用)
    pub fn get_clude_names_by_name(
        &self,
        name: &str,
        include_ideal_augmentation: bool,
    ) -> Vec<String> {
        let mut result = Vec::new();
        let parts: [&Vec<Equipment>; 8] = if include_ideal_augmentation {
            [
                &self.ideal_heads,
                &self.ideal_bodys,
                &self.ideal_arms,
                &self.ideal_waists,
                &self.ideal_legs,
                &self.charms,
                &self.decos,
                &self.generic_skills,
            ]
        } else {
            [
                &self.heads,
                &self.bodys,
                &self.arms,
                &self.waists,
                &self.legs,
                &self.charms,
                &self.decos,
                &self.generic_skills,
            ]
        };
        for list in parts {
            for equip in list {
                let ideal_match = equip.ideal.is_some()
                    && matches!(&equip.base_equipment, Some(b) if b.name == name);
                if equip.name == name || ideal_match {
                    result.push(equip.name.clone());
                }
            }
        }
        result
    }

    pub fn make_augmentation_default_disp_name(&self, base_name: &str) -> String {
        let mut i = 1;
        loop {
            let name = format!("{base_name}_{i}");
            if !self.augmentations.iter().any(|a| a.disp_name == name) {
                return name;
            }
            i += 1;
        }
    }

    pub fn make_ideal_augmentation_default_disp_name(&self, table: i32) -> String {
        let mut i = 1;
        loop {
            let name = format!("T{table}_{i}");
            if !self.ideals.iter().any(|x| x.disp_name == name) {
                return name;
            }
            i += 1;
        }
    }

    pub fn skill_max_level(&self, name: &str) -> i32 {
        self.skills
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.level)
            .unwrap_or(0)
    }

    pub fn skill_cost(&self, name: &str) -> Option<[i32; 5]> {
        self.generic_skills
            .iter()
            .find(|s| !s.skills.is_empty() && s.skills[0].name == name)
            .map(|s| s.generic_skills)
    }

    pub fn skill_cost_by_gskill_equip_name(&self, name: &str) -> Option<[i32; 5]> {
        self.generic_skills
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.generic_skills)
    }

    pub fn is_skill_name(&self, name: &str) -> bool {
        self.skills.iter().any(|s| s.name == name)
    }
}

#[allow(clippy::too_many_arguments)]
fn build_lookup(
    heads: &[Equipment],
    bodys: &[Equipment],
    arms: &[Equipment],
    waists: &[Equipment],
    legs: &[Equipment],
    charms: &[Equipment],
    decos: &[Equipment],
    generic_skills: &[Equipment],
) -> HashMap<String, Equipment> {
    let mut map = HashMap::new();
    for list in [
        heads,
        bodys,
        arms,
        waists,
        legs,
        charms,
        decos,
        generic_skills,
    ] {
        for equip in list {
            // C# は前方から順に検索するので先勝ち
            map.entry(equip.name.clone())
                .or_insert_with(|| equip.clone());
        }
    }
    map
}

// C# MakeMinusPatterns。「firstZero」はループを抜けないので実際は末尾の 0 の位置。
// 非増加列 (minBaseSkillIdx 以降のみ) を全パターン生成する末尾 0 優先再帰。
pub fn make_minus_patterns(
    skill_minuses: &[i32],
    base_skill_count: i32,
    min_base_skill_idx: i32,
) -> Vec<Vec<i32>> {
    let mut result = Vec::new();
    let mut first_zero = -1i32;
    for (i, v) in skill_minuses.iter().enumerate() {
        if *v == 0 {
            first_zero = i as i32;
        }
    }

    if first_zero < 0 {
        result.push(skill_minuses.to_vec());
    } else {
        for i in min_base_skill_idx..base_skill_count {
            let mut sub_list = skill_minuses.to_vec();
            sub_list[first_zero as usize] = i + 1;
            let sub_result = make_minus_patterns(&sub_list, base_skill_count, i);
            result.extend(sub_result);
        }
    }
    result
}

// C# CalcIdealSlot。左から 0 のスロットを 1 にし、全て 1 以上なら左から 4 未満を +1。
pub fn calc_ideal_slot(mut slot: [i32; 3], slot_increment: i32) -> [i32; 3] {
    if slot_increment < 1 {
        return slot;
    }
    for i in 0..slot.len() {
        if slot[i] < 1 {
            slot[i] = 1;
            return calc_ideal_slot(slot, slot_increment - 1);
        }
    }
    for i in 0..slot.len() {
        if slot[i] < 4 {
            slot[i] += 1;
            return calc_ideal_slot(slot, slot_increment - 1);
        }
    }
    slot
}
