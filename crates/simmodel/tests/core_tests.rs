#![allow(clippy::field_reassign_with_default)]
// core_tests.rs — simmodel のユニットテスト。
// 実データを読むテストは crates/simmodel/data を temp にコピーしてから行う
// (LoadCharmCSV 等がロード時に save/*.csv を再書込するため本物の data は汚せない)。
use simmodel::config::LogicConfig;
use simmodel::model::*;
use simmodel::simulator::Simulator;
use std::fs;
use std::path::{Path, PathBuf};

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

// テストごとに独立した temp コピーを作る (並行実行で衝突しないよう nanos ベース)。
fn setup_temp_data(tag: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let uniq = format!(
        "risesim_test_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let dst = std::env::temp_dir().join(uniq);
    copy_dir_recursive(&src, &dst);
    dst
}

fn load_sim(tag: &str) -> (Simulator, PathBuf) {
    let dir = setup_temp_data(tag);
    let sim = Simulator::load(&dir).expect("load");
    (sim, dir)
}

fn deco(name: &str, slot: i32) -> Equipment {
    let mut e = Equipment::with_kind(EquipKind::Deco);
    e.name = name.to_string();
    e.set_disp_name(name);
    e.slot1 = slot;
    e
}

fn armor_with_slots(kind: EquipKind, s1: i32, s2: i32, s3: i32) -> Equipment {
    let mut e = Equipment::with_kind(kind);
    e.name = format!("armor_{s1}_{s2}_{s3}");
    e.slot1 = s1;
    e.slot2 = s2;
    e.slot3 = s3;
    e
}

// ---- 1. 実データのロード ----

#[test]
fn production_data_loads_with_exact_counts() {
    let (sim, _dir) = load_sim("prod");
    assert_eq!(sim.masters.skills.len(), 156, "skill systems");
    assert_eq!(sim.masters.generic_skills.len(), 128, "generic skills");
    assert_eq!(sim.masters.original_heads.len(), 213);
    assert_eq!(sim.masters.original_bodys.len(), 204);
    assert_eq!(sim.masters.original_arms.len(), 197);
    assert_eq!(sim.masters.original_waists.len(), 201);
    assert_eq!(sim.masters.original_legs.len(), 202);
    assert_eq!(sim.masters.decos.len(), 248);
}

#[test]
fn blood_character_u6c23_preserved() {
    let (sim, _dir) = load_sim("blood");
    // 血氣 の 氣 は U+6C23 (U+6C17 ではない)
    assert!(sim.masters.is_skill_name("血\u{6C23}"));
    assert!(!sim.masters.is_skill_name("血\u{6C17}"));
}

#[test]
fn row_no_6290_duplicates_intact() {
    let (sim, _dir) = load_sim("rowno");
    for list in [
        &sim.masters.original_heads,
        &sim.masters.original_bodys,
        &sim.masters.original_arms,
        &sim.masters.original_waists,
        &sim.masters.original_legs,
    ] {
        let count = list.iter().filter(|e| e.row_no == 6290).count();
        assert_eq!(count, 2, "row_no 6290 duplicated exactly twice");
    }
}

#[test]
fn errata_foasuto_corrected() {
    // エスピナファオスト が腕装備として存在し、フォアスト表記はデータに無い
    let (sim, _dir) = load_sim("errata");
    let equip = sim.masters.get_equip_by_name("エスピナファオスト", false);
    assert!(!equip.name.is_empty());
    assert_eq!(equip.kind, EquipKind::Arm);
}

// ---- 2. MakeMinusPatterns ----

#[test]
fn minus_patterns_single_zero() {
    let result = make_minus_patterns(&[0], 3, 0);
    assert_eq!(result, vec![vec![1], vec![2], vec![3]]);
}

#[test]
fn minus_patterns_two_zeros_non_increasing_order() {
    // 末尾 0 優先の再帰: 非増加列のみ。順序は [[1,1],[2,1],[2,2]]
    let result = make_minus_patterns(&[0, 0], 2, 0);
    assert_eq!(result, vec![vec![1, 1], vec![2, 1], vec![2, 2]]);
}

#[test]
fn minus_patterns_trailing_zero_priority() {
    // [1,0] は末尾の 0 (index 1) から埋める: i=0 -> [1,1] (これ以上 0 なし), i=1 -> [1,2]
    let result = make_minus_patterns(&[1, 0], 2, 0);
    assert_eq!(result, vec![vec![1, 1], vec![1, 2]]);
}

#[test]
fn minus_patterns_no_zero_returns_self() {
    let result = make_minus_patterns(&[2, 1], 2, 0);
    assert_eq!(result, vec![vec![2, 1]]);
}

#[test]
fn minus_patterns_empty_input() {
    let result = make_minus_patterns(&[], 2, 0);
    assert_eq!(result, vec![Vec::<i32>::new()]);
}

#[test]
fn ideal_master_skips_zero_skill_base_safely() {
    // base_skill_count == 0 かつマイナスパターン非空 → ゼロ除算にならず安全にスキップ。
    // 0 スキル防具 (original_bodys 等に 1 件ずつある) があってもロードが落ちないことは
    // production_data_loads_with_exact_counts で担保済み。ここでは理想錬成が乗ることを直接確認。
    let (mut sim, _dir) = load_sim("minuszero");
    let mut ideal = IdealAugmentation::default();
    ideal.name = "test_ideal".to_string();
    ideal.disp_name = "テスト理想".to_string();
    ideal.table = 1;
    ideal.is_include_lower = true;
    ideal.skill_minuses = vec![0];
    ideal.slot_increment = 1;
    std::sync::Arc::make_mut(&mut sim.masters)
        .ideals
        .push(ideal);
    std::sync::Arc::make_mut(&mut sim.masters).refresh_equipment_masters();
    // パニックせず理想防具が生成される (table 1 の防具があれば)
    assert!(sim.masters.ideal_heads.len() >= sim.masters.heads.len());
}

// ---- 3. CalcIdealSlot ----

#[test]
fn calc_ideal_slot_from_zero() {
    assert_eq!(calc_ideal_slot([0, 0, 0], 1), [1, 0, 0]);
    assert_eq!(calc_ideal_slot([0, 0, 0], 2), [1, 1, 0]);
    assert_eq!(calc_ideal_slot([0, 0, 0], 3), [1, 1, 1]);
    assert_eq!(calc_ideal_slot([0, 0, 0], 4), [2, 1, 1]);
    assert_eq!(calc_ideal_slot([0, 0, 0], 5), [3, 1, 1]);
    assert_eq!(calc_ideal_slot([0, 0, 0], 6), [4, 1, 1]);
}

#[test]
fn calc_ideal_slot_from_321() {
    assert_eq!(calc_ideal_slot([3, 2, 1], 1), [4, 2, 1]);
    assert_eq!(calc_ideal_slot([3, 2, 1], 2), [4, 3, 1]);
    assert_eq!(calc_ideal_slot([3, 2, 1], 3), [4, 4, 1]);
    assert_eq!(calc_ideal_slot([3, 2, 1], 4), [4, 4, 2]);
    assert_eq!(calc_ideal_slot([3, 2, 1], 5), [4, 4, 3]);
    assert_eq!(calc_ideal_slot([3, 2, 1], 6), [4, 4, 4]);
}

#[test]
fn calc_ideal_slot_saturated() {
    assert_eq!(calc_ideal_slot([4, 4, 4], 3), [4, 4, 4]);
    assert_eq!(calc_ideal_slot([2, 2, 2], 0), [2, 2, 2]);
}

// ---- 4. 風雷合一 ----

fn furai_masters() -> Masters {
    let mut masters = Masters::new();
    masters.skills = vec![Skill::new("風雷合一", 5), Skill::new("攻撃", 7)];
    masters
}

fn furai_set(furai_lv: i32, head_extra: Vec<Skill>, body_skills: Vec<Skill>) -> EquipSet {
    let mut set = EquipSet::default();
    let mut head = armor_with_slots(EquipKind::Head, 0, 0, 0);
    let mut skills = vec![Skill::new("風雷合一", furai_lv)];
    skills.extend(head_extra);
    head.skills = skills;
    set.head = head;
    let mut body = armor_with_slots(EquipKind::Body, 0, 0, 0);
    body.skills = body_skills;
    set.body = body;
    set
}

fn find_skill<'a>(skills: &'a [Skill], name: &str) -> Option<&'a Skill> {
    skills.iter().find(|s| s.name == name && s.level > 0)
}

