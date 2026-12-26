// C# CsvOperation.cs 相当の 14 種読込 + 7 種書込。
// static クラスの代わりに (data_root, &mut Masters, &mut LogicConfig) を明示的に受け取る。
use crate::config::LogicConfig;
use crate::csv_util::{read_csv_text, write_csv_crlf, CsvTable};
use crate::model::*;
use crate::parse_util::{parse_int, parse_int_zero};
use crate::SimResult;
use std::path::Path;

fn errata_equip_name(name: &str) -> String {
    if name == "エスピナフォアスト" {
        "エスピナファオスト".to_string()
    } else {
        name.to_string()
    }
}

// ---- スキルマスタ ----

pub fn load_skill_csv(root: &Path, masters: &mut Masters) -> SimResult<()> {
    let text = read_csv_text(&root.join("MHR_SKILL.csv"))?;
    let table = CsvTable::parse(&text)?;

    // (Name, Category) でグループ化し Level = max(必要ポイント)。初出順維持。
    // 特殊名称は先に O(N) で name -> rows 索引を作ってから引く。
    let mut specific_by_name: std::collections::HashMap<&str, Vec<(&str, i32)>> =
        std::collections::HashMap::new();
    for row in &table.rows {
        let specific = table.cell(row, "発動スキル");
        if !specific.trim().is_empty() {
            let lv = parse_int_zero(table.cell(row, "必要ポイント"));
            specific_by_name
                .entry(table.cell(row, "スキル系統"))
                .or_default()
                .push((specific, lv));
        }
    }
    let mut order: Vec<(String, String)> = Vec::new();
    let mut grouped: std::collections::HashMap<(String, String), i32> =
        std::collections::HashMap::new();
    for row in &table.rows {
        let name = table.cell(row, "スキル系統").to_string();
        // C# は生のカテゴリ文字列でグループ化し、構築時に空なら未分類へ正規化する
        let category = table.cell(row, "カテゴリ").to_string();
        let level = parse_int_zero(table.cell(row, "必要ポイント"));
        let key = (name, category);
        if !grouped.contains_key(&key) {
            order.push(key.clone());
            grouped.insert(key.clone(), level);
        } else if let Some(v) = grouped.get_mut(&key) {
            if level > *v {
                *v = level;
            }
        }
    }

    let mut skills = Vec::new();
    for (name, category) in order {
        let level = grouped[&(name.clone(), category.clone())];
        let mut skill = Skill::with_category(&name, level, Some(&category));
        // 特殊な名称のデータを保持
        if let Some(entries) = specific_by_name.get(name.as_str()) {
            for (specific, lv) in entries {
                skill.specific_names.insert(*lv, specific.to_string());
            }
        }
        skills.push(skill);
    }
    masters.skills = skills;

    // 理想錬成用スキル (コスト 3/6/9/12/15、初出のみ)
    masters.generic_skills = Vec::new();
    for row in &table.rows {
        let name = table.cell(row, "スキル系統");
        if masters
            .generic_skills
            .iter()
            .any(|g| !g.skills.is_empty() && g.skills[0].name == name)
        {
            continue;
        }
        let cost = parse_int_zero(table.cell(row, "コスト"));
        let idx = match cost {
            3 => 0,
            6 => 1,
            9 => 2,
            12 => 3,
            15 => 4,
            _ => continue,
        };
        let mut equip = Equipment::with_kind(EquipKind::GSkill);
        equip.name = format!("{}(c{})", name, table.cell(row, "コスト"));
        equip.set_disp_name(&equip.name.clone());
        equip.skills.push(Skill::new(name, 1));
        equip.generic_skills[idx] = 1;
        masters.generic_skills.push(equip);
    }
    masters.rebuild_lookup();
    Ok(())
}

// ---- 防具マスタ ----

