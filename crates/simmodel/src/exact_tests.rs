// Checks the searches against the rules written out as plain brute force on small random
// problems. In this build the solver splits its trees after a few steps, which small
// problems would otherwise never reach.
use crate::config::LogicConfig;
use crate::model::*;
use crate::searcher::Searcher;
use crate::simulator::{search_extra_skill, search_generic_skill_pattern};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::Arc;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 33) % n as u64) as i32
    }

    fn chance(&mut self, percent: i32) -> bool {
        self.below(100) < percent
    }
}

const FURAI: &str = "furai";
const MAX_LEVEL: i32 = 5;
const SKILLS: [&str; 4] = ["a", "b", "c", FURAI];

fn logic() -> LogicConfig {
    LogicConfig {
        max_recent_skill_count: 0,
        max_equip_skill_count: 5,
        max_deco_skill_count: 2,
        max_charm_skill_count: 2,
        max_augmentation_skill_count: 5,
        max_augmentation_skill_count_actual: 5,
        max_degree_of_parallelism: 1,
        furai_name: FURAI.to_string(),
        default_my_set_name: String::new(),
    }
}

fn random_equip(rng: &mut Rng, kind: EquipKind, name: String, furai: bool) -> Equipment {
    let mut equip = Equipment::with_kind(kind);
    equip.name = name;
    for slot in [&mut equip.slot1, &mut equip.slot2] {
        *slot = if rng.chance(35) { 1 + rng.below(4) } else { 0 };
    }
    if kind != EquipKind::Charm {
        equip.maxdef = rng.below(4);
        equip.fire = rng.below(5) - 2;
        equip.ice = rng.below(5) - 2;
        equip.sex = [Sex::All, Sex::All, Sex::Male, Sex::Female][rng.below(4) as usize];
    }
    for name in &SKILLS[..3] {
        if rng.chance(30) {
            let mut skill = Skill::new(name, 1 + rng.below(2));
            skill.is_additional = rng.chance(25);
            equip.skills.push(skill);
        }
    }
    if rng.chance(20) {
        let name = SKILLS[rng.below(3) as usize];
        equip.skills.push(Skill::additional(name, -1));
    }
    if furai && kind != EquipKind::Charm && rng.chance(85) {
        equip.skills.push(Skill::new(FURAI, 1));
    }
    equip
}