#[test]
fn furai_lv3_no_boost() {
    let masters = furai_masters();
    let set = furai_set(3, vec![Skill::new("攻撃", 2)], vec![Skill::new("攻撃", 1)]);
    let skills = set.skills(&masters, "風雷合一");
    assert_eq!(find_skill(&skills, "風雷合一").unwrap().level, 3);
    assert_eq!(find_skill(&skills, "攻撃").unwrap().level, 3);
}

#[test]
fn furai_lv4_boosts_armor_skills_by_one() {
    let masters = furai_masters();
    let set = furai_set(4, vec![Skill::new("攻撃", 2)], vec![Skill::new("攻撃", 1)]);
    let skills = set.skills(&masters, "風雷合一");
    // 風雷合一自身もブースト対象: 4 + 1 = 5 (max 5 でクランプ)
    assert_eq!(find_skill(&skills, "風雷合一").unwrap().level, 5);
    // 攻撃 3 (2+1) + ブースト 1 = 4
    assert_eq!(find_skill(&skills, "攻撃").unwrap().level, 4);
}

#[test]
fn furai_lv5_boosts_by_two_and_clamps() {
    let masters = furai_masters();
    let set = furai_set(5, vec![Skill::new("攻撃", 2)], vec![Skill::new("攻撃", 1)]);
    let skills = set.skills(&masters, "風雷合一");
    // 5 + 2 = 7 だが max 5 にクランプ
    assert_eq!(find_skill(&skills, "風雷合一").unwrap().level, 5);
    // 攻撃 3 + ブースト 2 = 5
    assert_eq!(find_skill(&skills, "攻撃").unwrap().level, 5);
}