fn load_equip_csv(
    root: &Path,
    file: &str,
    kind: EquipKind,
    max_skill_count: i32,
) -> SimResult<Vec<Equipment>> {
    let text = read_csv_text(&root.join(file))?;
    let table = CsvTable::parse(&text)?;
    let mut equipments = Vec::new();
    for row in &table.rows {
        let mut equip = Equipment::with_kind(kind);
        equip.name = table.cell(row, "名前").to_string();
        equip.sex = Sex::from_i32(parse_int_zero(table.cell(row, "性別(0=両,1=男,2=女)")));
        equip.rare = parse_int_zero(table.cell(row, "レア度"));
        equip.slot1 = parse_int_zero(table.cell(row, "スロット1"));
        equip.slot2 = parse_int_zero(table.cell(row, "スロット2"));
        equip.slot3 = parse_int_zero(table.cell(row, "スロット3"));
        equip.mindef = parse_int_zero(table.cell(row, "初期防御力"));
        // 読み込みに失敗した場合は初期防御力と同値とみなす
        equip.maxdef = parse_int(table.cell(row, "最終防御力"), equip.mindef);
        equip.fire = parse_int_zero(table.cell(row, "火耐性"));
        equip.water = parse_int_zero(table.cell(row, "水耐性"));
        equip.thunder = parse_int_zero(table.cell(row, "雷耐性"));
        equip.ice = parse_int_zero(table.cell(row, "氷耐性"));
        equip.dragon = parse_int_zero(table.cell(row, "龍耐性"));
        equip.row_no = parse_int(table.cell(row, "仮番号"), i32::MAX);
        let mut skills = Vec::new();
        for i in 1..=max_skill_count {
            let skill = table.cell(row, &format!("スキル系統{i}"));
            let level = table.cell(row, &format!("スキル値{i}"));
            if skill.trim().is_empty() {
                break;
            }
            skills.push(Skill::new(skill, parse_int_zero(level)));
        }
        equip.skills = skills;
        equip.augmentation_table = parse_int_zero(table.cell(row, "錬成テーブル"));
        equipments.push(equip);
    }
    Ok(equipments)
}

pub fn load_head_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    masters.original_heads = load_equip_csv(
        root,
        "MHR_EQUIP_HEAD.csv",
        EquipKind::Head,
        logic.max_equip_skill_count,
    )?;
    masters.heads = masters.original_heads.clone();
    Ok(())
}

pub fn load_body_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    masters.original_bodys = load_equip_csv(
        root,
        "MHR_EQUIP_BODY.csv",
        EquipKind::Body,
        logic.max_equip_skill_count,
    )?;
    masters.bodys = masters.original_bodys.clone();
    Ok(())
}

pub fn load_arm_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    masters.original_arms = load_equip_csv(
        root,
        "MHR_EQUIP_ARM.csv",
        EquipKind::Arm,
        logic.max_equip_skill_count,
    )?;
    masters.arms = masters.original_arms.clone();
    Ok(())
}

pub fn load_waist_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    masters.original_waists = load_equip_csv(
        root,
        "MHR_EQUIP_WST.csv",
        EquipKind::Waist,
        logic.max_equip_skill_count,
    )?;
    masters.waists = masters.original_waists.clone();
    Ok(())
}

pub fn load_leg_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    masters.original_legs = load_equip_csv(
        root,
        "MHR_EQUIP_LEG.csv",
        EquipKind::Leg,
        logic.max_equip_skill_count,
    )?;
    masters.legs = masters.original_legs.clone();
    Ok(())
}

pub fn load_deco_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    let text = read_csv_text(&root.join("MHR_DECO.csv"))?;
    let table = CsvTable::parse(&text)?;
    masters.decos = Vec::new();
    for row in &table.rows {
        let mut equip = Equipment::with_kind(EquipKind::Deco);
        equip.name = table.cell(row, "名前").to_string();
        equip.sex = Sex::All;
        equip.rare = parse_int_zero(table.cell(row, "レア度"));
        equip.slot1 = parse_int_zero(table.cell(row, "スロットサイズ"));
        let mut skills = Vec::new();
        for i in 1..=logic.max_deco_skill_count {
            let skill = table.cell(row, &format!("スキル系統{i}"));
            let level = table.cell(row, &format!("スキル値{i}"));
            if skill.trim().is_empty() {
                break;
            }
            skills.push(Skill::new(skill, parse_int_zero(level)));
        }
        equip.skills = skills;
        masters.decos.push(equip);
    }
    masters.rebuild_lookup();
    Ok(())
}