fn problem(rng: &mut Rng) -> (Masters, SearchCondition) {
    let mut masters = Masters::new();
    let furai = rng.chance(40);
    masters.skills = SKILLS.map(|name| Skill::new(name, MAX_LEVEL)).into();
    for index in 0..rng.below(3) {
        masters.ideals.push(IdealAugmentation {
            name: format!("i{index}"),
            is_one: rng.chance(40),
            is_required: rng.chance(20),
            is_enabled: rng.chance(85),
            ..Default::default()
        });
    }
    let kinds = [
        EquipKind::Head,
        EquipKind::Body,
        EquipKind::Arm,
        EquipKind::Waist,
        EquipKind::Leg,
        EquipKind::Charm,
    ];
    let least = if furai { 1 } else { rng.below(2) };
    let mut plain = kinds.map(|kind| -> Vec<Equipment> {
        let count = least + rng.below(3 - least);
        let equips =
            (0..count).map(|index| random_equip(rng, kind, format!("{kind:?}{index}"), furai));
        equips.collect()
    });
    let mut ideal = plain.clone();
    for list in &mut ideal[..5] {
        for base in list.clone().iter().filter(|_| !masters.ideals.is_empty()) {
            if rng.chance(40) {
                let ideal = &masters.ideals[rng.below(masters.ideals.len() as i32) as usize];
                let mut equip = base.clone();
                equip.name = format!("{}_{}", base.name, ideal.name);
                equip.generic_skills[rng.below(3) as usize] = 1 + rng.below(2);
                equip.base_equipment = Some(Box::new(base.clone()));
                equip.ideal = Some(Box::new(ideal.clone()));
                list.push(equip);
            }
        }
    }
    masters.charms = std::mem::take(&mut plain[5]);
    [
        masters.heads,
        masters.bodys,
        masters.arms,
        masters.waists,
        masters.legs,
    ] = [0, 1, 2, 3, 4].map(|part| std::mem::take(&mut plain[part]));
    let [heads, bodys, arms, waists, legs, _] = ideal;
    masters.ideal_heads = heads;
    masters.ideal_bodys = bodys;
    masters.ideal_arms = arms;
    masters.ideal_waists = waists;
    masters.ideal_legs = legs;
    for index in 0..rng.below(4) {
        let mut deco = Equipment::with_kind(EquipKind::Deco);
        deco.name = format!("deco{index}");
        deco.slot1 = 1 + rng.below(4);
        let first = rng.below(3);
        let level = 1 + rng.below(2);
        deco.skills = vec![Skill::new(SKILLS[first as usize], level)];
        if rng.chance(20) {
            let other = SKILLS[((first + 1) % 3) as usize];
            deco.skills.push(Skill::new(other, 1));
        }
        masters.decos.push(deco);
    }
    for name in &SKILLS[..3] {
        if rng.chance(70) {
            let mut added = Equipment::with_kind(EquipKind::GSkill);
            added.name = format!("{name}(c)");
            added.skills = vec![Skill::new(name, 1)];
            added.generic_skills[rng.below(3) as usize] = 1;
            masters.generic_skills.push(added);
        }
    }
    for _ in 0..rng.below(3) {
        let kind = ["Head", "Body", "Arm", "Waist", "Leg", "Charm", "deco"];
        let kind = kind[rng.below(7) as usize];
        masters.cludes.push(Clude {
            name: format!("{kind}{}", rng.below(2)),
            kind: if kind != "deco" && rng.chance(50) {
                CludeKind::Include
            } else {
                CludeKind::Exclude
            },
        });
    }
    let mut names = HashSet::new();
    masters
        .cludes
        .retain(|clude| names.insert(clude.name.clone()));

    let mut condition = SearchCondition {
        sex: if rng.chance(50) {
            Sex::Male
        } else {
            Sex::Female
        },
        weapon_slot1: rng.below(3),
        include_ideal_augmentation: rng.chance(60),
        prioritize_no_ideal: rng.chance(30),
        def: rng.chance(30).then(|| rng.below(9)),
        fire: rng.chance(30).then(|| rng.below(6) - 3),
        ice: rng.chance(20).then(|| rng.below(6) - 3),
        ..Default::default()
    };
    for name in &SKILLS[..3] {
        if rng.chance(55) {
            let mut skill = Skill::new(name, rng.below(6));
            skill.is_fixed = rng.chance(25);
            condition.skills.push(skill);
        }
    }
    (masters, condition)
}

fn level(equips: &[&Equipment], name: &str) -> i32 {
    let skills = equips.iter().flat_map(|equip| &equip.skills);
    skills.filter(|s| s.name == name).map(|s| s.level).sum()
}

fn slots_hold(sizes: &[i32], decos: &[&Equipment]) -> bool {
    (1..=4).all(|size| {
        let holes = sizes.iter().filter(|s| **s >= size).count();
        holes >= decos.iter().filter(|deco| deco.slot1 >= size).count()
    })
}

// Tries every armor for every added skill.
fn splits(added: &[&Equipment], armors: &mut [(Equipment, Vec<Equipment>)]) -> bool {
    let Some((first, rest)) = added.split_first() else {
        return armors.iter().all(|(armor, own)| {
            let mut names: HashSet<&str> = HashSet::new();
            for equip in own.iter().chain([armor]) {
                let held = |s: &&Skill| level(&[equip], &s.name) > 0;
                names.extend(equip.skills.iter().filter(held).map(|s| s.name.as_str()));
            }
            let costs = (0..5).all(|cost| {
                let needs = own.iter().filter(|e| e.generic_skills[cost..].contains(&1));
                needs.count() as i32 <= armor.generic_skills[cost..].iter().sum::<i32>()
            });
            costs && names.len() <= 5
        });
    };
    (0..armors.len()).any(|index| {
        armors[index].1.push((*first).clone());
        let found = splits(rest, armors);
        armors[index].1.pop();
        found
    })
}

