// Searches and the charm import against the production data.
use simmodel::job::{Job, JobOutput};
use simmodel::model::*;
use simmodel::simulator::Simulator;
use std::path::{Path, PathBuf};

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let t = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

struct Data(PathBuf);

impl Data {
    fn new(tag: &str) -> Data {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        let name = format!("risesim_search_test_{}_{}", tag, std::process::id());
        let dst = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dst);
        copy_dir(&src, &dst);
        Data(dst)
    }

    fn load(&self) -> Simulator {
        Simulator::load(&self.0).unwrap()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join("save").join(name)).unwrap()
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn finish(sim: &mut Simulator, job: Job) -> (Vec<EquipSet>, bool) {
    match job.wait().unwrap().output {
        JobOutput::Search { searcher, all } => (sim.adopt_searcher(*searcher), all),
        _ => panic!("not a search"),
    }
}

fn search(sim: &mut Simulator, condition: SearchCondition, limit: i32) -> (Vec<EquipSet>, bool) {
    let job = sim.start_search(condition, limit);
    finish(sim, job)
}

fn condition(skills: &[(&str, i32)]) -> SearchCondition {
    let mut c = SearchCondition {
        sex: Sex::Male,
        ..Default::default()
    };
    for (name, level) in skills {
        c.add_skill(Skill::new(name, *level));
    }
    c
}

fn level(sim: &Simulator, set: &EquipSet, name: &str) -> i32 {
    let skills = set.skills(&sim.masters, &sim.logic.furai_name);
    skills
        .iter()
        .find(|s| s.name == name)
        .map_or(0, |s| s.level)
}

#[test]
fn limit_zero_and_negative_return_nothing() {
    let data = Data::new("limit");
    let mut sim = data.load();
    for limit in [0, -3] {
        let (sets, all) = search(&mut sim, condition(&[("攻撃", 7)]), limit);
        assert!(sets.is_empty() && !all);
    }
}

#[test]
fn search_returns_feasible_sets_and_more_continues() {
    let data = Data::new("more");
    let mut sim = data.load();
    assert!(sim.start_search_more(1).is_none());
    let (first, _) = search(&mut sim, condition(&[("攻撃", 7), ("見切り", 5)]), 2);
    assert_eq!(first.len(), 2);
    let job = sim.start_search_more(3).unwrap();
    let (more, _) = finish(&mut sim, job);
    assert_eq!(more[..2], first[..]);
    assert_eq!(more.len(), 5);
    for pair in more.windows(2) {
        assert!(pair[0].maxdef() >= pair[1].maxdef());
    }
    for set in &more {
        assert!(level(&sim, set, "攻撃") >= 7 && level(&sim, set, "見切り") >= 5);
        assert!(set.is_deco_valid());
    }
}

#[test]
fn impossible_condition_ends_with_everything_found() {
    let data = Data::new("impossible");
    let mut sim = data.load();
    let mut c = condition(&[("攻撃", 7)]);
    c.def = Some(100_000);
    let (sets, all) = search(&mut sim, c, 5);
    assert!(sets.is_empty() && all);
    let (sets, all) = search(&mut sim, condition(&[("無いスキル", 1)]), 5);
    assert!(sets.is_empty() && all);
}

#[test]
fn extra_skills_can_really_be_added() {
    let data = Data::new("extra");
    let mut sim = data.load();
    // A narrow condition, so that some levels fit and some do not.
    let mut base = condition(&[("攻撃", 7), ("見切り", 7), ("弱点特効", 3), ("超会心", 3)]);
    base.def = Some(760);
    let output = sim.start_extra_search(base.clone()).wait().unwrap().output;
    let JobOutput::Extra(skills) = output else {
        panic!("extra search failed");
    };
    let names: Vec<String> = sim.masters.skills.iter().map(|s| s.name.clone()).collect();
    let places: Vec<usize> = skills
        .iter()
        .map(|s| names.iter().position(|n| *n == s.name).unwrap())
        .collect();
    assert!(places.is_sorted());
    assert!(!skills.is_empty());
    // Check a spread of skills one by one: the highest level fits, the next does not.
    for index in (0..names.len()).step_by(12) {
        let name = names[index].to_string();
        if base.skills.iter().any(|s| s.name == name) {
            continue;
        }
        let best = skills.iter().filter(|s| s.name == name);
        let best = best.map(|s| s.level).max().unwrap_or(0);
        for lv in [best, best + 1] {
            if lv == 0 || lv > sim.masters.skill_max_level(&name) {
                continue;
            }
            let mut c = base.clone();
            c.add_skill(Skill::new(&name, lv));
            let (sets, _) = search(&mut sim, c, 1);
            assert_eq!(sets.len() == 1, lv == best, "{name} {lv}");
        }
    }
}

fn ideal(name: &str) -> IdealAugmentation {
    IdealAugmentation {
        name: name.to_string(),
        disp_name: name.to_string(),
        table: 6,
        is_include_lower: true,
        generic_skills: [0, 0, 1, 0, 0],
        ..Default::default()
    }
}