// ---- 除外固定 ----

// The columns are those every version has written.
fn read_save(root: &Path, name: &str, columns: &[&str]) -> SimResult<CsvTable> {
    let path = root.join("save").join(name);
    CsvTable::parse(&read_csv_text(&path)?)?.require(&path, columns)
}

pub fn save_clude_csv(root: &Path, cludes: &[Clude]) -> SimResult<()> {
    let mut body = Vec::new();
    for clude in cludes {
        let kind = if clude.kind == CludeKind::Include {
            "1"
        } else {
            "0"
        };
        body.push(vec![clude.name.clone(), kind.to_string()]);
    }
    write_csv_crlf(
        &root.join("save").join("clude.csv"),
        &["対象", "種別"],
        &body,
    )
}

pub fn load_clude_csv(root: &Path, masters: &mut Masters) -> SimResult<()> {
    masters.cludes = Vec::new();
    let table = read_save(root, "clude.csv", &["対象", "種別"])?;
    for row in &table.rows {
        masters.cludes.push(Clude {
            name: errata_equip_name(table.cell(row, "対象")),
            kind: CludeKind::from_i32(parse_int_zero(table.cell(row, "種別"))),
        });
    }
    Ok(())
}

// ---- 護石 ----

pub fn save_charm_csv(
    root: &Path,
    charms: &[Equipment],
    my_sets: &[EquipSet],
    logic: &LogicConfig,
) -> SimResult<()> {
    let mut body = Vec::new();
    for charm in charms {
        let mut cols = Vec::new();
        for i in 0..logic.max_charm_skill_count as usize {
            cols.push(
                charm
                    .skills
                    .get(i)
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
            );
            cols.push(
                charm
                    .skills
                    .get(i)
                    .map(|s| s.level.to_string())
                    .unwrap_or_default(),
            );
        }
        cols.push(charm.slot1.to_string());
        cols.push(charm.slot2.to_string());
        cols.push(charm.slot3.to_string());
        cols.push(charm.name.clone());
        let in_myset = my_sets.iter().any(|set| charm.name == set.charm.name);
        cols.push(if in_myset {
            "マイセット登録中".to_string()
        } else {
            String::new()
        });
        body.push(cols);
    }
    let mut headers: Vec<String> = Vec::new();
    for i in 1..=logic.max_charm_skill_count {
        headers.push(format!("スキル系統{i}"));
        headers.push(format!("スキル値{i}"));
    }
    headers.push("スロット1".to_string());
    headers.push("スロット2".to_string());
    headers.push("スロット3".to_string());
    headers.push("内部管理ID".to_string());
    headers.push("マイセット登録有無".to_string());
    let header_refs: Vec<&str> = headers.iter().map(|s| s.as_str()).collect();
    write_csv_crlf(&root.join("save").join("charm.csv"), &header_refs, &body)
}

pub fn load_charm_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    masters.charms = Vec::new();
    let table = read_save(
        root,
        "charm.csv",
        &[
            "スキル系統1",
            "スキル値1",
            "スロット1",
            "スロット2",
            "スロット3",
        ],
    )?;
    for row in &table.rows {
        let mut charm = Equipment {
            kind: EquipKind::Charm,
            slot1: parse_int_zero(table.cell(row, "スロット1")).clamp(0, 4),
            slot2: parse_int_zero(table.cell(row, "スロット2")).clamp(0, 4),
            slot3: parse_int_zero(table.cell(row, "スロット3")).clamp(0, 4),
            ..Default::default()
        };
        // C# はスキル列が空欄でも break せず全 MaxCharmSkillCount を走査する
        for i in 1..=logic.max_charm_skill_count {
            let name = table.cell(row, &format!("スキル系統{i}"));
            let level = parse_int_zero(table.cell(row, &format!("スキル値{i}")));
            if !name.trim().is_empty() {
                charm.skills.push(Skill::new(name, level));
            }
        }
        // 内部管理IDがない場合は付与する
        charm.name = table.cell(row, "内部管理ID").to_string();
        if charm.name.trim().is_empty() {
            charm.name = uuid::Uuid::new_v4().to_string();
        }
        masters.charms.push(charm);
    }
    masters.rebuild_lookup();
    Ok(())
}