#[test]
fn furai_excludes_additional_skills() {
    let masters = furai_masters();
    // 追加スキル (錬成) の攻撃+1 はブースト対象外
    let set = furai_set(
        4,
        vec![Skill::new("攻撃", 2), Skill::additional("攻撃", 1)],
        vec![],
    );
    let skills = set.skills(&masters, "風雷合一");
    // 攻撃: base 2 + additional 1 + ブースト 1 = 4。additional が対象だと 5 になる
    assert_eq!(find_skill(&skills, "攻撃").unwrap().level, 4);
}

// ---- 5. 空きスロット ----

#[test]
fn empty_slot_num_valid() {
    let mut set = EquipSet::default();
    set.weapon_slot1 = 4;
    set.head = armor_with_slots(EquipKind::Head, 4, 0, 0);
    set.decos = vec![deco("d1", 4)];
    // 武器 4 と頭 4 で Lv4 が 2 つ、装飾品 1 つ使用
    assert_eq!(set.empty_slot_num(), "Lv1:0, Lv2:0, Lv3:0, Lv4:1");
    assert!(set.is_deco_valid());
}

#[test]
fn empty_slot_num_invalid_when_lacking() {
    let mut set = EquipSet::default();
    set.weapon_slot1 = 4;
    set.decos = vec![deco("d1", 4), deco("d2", 4)];
    assert_eq!(set.empty_slot_num(), "invalid");
    assert!(!set.is_deco_valid());
}

#[test]
fn empty_slot_num_small_slot_cascades_upward() {
    // Lv1 装飾品を Lv1 スロなし・Lv2 スロありではめる: 上位スロットで代用可能
    let mut set = EquipSet::default();
    set.weapon_slot1 = 2;
    set.decos = vec![deco("d1", 1)];
    assert_eq!(set.empty_slot_num(), "Lv1:0, Lv2:0, Lv3:0, Lv4:0");
    assert!(set.is_deco_valid());
}