#[test]
fn ideal_flags_take_effect_without_a_restart() {
    let data = Data::new("ideal");
    let mut sim = data.load();
    sim.add_ideal_augmentation(ideal("i1")).unwrap();
    let mut c = condition(&[("攻撃", 4)]);
    c.include_ideal_augmentation = true;
    let uses = |sim: &mut Simulator, c: &SearchCondition| {
        let (sets, _) = search(sim, c.clone(), 1);
        sets.first().map(|set| set.has_ideal())
    };
    sim.enable_all_ideals(false).unwrap();
    assert_eq!(uses(&mut sim, &c), Some(false));
    sim.set_ideal_flags("i1", true, true).unwrap();
    assert_eq!(uses(&mut sim, &c), Some(true));
    let job = {
        let (sets, _) = search(&mut sim, c, 1);
        sim.start_pattern_search(sets[0].clone()).unwrap()
    };
    let JobOutput::Pattern(sets) = job.wait().unwrap().output else {
        panic!("pattern search failed");
    };
    assert!(sets.iter().all(|set| set.is_gskill_valid()));
}

#[test]
fn my_sets_follow_an_updated_augmentation() {
    let data = Data::new("update");
    let mut sim = data.load();
    let base = sim.masters.heads[0].clone();
    let mut aug = Augmentation {
        name: "a1".to_string(),
        disp_name: "a".to_string(),
        kind: EquipKind::Head,
        base_name: base.name.clone(),
        def: 1,
        ..Default::default()
    };
    sim.add_augmentation(aug.clone()).unwrap();
    let head = sim.masters.get_equip_by_name("a1", true);
    assert_eq!(head.maxdef, base.maxdef + 1);
    let set = EquipSet {
        head,
        ..Default::default()
    };
    sim.add_myset(set).unwrap();
    aug.def = 5;
    sim.update_augmentation(&aug).unwrap();
    assert_eq!(sim.masters.my_sets[0].maxdef(), base.maxdef + 5);
    sim.rename_myset(0, "b").unwrap();
    assert_eq!(data.load().masters.my_sets[0].name, "b");
}

#[test]
fn import_replaces_charms_and_what_used_them() {
    let data = Data::new("import");
    let mut sim = data.load();
    let old = sim
        .read_charms("攻撃,2,見切り,1,2,1,0\n弱点特効,1,,0,3,0,0\n")
        .unwrap();
    assert!(old.unknown_skills.is_empty());
    sim.import_charms(old.charms).unwrap();
    let ids: Vec<String> = sim.masters.charms.iter().map(|c| c.name.clone()).collect();
    for charm in sim.masters.charms.clone() {
        sim.add_exclude(&charm.name).unwrap();
        let set = EquipSet {
            charm,
            ..Default::default()
        };
        sim.add_myset(set).unwrap();
    }

    let new = sim
        .read_charms("Attack Boost,1,,0,0,0,0\n見切り,1,攻撃,2,2,1,0\n")
        .unwrap();
    assert_eq!(new.unknown_skills, ["Attack Boost"]);
    let summary = sim.import_charms(new.charms).unwrap();
    assert_eq!((summary.removed_my_sets, summary.removed_cludes), (1, 1));
    let loaded = data.load();
    for sim in [&sim, &loaded] {
        assert_eq!(sim.masters.charms.len(), 2);
        assert_eq!(sim.masters.charms[1].name, ids[0]);
        assert_eq!(sim.masters.my_sets.len(), 1);
        assert_eq!(sim.masters.my_sets[0].charm.name, ids[0]);
        assert_eq!(sim.masters.cludes.len(), 1);
    }
}

#[test]
fn a_failed_import_changes_nothing() {
    let data = Data::new("failed");
    let mut sim = data.load();
    let old = sim.read_charms("攻撃,2,,0,0,0,0\n").unwrap();
    sim.import_charms(old.charms).unwrap();
    let charm = sim.masters.charms[0].clone();
    let set = EquipSet {
        charm,
        ..Default::default()
    };
    sim.add_myset(set).unwrap();
    let files = ["charm.csv", "myset.csv", "augmentation.csv"];
    let before = files.map(|name| data.read(name));

    // A folder in place of the last file written makes that write fail.
    let clude = data.0.join("save/clude.csv");
    std::fs::remove_file(&clude).unwrap();
    std::fs::create_dir(&clude).unwrap();
    let new = sim.read_charms("見切り,1,,0,0,0,0\n").unwrap();
    assert!(sim.import_charms(new.charms).is_err());
    assert_eq!(files.map(|name| data.read(name)), before);
    assert_eq!(sim.masters.charms[0].skills[0].name, "攻撃");
    assert_eq!(sim.masters.my_sets.len(), 1);
}