// ---- マイセット ----

pub fn save_myset_csv(
    root: &Path,
    my_sets: &[EquipSet],
    charms: &[Equipment],
    augmentations: &[Augmentation],
    masters: &Masters,
    logic: &LogicConfig,
) -> SimResult<()> {
    let mut body = Vec::new();
    for set in my_sets {
        body.push(vec![
            set.weapon_slot1.to_string(),
            set.weapon_slot2.to_string(),
            set.weapon_slot3.to_string(),
            set.head.name.clone(),
            set.body.name.clone(),
            set.arm.name.clone(),
            set.waist.name.clone(),
            set.leg.name.clone(),
            set.charm.name.clone(),
            set.deco_name_csv(),
            set.gskill_name_csv(),
            set.name.clone(),
        ]);
    }
    write_csv_crlf(
        &root.join("save").join("myset.csv"),
        &[
            "武器スロ1",
            "武器スロ2",
            "武器スロ3",
            "頭",
            "胴",
            "腕",
            "腰",
            "足",
            "護石",
            "装飾品",
            "錬成スキル",
            "名前",
        ],
        &body,
    )?;
    // マイセット利用状況の反映のため護石と錬成も書き込み
    save_charm_csv(root, charms, my_sets, logic)?;
    save_augmentation_csv(root, augmentations, masters, my_sets, logic)
}

pub fn load_myset_csv(root: &Path, masters: &mut Masters, logic: &LogicConfig) -> SimResult<()> {
    let mut my_sets = Vec::new();
    let table = read_save(
        root,
        "myset.csv",
        &["頭", "胴", "腕", "腰", "足", "護石", "装飾品"],
    )?;
    for row in &table.rows {
        let mut set = EquipSet {
            name: logic.default_my_set_name.clone(),
            ..Default::default()
        };
        set.weapon_slot1 = parse_int_zero(table.cell(row, "武器スロ1"));
        set.weapon_slot2 = parse_int_zero(table.cell(row, "武器スロ2"));
        set.weapon_slot3 = parse_int_zero(table.cell(row, "武器スロ3"));
        set.head = masters.get_equip_by_name(&errata_equip_name(table.cell(row, "頭")), true);
        set.body = masters.get_equip_by_name(&errata_equip_name(table.cell(row, "胴")), true);
        set.arm = masters.get_equip_by_name(&errata_equip_name(table.cell(row, "腕")), true);
        set.waist = masters.get_equip_by_name(&errata_equip_name(table.cell(row, "腰")), true);
        set.leg = masters.get_equip_by_name(&errata_equip_name(table.cell(row, "足")), true);
        set.charm = masters.get_equip_by_name(table.cell(row, "護石"), true);
        set.head.kind = EquipKind::Head;
        set.body.kind = EquipKind::Body;
        set.arm.kind = EquipKind::Arm;
        set.waist.kind = EquipKind::Waist;
        set.leg.kind = EquipKind::Leg;
        set.charm.kind = EquipKind::Charm;
        set.set_deco_name_csv(masters, table.cell(row, "装飾品"));
        // 前バージョンとの互換性のため存在確認
        if table.has_header("名前") {
            set.name = table.cell(row, "名前").to_string();
        }
        if table.has_header("錬成スキル") {
            set.set_gskill_name_csv(masters, table.cell(row, "錬成スキル"));
        }
        my_sets.push(set);
    }
    masters.my_sets = my_sets;
    Ok(())
}

// ---- 最近使ったスキル ----