#[test]
fn empty_gskill_num_valid_and_invalid() {
    let mut set = EquipSet::default();
    let mut head = armor_with_slots(EquipKind::Head, 0, 0, 0);
    head.generic_skills[0] = 1; // c3 が 1 つ
    set.head = head;
    let mut gskill = Equipment::with_kind(EquipKind::GSkill);
    gskill.generic_skills[0] = 1;
    set.generic_skills = vec![gskill];
    assert_eq!(set.empty_gskill_num(), "c3:0, c6:0, c9:0, c12:0, c15:0");
    assert!(set.is_gskill_valid());

    // 供給がなければ invalid。c3 不足は上位コストで補えない (補助方向は上位→下位ではなく下位不足の上位繰上げ)
    let mut set2 = EquipSet::default();
    let mut gskill2 = Equipment::with_kind(EquipKind::GSkill);
    gskill2.generic_skills[0] = 1;
    set2.generic_skills = vec![gskill2];
    assert_eq!(set2.empty_gskill_num(), "invalid");
    assert!(!set2.is_gskill_valid());
}

// ---- 6. 装飾品の例・CSV 出力 ----

#[test]
fn deco_example_setting_places_in_weapon_slot() {
    let mut set = EquipSet::default();
    set.weapon_slot1 = 4;
    set.decos = vec![deco("達人珠【4】", 4)];
    let masters = Masters::new();
    let desc = set.description(&masters, "風雷合一");
    assert!(
        desc.contains("・武器スロ\n達人珠【4】\n"),
        "deco example in description: {desc}"
    );
}

#[test]
fn deco_name_csv_multiline_3decos() {
    let mut set = EquipSet::default();
    set.decos = vec![deco("a", 1), deco("b", 1), deco("c", 1)];
    // count=3: secondLineIdx=1, thirdLineIdx=2 -> "a,\nb,\nc"
    assert_eq!(set.deco_name_csv_multiline(), "a,\nb,\nc");
}

#[test]
fn deco_name_csv_multiline_2decos() {
    let mut set = EquipSet::default();
    set.decos = vec![deco("a", 1), deco("b", 1)];
    // count=2: secondLineIdx=0 (i=0 優先で無効), thirdLineIdx=1 -> "a,\nb"
    assert_eq!(set.deco_name_csv_multiline(), "a,\nb");
}

#[test]
fn deco_name_csv_multiline_1deco() {
    let mut set = EquipSet::default();
    set.decos = vec![deco("a", 1)];
    assert_eq!(set.deco_name_csv_multiline(), "a");
}

// ---- 7. 泣シミュ読込 ----

#[test]
fn nayuta_style_augmentation_import() {
    let (mut sim, dir) = load_sim("nayuta");
    let base_name = sim.masters.original_heads[0].name.clone();
    let base_slot1 = sim.masters.original_heads[0].slot1;
    // 種類・名前・管理用ID 列が無い旧形式 (泣シミュ由来)
    let csv_text = format!(
        "ベース装備,防御力増減,火耐性増減,水耐性増減,雷耐性増減,氷耐性増減,龍耐性増減,泣読込用1,泣読込用2,泣読込用3,スキル系統1,スキル値1\n{base_name},5,0,0,0,0,0,1,0,0,攻撃,2\n"
    );
    fs::write(dir.join("save").join("augmentation.csv"), csv_text).unwrap();
    let mut logic = sim.logic.clone();
    simmodel::file_operation::load_augmentation_csv(
        &dir,
        std::sync::Arc::make_mut(&mut sim.masters),
        &mut logic,
    )
    .unwrap();
    assert_eq!(sim.masters.augmentations.len(), 1);
    let aug = &sim.masters.augmentations[0];
    assert_eq!(aug.kind, EquipKind::Head, "kind derived from base equip");
    assert_eq!(aug.slot1, base_slot1 + 1, "slot = base + increment");
    assert!(!aug.name.is_empty(), "GUID generated");
    assert_eq!(aug.skills.len(), 1);
    assert!(aug.skills[0].is_additional);
    assert_eq!(aug.skills[0].name, "攻撃");
}