#[test]
fn a_save_file_in_another_encoding_is_not_overwritten() {
    let data = Data::new("encoding");
    let path = data.0.join("save/charm.csv");
    let shift_jis = b"\x83X\x83L\x83\x8b\x8cn\x93\x9d1\r\n\x8dU\x8c\x82\r\n";
    std::fs::write(&path, shift_jis).unwrap();
    let error = Simulator::load(&data.0).err().unwrap().to_string();
    assert!(error.contains("UTF-8"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), shift_jis);
}

#[test]
fn a_fixed_level_counts_the_bonus_of_a_furai_set() {
    let data = Data::new("furaifixed");
    let mut sim = data.load();
    let mut wanted = condition(&[("風紋の一致", 4)]);
    let mut focus = Skill::new("集中", 1);
    focus.is_fixed = true;
    wanted.add_skill(focus);
    let (sets, _) = search(&mut sim, wanted, 30);
    assert!(!sets.is_empty());
    for set in &sets {
        assert_eq!(level(&sim, set, "集中"), 1, "{}", set.head.name);
    }
}

#[test]
fn extra_skills_fit_in_the_weapon_alone() {
    let data = Data::new("weapononly");
    let mut sim = data.load();
    let mut head = Equipment::with_kind(EquipKind::Head);
    head.name = "plain".to_string();
    head.maxdef = 100;
    let masters = std::sync::Arc::make_mut(&mut sim.masters);
    masters.heads = vec![head];
    masters.bodys.clear();
    masters.arms.clear();
    masters.waists.clear();
    masters.legs.clear();
    let mut wanted = condition(&[]);
    wanted.weapon_slot1 = 2;
    let JobOutput::Extra(found) = sim.start_extra_search(wanted).wait().unwrap().output else {
        panic!("not an extra search");
    };
    assert!(found.contains(&Skill::new("攻撃", 1)), "{found:?}");
}

// A folder in the place of a file makes writing it fail.
fn block(data: &Data, name: &str) {
    let path = data.0.join("save").join(name);
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir(&path).unwrap();
}

#[test]
fn failed_deletions_change_nothing() {
    let data = Data::new("faileddelete");
    let mut sim = data.load();
    let aug = Augmentation {
        name: "aug-1".to_string(),
        kind: EquipKind::Head,
        base_name: sim.masters.original_heads[0].name.clone(),
        ..Default::default()
    };
    sim.add_augmentation(aug.clone()).unwrap();
    sim.add_exclude(&aug.name).unwrap();
    let ideal = IdealAugmentation {
        name: "ideal-1".to_string(),
        table: 6,
        is_include_lower: true,
        is_enabled: true,
        ..Default::default()
    };
    sim.add_ideal_augmentation(ideal.clone()).unwrap();
    let body = sim.masters.ideal_bodys.iter().find(|e| e.ideal.is_some());
    let set = EquipSet {
        head: sim.masters.get_equip_by_name(&aug.name, false),
        body: body.unwrap().clone(),
        ..Default::default()
    };
    sim.add_myset(set).unwrap();
    let before = ["myset.csv", "clude.csv"].map(|name| data.read(name));

    block(&data, "augmentation.csv");
    assert!(sim.delete_augmentation(&aug).is_err());
    assert!(sim.add_myset(EquipSet::default()).is_err());
    std::fs::remove_dir(data.0.join("save").join("augmentation.csv")).unwrap();
    block(&data, "ideal.csv");
    assert!(sim.delete_ideal_augmentation(&ideal).is_err());

    assert_eq!(
        ["myset.csv", "clude.csv"].map(|name| data.read(name)),
        before
    );
    let masters = &sim.masters;
    assert_eq!((masters.my_sets.len(), masters.cludes.len()), (1, 1));
    assert_eq!((masters.augmentations.len(), masters.ideals.len()), (1, 1));
}

#[test]
fn a_failed_first_save_leaves_no_file() {
    let data = Data::new("firstsave");
    let mut sim = data.load();
    let my_sets = data.0.join("save").join("myset.csv");
    let _ = std::fs::remove_file(&my_sets);
    block(&data, "charm.csv");
    assert!(sim.add_myset(EquipSet::default()).is_err());
    assert!(!my_sets.exists());
}

#[test]
fn files_that_cannot_be_read_are_left_alone() {
    let data = Data::new("badfiles");
    data.load();
    let good = "スキル系統1,スキル値1,スキル系統2,スキル値2,スロット1,スロット2,スロット3\n攻撃,1,,,0,0,0\n";
    let wrong = "攻撃,2,見切り,1,2,1,0\n弱点特効,2,,0,3,1,0\n";
    let path = |name: &str| data.0.join("save").join(name);
    for (charms, my_sets) in [(wrong, ""), (good, wrong)] {
        std::fs::write(path("charm.csv"), charms).unwrap();
        std::fs::write(path("myset.csv"), my_sets).unwrap();
        let error = Simulator::load(&data.0).err().unwrap().to_string();
        assert!(error.contains("列がありません"), "{error}");
        assert_eq!(data.read("charm.csv"), charms);
        assert_eq!(data.read("myset.csv"), my_sets);
    }
}