pub fn save_recent_skill_csv(root: &Path, recent_skill_names: &[String]) -> SimResult<()> {
    let body: Vec<Vec<String>> = recent_skill_names.iter().map(|n| vec![n.clone()]).collect();
    write_csv_crlf(
        &root.join("save").join("recentSkill.csv"),
        &["スキル名"],
        &body,
    )
}

pub fn load_recent_skill_csv(root: &Path, masters: &mut Masters) -> SimResult<()> {
    masters.recent_skill_names = Vec::new();
    let table = read_save(root, "recentSkill.csv", &["スキル名"])?;
    for row in &table.rows {
        masters
            .recent_skill_names
            .push(table.cell(row, "スキル名").to_string());
    }
    Ok(())
}

// ---- 錬成装備 ----

pub fn load_augmentation_csv(
    root: &Path,
    masters: &mut Masters,
    logic: &mut LogicConfig,
) -> SimResult<()> {
    let mut aug_list: Vec<Augmentation> = Vec::new();
    let table = read_save(
        root,
        "augmentation.csv",
        &["ベース装備", "防御力増減", "スキル系統1", "スキル値1"],
    )?;
    let mut is_first = true;
    let mut skill_count = logic.max_augmentation_skill_count_actual;
    for row in &table.rows {
        // スキル数確認 (1行目でのみ実行)
        if is_first {
            let mut i = 1i32;
            loop {
                if !table.has_header(&format!("スキル系統{i}"))
                    || !table.has_header(&format!("スキル値{i}"))
                {
                    skill_count = skill_count.max(i - 1);
                    break;
                }
                i += 1;
            }
            is_first = false;
        }

        let mut aug = Augmentation {
            base_name: errata_equip_name(table.cell(row, "ベース装備")),
            kind: if table.has_header("種類") {
                EquipKind::from_str_ja(table.cell(row, "種類"))
            } else {
                EquipKind::Error
            },
            ..Default::default()
        };
        // 種類の指定がない場合泣シミュデータ読み込みモード
        if aug.kind == EquipKind::Error {
            let base_equip = masters.get_equip_by_name(&aug.base_name, false);
            aug.kind = base_equip.kind;
            aug.slot1 =
                (base_equip.slot1 + parse_int_zero(table.cell(row, "泣読込用1"))).clamp(0, 4);
            aug.slot2 =
                (base_equip.slot2 + parse_int_zero(table.cell(row, "泣読込用2"))).clamp(0, 4);
            aug.slot3 =
                (base_equip.slot3 + parse_int_zero(table.cell(row, "泣読込用3"))).clamp(0, 4);
            aug.name = uuid::Uuid::new_v4().to_string();
        } else {
            aug.slot1 = parse_int_zero(table.cell(row, "スロット1")).clamp(0, 4);
            aug.slot2 = parse_int_zero(table.cell(row, "スロット2")).clamp(0, 4);
            aug.slot3 = parse_int_zero(table.cell(row, "スロット3")).clamp(0, 4);
            aug.disp_name = table.cell(row, "名前").to_string();
            aug.name = table.cell(row, "管理用ID").to_string();
            if aug.name.is_empty() {
                aug.name = uuid::Uuid::new_v4().to_string();
            }
        }
        aug.def = parse_int_zero(table.cell(row, "防御力増減"));
        aug.fire = parse_int_zero(table.cell(row, "火耐性増減"));
        aug.water = parse_int_zero(table.cell(row, "水耐性増減"));
        aug.thunder = parse_int_zero(table.cell(row, "雷耐性増減"));
        aug.ice = parse_int_zero(table.cell(row, "氷耐性増減"));
        aug.dragon = parse_int_zero(table.cell(row, "龍耐性増減"));
        let mut skills = Vec::new();
        for i in 1..=skill_count {
            if !table.has_header(&format!("スキル系統{i}"))
                || !table.has_header(&format!("スキル値{i}"))
            {
                break;
            }
            let skill = table.cell(row, &format!("スキル系統{i}"));
            let level = table.cell(row, &format!("スキル値{i}"));
            if skill.trim().is_empty() {
                break;
            }
            skills.push(Skill::additional(skill, parse_int_zero(level)));
        }
        aug.skills = skills;
        aug_list.push(aug);
    }

    // 名前が空欄のものはデフォルト名をつける
    masters.augmentations = Vec::new();
    for mut aug in aug_list {
        if aug.disp_name.trim().is_empty() {
            aug.disp_name = masters.make_augmentation_default_disp_name(&aug.base_name);
        }
        masters.augmentations.push(aug);
    }

    // スキル数再確認。実際のスキル数を数える (設定値と大きい方を優先)
    let mut skill_count = logic.max_augmentation_skill_count_actual;
    for aug in &masters.augmentations {
        if skill_count < aug.skills.len() as i32 {
            skill_count = aug.skills.len() as i32;
        }
    }
    logic.max_augmentation_skill_count_actual = skill_count;
    Ok(())
}