#[test]
fn charm_load_does_not_break_on_empty_skill1() {
    let (mut sim, dir) = load_sim("charmnb");
    // スキル系統1 が空でも スキル系統2 は読まれる (C# は break しない)
    let csv_text = "スキル系統1,スキル値1,スキル系統2,スキル値2,スロット1,スロット2,スロット3,内部管理ID\n,0,攻撃,3,2,1,0,test-guid-1\n";
    fs::write(dir.join("save").join("charm.csv"), csv_text).unwrap();
    simmodel::file_operation::load_charm_csv(
        &dir,
        std::sync::Arc::make_mut(&mut sim.masters),
        &sim.logic,
    )
    .unwrap();
    assert_eq!(sim.masters.charms.len(), 1);
    let charm = &sim.masters.charms[0];
    assert_eq!(charm.skills.len(), 1);
    assert_eq!(charm.skills[0].name, "攻撃");
    assert_eq!(charm.skills[0].level, 3);
    assert_eq!(charm.name, "test-guid-1");
}

#[test]
fn charm_load_generates_guid_when_blank() {
    let (_, dir) = load_sim("charmguid");
    let csv_text = "スキル系統1,スキル値1,スキル系統2,スキル値2,スロット1,スロット2,スロット3,内部管理ID\n攻撃,1,,,0,0,0,\n";
    fs::write(dir.join("save").join("charm.csv"), csv_text).unwrap();
    let sim = Simulator::load(&dir).unwrap();
    assert_eq!(sim.masters.charms.len(), 1);
    assert!(!sim.masters.charms[0].name.is_empty(), "GUID generated");
    // 再保存で内部管理IDが書き戻されている
    let saved = fs::read_to_string(dir.join("save").join("charm.csv")).unwrap();
    assert!(saved.contains(&sim.masters.charms[0].name));
}

#[test]
fn clude_errata_corrected() {
    let (mut sim, dir) = load_sim("cludeerrata");
    let csv_text = "対象,種別\nエスピナフォアスト,0\n";
    fs::write(dir.join("save").join("clude.csv"), csv_text).unwrap();
    simmodel::file_operation::load_clude_csv(&dir, std::sync::Arc::make_mut(&mut sim.masters))
        .unwrap();
    assert_eq!(sim.masters.cludes.len(), 1);
    assert_eq!(sim.masters.cludes[0].name, "エスピナファオスト");
}

// ---- 8. カスケード削除 ----

#[test]
fn delete_charm_cascades_myset_and_clude() {
    let (mut sim, _dir) = load_sim("cascadecharm");
    let charm = sim.add_charm(vec![Skill::new("攻撃", 1)], 1, 0, 0).unwrap();
    sim.add_exclude(&charm.name).unwrap();
    assert!(sim.masters.cludes.iter().any(|c| c.name == charm.name));

    let mut set = EquipSet::default();
    set.name = "テストマイセット".to_string();
    set.charm = charm.clone();
    sim.add_myset(set).unwrap();
    assert_eq!(sim.masters.my_sets.len(), 1);

    sim.delete_charm(&charm.name).unwrap();
    assert!(sim.masters.charms.is_empty(), "charm deleted");
    assert!(sim.masters.my_sets.is_empty(), "myset cascaded");
    assert!(
        !sim.masters.cludes.iter().any(|c| c.name == charm.name),
        "clude cascaded"
    );
}

#[test]
fn delete_augmentation_cascades_myset_and_clude() {
    let (mut sim, _dir) = load_sim("cascadeaug");
    let base_name = sim.masters.original_heads[0].name.clone();
    let mut aug = Augmentation::default();
    aug.name = "aug-test-1".to_string();
    aug.disp_name = "錬成テスト".to_string();
    aug.kind = EquipKind::Head;
    aug.base_name = base_name;
    sim.add_augmentation(aug.clone()).unwrap();
    sim.add_exclude(&aug.name).unwrap();

    // 錬成装備をマスタに反映してマイセットを組む
    std::sync::Arc::make_mut(&mut sim.masters).refresh_equipment_masters();
    let aug_equip = sim.masters.get_equip_by_name(&aug.name, false);
    assert!(
        !aug_equip.name.is_empty(),
        "augmentation in equipment master"
    );
    let mut set = EquipSet::default();
    set.name = "錬成マイセット".to_string();
    set.head = aug_equip;
    sim.add_myset(set).unwrap();

    sim.delete_augmentation(&aug).unwrap();
    assert!(sim.masters.augmentations.is_empty());
    assert!(sim.masters.my_sets.is_empty(), "myset cascaded");
    assert!(
        !sim.masters.cludes.iter().any(|c| c.name == aug.name),
        "clude cascaded"
    );
}