fn is_answer(
    masters: &Masters,
    condition: &SearchCondition,
    pieces: &[&Equipment],
    decos: &[&Equipment],
    added: &[&Equipment],
) -> bool {
    let all: Vec<&Equipment> = [pieces, decos, added].concat();
    let armors = || pieces.iter().filter(|e| e.kind != EquipKind::Charm);
    let bonus = match level(pieces, FURAI) {
        ..4 => 0,
        4 => 1,
        _ => 2,
    };
    let skills = condition.skills.iter().all(|skill| {
        let own = armors().any(|armor| {
            let mut skills = armor.skills.iter();
            skills.any(|s| s.name == skill.name && !s.is_additional)
        });
        let most = if own && skill.name != FURAI { bonus } else { 0 };
        let level = level(&all, &skill.name) + most;
        if skill.is_fixed {
            level.min(MAX_LEVEL) == skill.level
        } else {
            level >= skill.level
        }
    });
    let sum = |value: fn(&Equipment) -> i32| pieces.iter().map(|e| value(e)).sum::<i32>();
    let meets = |need: Option<i32>, sum: i32| need.is_none_or(|need| sum >= need);
    let mut sizes = vec![condition.weapon_slot1];
    sizes.extend(pieces.iter().flat_map(|e| [e.slot1, e.slot2, e.slot3]));
    let ideals = !condition.include_ideal_augmentation
        || masters.ideals.iter().filter(|i| i.is_enabled).all(|ideal| {
            let uses = |e: &&&Equipment| matches!(&e.ideal, Some(i) if i.name == ideal.name);
            let count = pieces.iter().filter(uses).count();
            (!ideal.is_required || count > 0) && (!ideal.is_one || count < 2)
        });
    skills
        && meets(condition.def, sum(|e| e.maxdef))
        && meets(condition.fire, sum(|e| e.fire))
        && meets(condition.ice, sum(|e| e.ice))
        && ideals
        && slots_hold(&sizes, decos)
        && (added.is_empty()
            || splits(
                added,
                &mut armors()
                    .map(|armor| ((*armor).clone(), Vec::new()))
                    .collect::<Vec<_>>(),
            ))
}

fn score(condition: &SearchCondition, equips: &[&Equipment]) -> i64 {
    let mut score = 0;
    for equip in equips {
        let slots = [equip.slot1, equip.slot2, equip.slot3];
        let slots: i32 = slots.iter().map(|s| s.signum() * 80 + s).sum();
        score += match equip.kind {
            EquipKind::Deco => -slots as i64,
            _ => slots as i64,
        };
        score += equip.maxdef as i64 * 160_000;
        if condition.prioritize_no_ideal && equip.ideal.is_some() {
            score -= 16_000_000;
        }
        if equip.kind == EquipKind::GSkill {
            let cost = equip.generic_skills.iter().position(|c| *c == 1).unwrap();
            score -= (cost as i64 + 1) * 4800;
        }
    }
    score
}