pub fn save_augmentation_csv(
    root: &Path,
    augmentations: &[Augmentation],
    masters: &Masters,
    my_sets: &[EquipSet],
    logic: &LogicConfig,
) -> SimResult<()> {
    let mut body = Vec::new();
    for aug in augmentations {
        let base_equip = masters.get_equip_by_name(&aug.base_name, false);
        let mut cols = vec![
            aug.base_name.clone(),
            aug.def.to_string(),
            aug.fire.to_string(),
            aug.water.to_string(),
            aug.thunder.to_string(),
            aug.ice.to_string(),
            aug.dragon.to_string(),
            (aug.slot1 - base_equip.slot1).to_string(),
            (aug.slot2 - base_equip.slot2).to_string(),
            (aug.slot3 - base_equip.slot3).to_string(),
        ];
        for i in 0..logic.max_augmentation_skill_count_actual as usize {
            cols.push(
                aug.skills
                    .get(i)
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
            );
            cols.push(
                aug.skills
                    .get(i)
                    .map(|s| s.level.to_string())
                    .unwrap_or_default(),
            );
        }
        cols.push(aug.disp_name.clone());
        cols.push(aug.kind.str_ja().to_string());
        cols.push(aug.slot1.to_string());
        cols.push(aug.slot2.to_string());
        cols.push(aug.slot3.to_string());
        cols.push(aug.name.clone());
        let in_myset = my_sets.iter().any(|set| set.has_equipment(&aug.name));
        cols.push(if in_myset {
            "マイセット登録中".to_string()
        } else {
            String::new()
        });
        body.push(cols);
    }

    let mut headers: Vec<String> = vec![
        "ベース装備".to_string(),
        "防御力増減".to_string(),
        "火耐性増減".to_string(),
        "水耐性増減".to_string(),
        "雷耐性増減".to_string(),
        "氷耐性増減".to_string(),
        "龍耐性増減".to_string(),
        "泣読込用1".to_string(),
        "泣読込用2".to_string(),
        "泣読込用3".to_string(),
    ];
    for i in 1..=logic.max_augmentation_skill_count_actual {
        headers.push(format!("スキル系統{i}"));
        headers.push(format!("スキル値{i}"));
    }
    for h in [
        "名前",
        "種類",
        "スロット1",
        "スロット2",
        "スロット3",
        "管理用ID",
        "マイセット登録有無",
    ] {
        headers.push(h.to_string());
    }
    let header_refs: Vec<&str> = headers.iter().map(|s| s.as_str()).collect();
    write_csv_crlf(
        &root.join("save").join("augmentation.csv"),
        &header_refs,
        &body,
    )
}

// ---- 理想錬成 ----