#[test]
fn delete_ideal_augmentation_cascades_myset() {
    let (mut sim, _dir) = load_sim("cascadeideal");
    let mut ideal = IdealAugmentation::default();
    ideal.name = "ideal-test-1".to_string();
    ideal.disp_name = "理想テスト".to_string();
    ideal.table = 1;
    ideal.is_include_lower = true;
    ideal.slot_increment = 1;
    sim.add_ideal_augmentation(ideal.clone()).unwrap();

    std::sync::Arc::make_mut(&mut sim.masters).refresh_equipment_masters();
    // 理想錬成防具が生成されているはず (table<=1 の防具がある前提)
    let ideal_equip = sim
        .masters
        .ideal_heads
        .iter()
        .find(|e| e.ideal.is_some())
        .cloned();
    if let Some(equip) = ideal_equip {
        let mut set = EquipSet::default();
        set.name = "理想マイセット".to_string();
        set.head = equip;
        sim.add_myset(set).unwrap();
        assert_eq!(sim.masters.my_sets.len(), 1);

        sim.delete_ideal_augmentation(&ideal).unwrap();
        assert!(sim.masters.ideals.is_empty());
        assert!(sim.masters.my_sets.is_empty(), "myset cascaded");
    } else {
        // table 1 の防具が無い環境でも削除自体は通る
        sim.delete_ideal_augmentation(&ideal).unwrap();
        assert!(sim.masters.ideals.is_empty());
    }
}

// ---- 9. マイセット登録中の反映 ----

#[test]
fn save_myset_marks_charm_in_use() {
    let (mut sim, dir) = load_sim("inuse");
    let charm = sim.add_charm(vec![Skill::new("攻撃", 1)], 1, 0, 0).unwrap();
    let mut set = EquipSet::default();
    set.name = "使用するマイセット".to_string();
    set.charm = charm.clone();
    sim.add_myset(set).unwrap();

    let saved = fs::read_to_string(dir.join("save").join("charm.csv")).unwrap();
    let line = saved
        .lines()
        .find(|l| l.contains(&charm.name))
        .expect("charm row");
    assert!(
        line.contains("マイセット登録中"),
        "charm row marked in-use: {line}"
    );
}

// ---- 10. MaxAugmentationSkillCountActual ----

#[test]
fn max_augmentation_skill_count_actual_mutated() {
    let (mut sim, dir) = load_sim("maxaug");
    assert_eq!(sim.logic.max_augmentation_skill_count_actual, 7);
    // スキルマイナス 8 個の理想錬成で actual が 8 になる
    let csv_text = "テーブル,下位テーブル含フラグ,部位制限フラグ,有効無効フラグ,必須フラグ,スロット,名前,管理用ID,c3スキル数,c6スキル数,c9スキル数,c12スキル数,c15スキル数,スキルマイナス位置,スキル系統1,スキル値1\n1,1,0,1,0,0,テスト,ideal-x,0,0,0,0,0,0-0-0-0-0-0-0-0,攻撃,1\n";
    fs::write(dir.join("save").join("ideal.csv"), csv_text).unwrap();
    let mut logic = sim.logic.clone();
    simmodel::file_operation::load_ideal_csv(
        &dir,
        std::sync::Arc::make_mut(&mut sim.masters),
        &mut logic,
    )
    .unwrap();
    assert_eq!(logic.max_augmentation_skill_count_actual, 8);
}