// The best score of these pieces with any decos and added skills.
fn best(masters: &Masters, condition: &SearchCondition, pieces: &[&Equipment]) -> Option<i64> {
    let excluded = |equip: &&Equipment| {
        let mut cludes = masters.cludes.iter();
        !cludes.any(|c| c.kind == CludeKind::Exclude && c.name == equip.name)
    };
    let decos: Vec<&Equipment> = masters.decos.iter().filter(excluded).collect();
    let added = masters.generic_skills.iter();
    let added: Vec<&Equipment> = added
        .filter(|_| condition.include_ideal_augmentation)
        .collect();
    let mut sizes = vec![condition.weapon_slot1];
    sizes.extend(pieces.iter().flat_map(|e| [e.slot1, e.slot2, e.slot3]));
    let room: i32 = pieces.iter().flat_map(|e| e.generic_skills).sum();

    fn choices<'a>(
        from: &[&'a Equipment],
        fits: &dyn Fn(&[&Equipment]) -> bool,
        picked: &mut Vec<&'a Equipment>,
        all: &mut Vec<Vec<&'a Equipment>>,
    ) {
        all.push(picked.clone());
        for (index, equip) in from.iter().enumerate() {
            picked.push(equip);
            if fits(picked) {
                choices(&from[index..], fits, picked, all);
            }
            picked.pop();
        }
    }
    let (mut deco_sets, mut added_sets) = (Vec::new(), Vec::new());
    let hold = |decos: &[&Equipment]| slots_hold(&sizes, decos);
    choices(&decos, &hold, &mut Vec::new(), &mut deco_sets);
    let few = |added: &[&Equipment]| added.len() as i32 <= room;
    choices(&added, &few, &mut Vec::new(), &mut added_sets);
    let mut best = None;
    for decos in &deco_sets {
        for added in &added_sets {
            let score = score(condition, &[pieces, decos, added].concat());
            if best < Some(score) && is_answer(masters, condition, pieces, decos, added) {
                best = Some(score);
            }
        }
    }
    best
}

// Every set of pieces that has an answer, with its best score.
fn all_answers(masters: &Masters, condition: &SearchCondition) -> Vec<(Vec<String>, i64)> {
    let lists = masters.part_lists(condition.include_ideal_augmentation);
    let mut sets: Vec<Vec<&Equipment>> = vec![Vec::new()];
    for list in lists {
        let target = |equip: &Equipment| match (&equip.ideal, &equip.base_equipment) {
            (Some(_), Some(base)) => base.name.clone(),
            _ => equip.name.clone(),
        };
        let kind_of = |name: &str| {
            masters
                .cludes
                .iter()
                .find(|c| c.name == name)
                .map(|c| c.kind)
        };
        let included: HashSet<String> = list
            .iter()
            .map(target)
            .filter(|name| kind_of(name) == Some(CludeKind::Include))
            .collect();
        let usable = |equip: &&Equipment| {
            let clude = kind_of(&target(equip));
            let ideal = equip.ideal.as_ref().is_none_or(|ideal| ideal.is_enabled);
            let include = included.is_empty() || clude == Some(CludeKind::Include);
            ideal
                && include
                && included.len() < 2
                && clude != Some(CludeKind::Exclude)
                && (equip.sex == Sex::All || equip.sex == condition.sex)
        };
        let usable: Vec<&Equipment> = list.iter().filter(usable).collect();
        let mut next = if included.is_empty() {
            sets.clone()
        } else {
            Vec::new()
        };
        for set in &sets {
            next.extend(usable.iter().map(|equip| [&set[..], &[*equip]].concat()));
        }
        sets = next;
    }
    sets.retain(|set| !set.is_empty());
    let answers = sets.iter().filter_map(|set| {
        let names = set.iter().map(|equip| equip.name.clone()).collect();
        Some((names, best(masters, condition, set)?))
    });
    answers.collect()
}

fn names(set: &EquipSet) -> Vec<String> {
    let equips = set.existing_equips_without_decos();
    equips.iter().map(|equip| equip.name.clone()).collect()
}

fn check_set(masters: &Masters, condition: &SearchCondition, set: &EquipSet) -> i64 {
    let pieces = set.existing_equips_without_decos();
    let decos: Vec<&Equipment> = set.decos.iter().collect();
    let added: Vec<&Equipment> = set.generic_skills.iter().collect();
    assert!(is_answer(masters, condition, &pieces, &decos, &added));
    score(condition, &[pieces, decos, added].concat())
}