pub fn load_ideal_csv(
    root: &Path,
    masters: &mut Masters,
    logic: &mut LogicConfig,
) -> SimResult<()> {
    let mut ideal_list: Vec<IdealAugmentation> = Vec::new();
    let table = read_save(root, "ideal.csv", &["テーブル", "スロット"])?;
    let mut is_first = true;
    let mut skill_count = logic.max_augmentation_skill_count_actual;
    for row in &table.rows {
        if is_first {
            let mut i = 1i32;
            loop {
                if !table.has_header(&format!("スキル系統{i}"))
                    || !table.has_header(&format!("スキル値{i}"))
                {
                    skill_count = skill_count.max(i - 1);
                    break;
                }
                i += 1;
            }
            is_first = false;
        }

        let mut ideal = IdealAugmentation {
            table: parse_int_zero(table.cell(row, "テーブル")),
            ..Default::default()
        };
        if table.has_header("下位テーブル含フラグ") {
            ideal.is_include_lower = table.cell(row, "下位テーブル含フラグ") == "1";
        }
        ideal.is_enabled = true;
        if table.has_header("有効無効フラグ") {
            ideal.is_enabled = table.cell(row, "有効無効フラグ") == "1";
        }
        ideal.is_required = false;
        if table.has_header("必須フラグ") {
            ideal.is_required = table.cell(row, "必須フラグ") == "1";
        }
        ideal.is_one = table.cell(row, "部位制限フラグ") == "1";
        ideal.slot_increment = parse_int_zero(table.cell(row, "スロット"));
        ideal.disp_name = table.cell(row, "名前").to_string();
        // C# は ID 空欄でも GUID を生成しない (空のまま)
        ideal.name = table.cell(row, "管理用ID").to_string();

        let mut skills = Vec::new();
        for i in 1..=skill_count {
            if !table.has_header(&format!("スキル系統{i}"))
                || !table.has_header(&format!("スキル値{i}"))
            {
                break;
            }
            let skill = table.cell(row, &format!("スキル系統{i}"));
            let level = table.cell(row, &format!("スキル値{i}"));
            if skill.trim().is_empty() {
                break;
            }
            skills.push(Skill::additional(skill, parse_int_zero(level)));
        }
        ideal.skills = skills;

        let mut skill_minuses = Vec::new();
        for minus_index in table.cell(row, "スキルマイナス位置").split('-') {
            if !minus_index.trim().is_empty() {
                skill_minuses.push(parse_int_zero(minus_index));
            }
        }
        ideal.skill_minuses = skill_minuses;
        ideal.generic_skills[0] = parse_int_zero(table.cell(row, "c3スキル数"));
        ideal.generic_skills[1] = parse_int_zero(table.cell(row, "c6スキル数"));
        ideal.generic_skills[2] = parse_int_zero(table.cell(row, "c9スキル数"));
        ideal.generic_skills[3] = parse_int_zero(table.cell(row, "c12スキル数"));
        ideal.generic_skills[4] = parse_int_zero(table.cell(row, "c15スキル数"));

        ideal_list.push(ideal);
    }

    masters.ideals = Vec::new();
    for mut ideal in ideal_list {
        if ideal.disp_name.trim().is_empty() {
            ideal.disp_name = masters.make_ideal_augmentation_default_disp_name(ideal.table);
        }
        masters.ideals.push(ideal);
    }

    let mut skill_count = logic.max_augmentation_skill_count_actual;
    for ideal in &masters.ideals {
        if skill_count < ideal.skills.len() as i32 {
            skill_count = ideal.skills.len() as i32;
        }
        if skill_count < ideal.skill_minuses.len() as i32 {
            skill_count = ideal.skill_minuses.len() as i32;
        }
    }
    logic.max_augmentation_skill_count_actual = skill_count;
    Ok(())
}