#[test]
fn ideal_load_does_not_generate_guid() {
    // C# は理想錬成の ID 空欄に GUID を振らない (空のまま)
    let (mut sim, dir) = load_sim("idealnoguid");
    let csv_text = "テーブル,下位テーブル含フラグ,部位制限フラグ,有効無効フラグ,スロット,名前,管理用ID,c3スキル数,c6スキル数,c9スキル数,c12スキル数,c15スキル数,スキルマイナス位置\n1,0,0,1,0,テスト,,0,0,0,0,0,\n";
    fs::write(dir.join("save").join("ideal.csv"), csv_text).unwrap();
    let mut logic = sim.logic.clone();
    simmodel::file_operation::load_ideal_csv(
        &dir,
        std::sync::Arc::make_mut(&mut sim.masters),
        &mut logic,
    )
    .unwrap();
    assert_eq!(sim.masters.ideals.len(), 1);
    assert_eq!(
        sim.masters.ideals[0].name, "",
        "no GUID generated for ideal"
    );
}

// ---- 11. atomic write ----

#[test]
fn atomic_write_leaves_no_temp_files() {
    let (_sim, dir) = load_sim("atomic");
    for entry in fs::read_dir(dir.join("save")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().to_string();
        assert!(!name.contains(".tmp."), "no temp file left: {name}");
    }
}

// ---- 12. ラウンドトリップ ----

#[test]
fn roundtrip_all_save_csvs() {
    let (mut sim, dir) = load_sim("roundtrip");

    let charm = sim
        .add_charm(
            vec![Skill::new("攻撃", 2), Skill::new("見切り", 1)],
            3,
            2,
            1,
        )
        .unwrap();
    let base_name = sim.masters.original_heads[0].name.clone();
    let mut aug = Augmentation::default();
    aug.name = "aug-rt".to_string();
    aug.disp_name = "往復錬成".to_string();
    aug.kind = EquipKind::Head;
    aug.base_name = base_name;
    aug.slot1 = 2;
    aug.def = 10;
    aug.skills = vec![Skill::additional("攻撃", 1)];
    sim.add_augmentation(aug).unwrap();

    let mut ideal = IdealAugmentation::default();
    ideal.name = "ideal-rt".to_string();
    ideal.disp_name = "往復理想".to_string();
    ideal.table = 2;
    ideal.is_include_lower = true;
    ideal.is_required = true;
    ideal.slot_increment = 2;
    ideal.generic_skills[1] = 1;
    ideal.skills = vec![Skill::additional("見切り", 2)];
    sim.add_ideal_augmentation(ideal).unwrap();

    sim.add_exclude("カムラノ装【頭巾】覇").unwrap();
    sim.update_recent_skill(&[Skill::new("攻撃", 7)]).unwrap();

    let mut cond = SearchCondition::default();
    cond.id = "cond-rt".to_string();
    cond.disp_name = "往復条件".to_string();
    cond.weapon_slot1 = 4;
    cond.def = Some(700);
    cond.add_skill(Skill::new("攻撃", 4));
    sim.add_my_condition(cond).unwrap();

    let mut set = EquipSet::default();
    set.name = "往復マイセット".to_string();
    set.charm = charm.clone();
    set.weapon_slot1 = 3;
    set.head = sim.masters.original_heads[0].clone();
    sim.add_myset(set).unwrap();

    // 再ロードして検証
    let sim2 = Simulator::load(&dir).unwrap();
    assert_eq!(sim2.masters.charms.len(), 1);
    assert_eq!(sim2.masters.charms[0].skills.len(), 2);
    assert_eq!(sim2.masters.charms[0].slot1, 3);
    assert_eq!(sim2.masters.augmentations.len(), 1);
    assert_eq!(sim2.masters.augmentations[0].disp_name, "往復錬成");
    assert_eq!(sim2.masters.augmentations[0].def, 10);
    assert_eq!(sim2.masters.ideals.len(), 1);
    assert!(
        sim2.masters.ideals[0].is_required,
        "is_required round-trips"
    );
    assert!(sim2.masters.ideals[0].is_include_lower);
    assert_eq!(sim2.masters.cludes.len(), 1);
    assert!(sim2.masters.recent_skill_names.iter().any(|n| n == "攻撃"));
    assert_eq!(sim2.masters.my_conditions.len(), 1);
    assert_eq!(sim2.masters.my_conditions[0].def, Some(700));
    assert_eq!(sim2.masters.my_conditions[0].skills[0].name, "攻撃");
    assert_eq!(sim2.masters.my_sets.len(), 1);
    assert_eq!(sim2.masters.my_sets[0].name, "往復マイセット");
    assert_eq!(sim2.masters.my_sets[0].charm.name, charm.name);
    assert_eq!(sim2.masters.my_sets[0].weapon_slot1, 3);

    // 7 save csv すべて存在してヘッダを持つ
    for f in [
        "clude.csv",
        "charm.csv",
        "augmentation.csv",
        "ideal.csv",
        "myset.csv",
        "recentSkill.csv",
        "condition.csv",
    ] {
        let content = fs::read_to_string(dir.join("save").join(f)).unwrap();
        assert!(!content.is_empty(), "{f} non-empty");
    }
}