#[test]
fn searches_match_brute_force() {
    let mut rng = Rng(88172645463325252);
    let (mut found, mut boosted, mut with_added) = (0, 0, 0);
    for round in 0..800 {
        let (masters, condition) = problem(&mut rng);
        let masters = Arc::new(masters);
        let answers = all_answers(&masters, &condition);
        let go = AtomicBool::new(false);

        // The best one comes first.
        let mut searcher = Searcher::new(masters.clone(), &logic(), condition.clone());
        searcher.exec_search(1, &go);
        let most = answers.iter().map(|(_, score)| *score).max();
        let first = searcher.result_sets.first();
        let first = first.map(|set| check_set(&masters, &condition, set));
        assert_eq!(first, most, "round {round}: {condition:?}");

        // In the end every set is there that does not contain another one.
        let mut last = i64::MAX;
        while !searcher.exec_search(1, &go) {
            if let Some(set) = searcher.result_sets.last() {
                let score = check_set(&masters, &condition, set);
                assert!(score <= last, "round {round}: order");
                last = score;
            }
        }
        let holds = |a: &[String], b: &[String]| b.iter().all(|name| a.contains(name));
        let mut expected: Vec<&(Vec<String>, i64)> = answers
            .iter()
            .filter(|(set, _)| !answers.iter().any(|(b, _)| b != set && holds(set, b)))
            .collect();
        expected.sort();
        let results = searcher.result_sets.iter();
        let mut results: Vec<(Vec<String>, i64)> = results
            .map(|set| (names(set), check_set(&masters, &condition, set)))
            .collect();
        results.sort();
        assert!(
            results.iter().eq(expected.iter().copied()),
            "round {round}: {condition:?}\n{results:?}\n{expected:?}"
        );
        found += !results.is_empty() as i32;
        with_added += searcher
            .result_sets
            .iter()
            .any(|s| !s.generic_skills.is_empty()) as i32;
        boosted += searcher.result_sets.iter().any(|set| {
            let pieces = set.existing_equips_without_decos();
            level(&pieces, FURAI) >= 4
        }) as i32;
    }
    // The problems have to reach every rule.
    assert!(found > 150, "{found}");
    assert!(boosted > 15, "{boosted}");
    assert!(with_added > 30, "{with_added}");
}

#[test]
fn extra_skills_match_brute_force() {
    let mut rng = Rng(362436069362436069);
    for round in 0..120 {
        let (masters, condition) = problem(&mut rng);
        let masters = Arc::new(masters);
        let mut expected = Vec::new();
        for skill in &masters.skills {
            for level in 1..=skill.level {
                let mut more = condition.clone();
                if more.add_skill(Skill::new(&skill.name, level))
                    && !all_answers(&masters, &more).is_empty()
                {
                    expected.push(Skill::new(&skill.name, level));
                }
            }
        }
        let go = AtomicBool::new(false);
        let count = AtomicUsize::new(0);
        let found = search_extra_skill(&masters, &logic(), &condition, &go, &count);
        assert_eq!(found, expected, "round {round}: {condition:?}");
    }
}

#[test]
fn patterns_keep_the_equipment_and_the_condition() {
    let mut rng = Rng(521288629521288629);
    let mut patterns = 0;
    for _ in 0..300 {
        let (masters, mut condition) = problem(&mut rng);
        condition.include_ideal_augmentation = true;
        let masters = Arc::new(masters);
        let go = AtomicBool::new(false);
        let mut searcher = Searcher::new(masters.clone(), &logic(), condition.clone());
        searcher.exec_search(1, &go);
        let Some(set) = searcher.result_sets.pop() else {
            continue;
        };
        for found in search_generic_skill_pattern(&masters, &logic(), &condition, &set, &go) {
            assert_eq!(names(&found), names(&set));
            check_set(&masters, &condition, &found);
            patterns += 1;
        }
    }
    assert!(patterns > 30, "{patterns}");
}