pub fn save_ideal_csv(
    root: &Path,
    ideals: &[IdealAugmentation],
    logic: &LogicConfig,
) -> SimResult<()> {
    let mut body = Vec::new();
    for ideal in ideals {
        let mut cols = vec![
            ideal.table.to_string(),
            if ideal.is_include_lower { "1" } else { "0" }.to_string(),
            if ideal.is_one { "1" } else { "0" }.to_string(),
            if ideal.is_enabled { "1" } else { "0" }.to_string(),
            if ideal.is_required { "1" } else { "0" }.to_string(),
            ideal.slot_increment.to_string(),
            ideal.disp_name.clone(),
            ideal.name.clone(),
        ];
        for g in ideal.generic_skills {
            cols.push(g.to_string());
        }
        cols.push(
            ideal
                .skill_minuses
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join("-"),
        );
        for i in 0..logic.max_augmentation_skill_count_actual as usize {
            cols.push(
                ideal
                    .skills
                    .get(i)
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
            );
            cols.push(
                ideal
                    .skills
                    .get(i)
                    .map(|s| s.level.to_string())
                    .unwrap_or_default(),
            );
        }
        body.push(cols);
    }

    let mut headers: Vec<String> = vec![
        "テーブル".to_string(),
        "下位テーブル含フラグ".to_string(),
        "部位制限フラグ".to_string(),
        "有効無効フラグ".to_string(),
        "必須フラグ".to_string(),
        "スロット".to_string(),
        "名前".to_string(),
        "管理用ID".to_string(),
        "c3スキル数".to_string(),
        "c6スキル数".to_string(),
        "c9スキル数".to_string(),
        "c12スキル数".to_string(),
        "c15スキル数".to_string(),
        "スキルマイナス位置".to_string(),
    ];
    for i in 1..=logic.max_augmentation_skill_count_actual {
        headers.push(format!("スキル系統{i}"));
        headers.push(format!("スキル値{i}"));
    }
    let header_refs: Vec<&str> = headers.iter().map(|s| s.as_str()).collect();
    write_csv_crlf(&root.join("save").join("ideal.csv"), &header_refs, &body)
}

// ---- マイ検索条件 ----

pub fn save_my_condition_csv(root: &Path, my_conditions: &[SearchCondition]) -> SimResult<()> {
    let mut body = Vec::new();
    for condition in my_conditions {
        let opt = |v: Option<i32>| {
            v.map(|x| x.to_string())
                .unwrap_or_else(|| "null".to_string())
        };
        body.push(vec![
            condition.id.clone(),
            condition.disp_name.clone(),
            condition.weapon_slot1.to_string(),
            condition.weapon_slot2.to_string(),
            condition.weapon_slot3.to_string(),
            condition.sex.to_csv_str().to_string(),
            opt(condition.def),
            opt(condition.fire),
            opt(condition.water),
            opt(condition.thunder),
            opt(condition.ice),
            opt(condition.dragon),
            condition.skill_csv(),
        ]);
    }
    write_csv_crlf(
        &root.join("save").join("condition.csv"),
        &[
            "ID",
            "名前",
            "武器スロ1",
            "武器スロ2",
            "武器スロ3",
            "性別",
            "防御力",
            "火耐性",
            "水耐性",
            "雷耐性",
            "氷耐性",
            "龍耐性",
            "スキル",
        ],
        &body,
    )
}

pub fn load_my_condition_csv(root: &Path, masters: &mut Masters) -> SimResult<()> {
    masters.my_conditions = Vec::new();
    let table = read_save(root, "condition.csv", &["ID", "名前", "スキル"])?;
    for row in &table.rows {
        let mut condition = SearchCondition {
            id: table.cell(row, "ID").to_string(),
            disp_name: table.cell(row, "名前").to_string(),
            weapon_slot1: parse_int_zero(table.cell(row, "武器スロ1")).clamp(0, 4),
            weapon_slot2: parse_int_zero(table.cell(row, "武器スロ2")).clamp(0, 4),
            weapon_slot3: parse_int_zero(table.cell(row, "武器スロ3")).clamp(0, 4),
            sex: Sex::from_csv_str(table.cell(row, "性別")),
            ..Default::default()
        };
        let opt = |name: &str| {
            let v = table.cell(row, name);
            if v.trim().is_empty() || v == "null" {
                None
            } else {
                Some(parse_int_zero(v))
            }
        };
        condition.def = opt("防御力");
        condition.fire = opt("火耐性");
        condition.water = opt("水耐性");
        condition.thunder = opt("雷耐性");
        condition.ice = opt("氷耐性");
        condition.dragon = opt("龍耐性");
        condition.parse_skill_csv(table.cell(row, "スキル"));
        masters.my_conditions.push(condition);
    }
    Ok(())
}