// ---- 13. SearchCondition::add_skill ----

#[test]
fn add_skill_fixed_beats_unfixed() {
    let mut cond = SearchCondition::default();
    cond.add_skill(Skill::new("攻撃", 3));
    let mut fixed = Skill::new("攻撃", 2);
    fixed.is_fixed = true;
    // fixed はレベルが低くても上書きする
    assert!(cond.add_skill(fixed));
    assert_eq!(cond.skills[0].level, 2);
    assert!(cond.skills[0].is_fixed);
}

#[test]
fn add_skill_unfixed_rejected_against_fixed() {
    let mut cond = SearchCondition::default();
    let mut fixed = Skill::new("攻撃", 2);
    fixed.is_fixed = true;
    cond.add_skill(fixed);
    assert!(!cond.add_skill(Skill::new("攻撃", 7)));
    assert_eq!(cond.skills[0].level, 2);
}

#[test]
fn add_skill_higher_level_wins() {
    let mut cond = SearchCondition::default();
    cond.add_skill(Skill::new("攻撃", 3));
    assert!(!cond.add_skill(Skill::new("攻撃", 2)));
    assert_eq!(cond.skills[0].level, 3);
    assert!(cond.add_skill(Skill::new("攻撃", 5)));
    assert_eq!(cond.skills[0].level, 5);
}

// ---- 14. Config ----

#[test]
fn logic_config_matches_production_csv() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let logic = LogicConfig::load(&dir).unwrap();
    assert_eq!(logic.max_recent_skill_count, 20);
    assert_eq!(logic.max_equip_skill_count, 5);
    assert_eq!(logic.max_charm_skill_count, 2);
    assert_eq!(logic.max_deco_skill_count, 2);
    assert_eq!(logic.max_augmentation_skill_count, 7);
    assert_eq!(logic.max_degree_of_parallelism, 4);
    assert_eq!(logic.furai_name, "風雷合一");
}

// ---- 15. 除外固定 CRUD ----

#[test]
fn add_include_replaces_same_kind() {
    let (mut sim, _dir) = load_sim("include");
    let head1 = sim.masters.original_heads[0].name.clone();
    let head2 = sim.masters.original_heads[1].name.clone();
    sim.add_include(&head1).unwrap();
    sim.add_include(&head2).unwrap();
    let includes: Vec<&Clude> = sim
        .masters
        .cludes
        .iter()
        .filter(|c| c.kind == CludeKind::Include)
        .collect();
    assert_eq!(includes.len(), 1, "same-kind include replaced");
    assert_eq!(includes[0].name, head2);
}

#[test]
fn add_include_rejects_deco() {
    let (mut sim, _dir) = load_sim("incldeco");
    let deco_name = sim.masters.decos[0].name.clone();
    let result = sim.add_include(&deco_name).unwrap();
    assert!(result.is_none(), "deco cannot be included");
}

#[test]
fn exclude_by_rare_excludes_low_rare() {
    let (mut sim, _dir) = load_sim("excrare");
    sim.exclude_by_rare(4).unwrap();
    let excluded = sim
        .masters
        .cludes
        .iter()
        .filter(|c| c.kind == CludeKind::Exclude)
        .count();
    assert!(excluded > 0, "rare<=4 armors excluded");
    // レア4以下の頭装備が全部除外されているか1件確認
    let rare4_head = sim
        .masters
        .original_heads
        .iter()
        .find(|e| e.rare <= 4)
        .unwrap();
    assert!(sim.masters.cludes.iter().any(|c| c.name == rare4_head.name));
}
