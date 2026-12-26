// Turns a search condition into models for the solver, and its answers into sets.
use crate::config::LogicConfig;
use crate::model::*;
use crate::solver::{Answer, Check, Filler, Item, Model, Part, Solver, PARTS};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;

const SIZES: usize = 4;
const COSTS: usize = 5;
const CHARM: usize = 5;
// Six parts and the weapon with three slots each.
const MAX_SLOTS: i32 = 21;
// Numbers typed in or read from files are cut to this. It is far beyond any total in
// the game, and keeps the solver's sums inside its integers.
const MAX_VALUE: i32 = 10_000;
// The same for skill levels, which have many more rows.
const MAX_LEVEL: i32 = 100;
// An armor shows at most this many skills.
const MAX_ARMOR_SKILLS: usize = 5;
// Stands for the levels a full set bonus adds.
const BONUS: usize = usize::MAX;

pub struct Searcher {
    pub condition: SearchCondition,
    pub result_sets: Vec<EquipSet>,
    masters: Arc<Masters>,
    solver: Solver,
}

impl Searcher {
    pub fn new(masters: Arc<Masters>, logic: &LogicConfig, condition: SearchCondition) -> Searcher {
        let range = Range::new(&masters, &condition);
        let models = range.models(&condition, &logic.furai_name, false);
        Searcher {
            solver: Solver::new(models, false, check_for(&masters, &condition)),
            condition,
            result_sets: Vec::new(),
            masters,
        }
    }

    // Adds up to `limit` results and tells whether every result was found.
    pub fn exec_search(&mut self, limit: i32, cancel: &AtomicBool) -> bool {
        if limit <= 0 {
            return false;
        }
        let target = self.result_sets.len() + limit as usize;
        while self.result_sets.len() < target {
            let Some(answer) = self.solver.next(|| cancel.load(Ordering::Relaxed)) else {
                return self.solver.is_done();
            };
            let set = make_set(&self.masters, &self.condition, &answer);
            if !self.condition.exclude_abstract || !self.is_abstract_set(&set) {
                self.remove_duplicate_set(&set);
                self.result_sets.push(set);
            }
        }
        false
    }

    // True if an earlier result is the same set without the ideal augmentation.
    fn is_abstract_set(&self, new_set: &EquipSet) -> bool {
        self.result_sets.iter().any(|set| {
            let mut pieces = new_set.pieces().into_iter().zip(set.pieces());
            pieces.all(|(new, old)| self.is_abstract_equip(new, old))
        })
    }

    fn is_abstract_equip(&self, new_equip: &Equipment, old_equip: &Equipment) -> bool {
        if new_equip.name == old_equip.name {
            return true;
        }
        if new_equip.ideal.is_none() || old_equip.ideal.is_some() {
            return false;
        }
        let base = |equip: &Equipment| equip.base_equipment.as_ref().map(|b| b.name.clone());
        let old_base = base(old_equip).unwrap_or_else(|| old_equip.name.clone());
        let slots = |equip: &Equipment| [equip.slot1, equip.slot2, equip.slot3];
        if base(new_equip) != Some(old_base) || slots(new_equip) != slots(old_equip) {
            return false;
        }
        // The free skills of the new one have to make up for what the old one has more.
        let mut missing: BTreeMap<&str, i32> = BTreeMap::new();
        for (equip, sign) in [(old_equip, 1), (new_equip, -1)] {
            for skill in &equip.skills {
                *missing.entry(&skill.name).or_default() += sign * skill.level;
            }
        }
        let mut req = [0i32; 5];
        for (name, level) in missing.into_iter().filter(|(_, level)| *level > 0) {
            let Some(cost) = self.masters.skill_cost(name) else {
                return false;
            };
            for (req, cost) in req.iter_mut().zip(cost) {
                *req += cost * level;
            }
        }
        covers_cost(&new_equip.generic_skills, &req)
    }

    // A set with an empty part stands for every set that only adds something there.
    fn remove_duplicate_set(&mut self, new_set: &EquipSet) {
        if new_set.existing_equips_without_decos().len() == PARTS {
            return;
        }
        self.result_sets.retain(|set| {
            let mut pieces = new_set.pieces().into_iter().zip(set.pieces());
            !pieces.all(|(new, old)| new.name.trim().is_empty() || new.name == old.name)
        });
    }
}

fn make_set(masters: &Masters, condition: &SearchCondition, answer: &Answer) -> EquipSet {
    let lists = masters.part_lists(condition.include_ideal_augmentation);
    let mut set = EquipSet {
        weapon_slot1: condition.weapon_slot1,
        weapon_slot2: condition.weapon_slot2,
        weapon_slot3: condition.weapon_slot3,
        ..Default::default()
    };
    for (part, id) in &answer.items {
        *set.pieces_mut()[*part] = lists[*part][*id].clone();
    }
    let mut fillers = answer.fillers.clone();
    fillers.sort_unstable();
    for (id, count) in fillers {
        let equip = filler_equip(masters, id);
        let list = match equip.map(|equip| equip.kind) {
            Some(EquipKind::Deco) => &mut set.decos,
            Some(_) => &mut set.generic_skills,
            None => continue,
        };
        list.extend((0..count).filter_map(|_| equip.cloned()));
    }
    set.sort_decos();
    set.sort_gskills();
    set
}

// Decos come first, then added skills.
fn filler_equip(masters: &Masters, id: usize) -> Option<&Equipment> {
    let decos = masters.decos.len();
    match id.checked_sub(decos) {
        None => masters.decos.get(id),
        Some(id) => masters.generic_skills.get(id),
    }
}

// The rows only count the total cost of added skills. They also have to be split over
// the armors, each with its own cost and room for skills.
fn check_for(masters: &Arc<Masters>, condition: &SearchCondition) -> Option<Check> {
    let masters = masters.clone();
    condition.include_ideal_augmentation.then(|| {
        Box::new(move |items: &[(usize, usize)], fillers: &[(usize, i32)]| {
            let mut added: Vec<&Equipment> = Vec::new();
            for (id, count) in fillers.iter().filter(|(id, _)| *id != BONUS) {
                let equip = filler_equip(&masters, *id);
                let equip = equip.filter(|equip| equip.kind == EquipKind::GSkill);
                added.extend((0..*count).filter_map(|_| equip));
            }
            if added.is_empty() {
                return true;
            }
            let lists = masters.part_lists(true);
            let armors: Vec<&Equipment> = items
                .iter()
                .filter(|(part, _)| *part != CHARM)
                .map(|(part, id)| &lists[*part][*id])
                .collect();
            can_split(&added, &armors)
        }) as Check
    })
}

fn can_split(added: &[&Equipment], armors: &[&Equipment]) -> bool {
    if added.is_empty() {
        return true;
    }
    let mut names: Vec<Vec<&str>> = Vec::new();
    for armor in armors {
        let mut list: Vec<&str> = Vec::new();
        // A skill that an augmentation took away leaves its place free.
        let held = |skill: &&Skill| level_of(armor, &skill.name) > 0;
        for skill in armor.skills.iter().filter(held) {
            if !list.contains(&skill.name.as_str()) {
                list.push(&skill.name);
            }
        }
        if list.len() > MAX_ARMOR_SKILLS {
            return false;
        }
        names.push(list);
    }
    split(
        added,
        armors,
        &mut vec![[0; COSTS]; armors.len()],
        &mut names,
    )
}

fn split<'a>(
    added: &[&'a Equipment],
    armors: &[&'a Equipment],
    used: &mut [[i32; COSTS]],
    names: &mut [Vec<&'a str>],
) -> bool {
    let Some((first, rest)) = added.split_first() else {
        return true;
    };
    for index in 0..armors.len() {
        let before = (used[index], names[index].len());
        for (used, cost) in used[index].iter_mut().zip(first.generic_skills) {
            *used += cost;
        }
        for skill in &first.skills {
            if !names[index].contains(&skill.name.as_str()) {
                names[index].push(&skill.name);
            }
        }
        let fits = names[index].len() <= MAX_ARMOR_SKILLS
            && covers_cost(&armors[index].generic_skills, &used[index]);
        let found = fits && split(rest, armors, used, names);
        used[index] = before.0;
        names[index].truncate(before.1);
        if found {
            return true;
        }
    }
    false
}

// The equipment a search may use, by its index in the masters.
struct Range<'a> {
    masters: &'a Masters,
    lists: [&'a [Equipment]; PARTS],
    parts: [Vec<usize>; PARTS],
    // Parts with an included equipment.
    forced: [bool; PARTS],
    excluded: HashSet<&'a str>,
}

impl<'a> Range<'a> {
    fn new(masters: &'a Masters, condition: &SearchCondition) -> Range<'a> {
        let named = |kind| {
            let cludes = masters.cludes.iter().filter(move |c| c.kind == kind);
            cludes.map(|c| c.name.as_str()).collect::<HashSet<_>>()
        };
        let excluded = named(CludeKind::Exclude);
        let included = named(CludeKind::Include);
        let lists = masters.part_lists(condition.include_ideal_augmentation);
        let mut forced = [false; PARTS];
        let parts = std::array::from_fn(|part| {
            let list = lists[part].iter().enumerate();
            // The name its cludes go by: an ideal augmentation follows its base.
            let target = |equip: &'a Equipment| match (&equip.ideal, &equip.base_equipment) {
                (Some(_), Some(base)) => base.name.as_str(),
                _ => equip.name.as_str(),
            };
            let wanted: HashSet<&str> = if included.is_empty() {
                HashSet::new()
            } else {
                let names = lists[part].iter().map(target);
                names.filter(|name| included.contains(name)).collect()
            };
            forced[part] = !wanted.is_empty();
            let usable = |equip: &'a Equipment| {
                let name = target(equip);
                !name.is_empty()
                    && !excluded.contains(name)
                    && (equip.sex == Sex::All || equip.sex == condition.sex)
                    && equip.ideal.as_ref().is_none_or(|ideal| ideal.is_enabled)
                    // Two included ones cannot both be worn.
                    && (wanted.is_empty() || wanted.len() == 1 && wanted.contains(name))
            };
            list.filter(|(_, equip)| usable(equip))
                .map(|(id, _)| id)
                .collect()
        });
        Range {
            masters,
            lists,
            parts,
            forced,
            excluded,
        }
    }

    fn models(&self, condition: &SearchCondition, furai: &str, any: bool) -> Vec<Model> {
        self.models_of(&self.parts, condition, furai, any)
    }

    fn models_of(
        &self,
        parts: &[Vec<usize>; PARTS],
        condition: &SearchCondition,
        furai: &str,
        any: bool,
    ) -> Vec<Model> {
        let layouts = self.layouts(parts, condition, furai, any);
        let models = layouts.iter().map(|layout| layout.model(self, parts));
        models.collect()
    }

    // One layout without the bonus of a furai set, and one for each strength of it.
    fn layouts<'b>(
        &'b self,
        parts: &[Vec<usize>; PARTS],
        condition: &'b SearchCondition,
        furai: &'b str,
        any: bool,
    ) -> Vec<Layout<'b>> {
        let furai_level = |part: usize| {
            let equips = parts[part].iter().map(|id| &self.lists[part][*id]);
            equips.map(|equip| level_of(equip, furai)).max()
        };
        let most: i32 = (0..PARTS).map(|p| furai_level(p).unwrap_or(0).max(0)).sum();
        let mut layouts = Vec::new();
        for bonus in 0..=2 {
            if bonus > 0 && most < furai_need(bonus) {
                break;
            }
            let mut layout = Layout::new(condition, self.masters, furai, bonus, any);
            layout.exact &= most >= furai_need(1);
            if bonus > 0 && layout.boosted.is_empty() {
                break;
            }
            layouts.push(layout);
        }
        layouts
    }
}

// Levels of the set skill for a bonus of one or two levels.
fn furai_need(bonus: i32) -> i32 {
    3 + bonus
}

// How a condition maps to solver rows: skills, then upper limits, then stats, then the
// resources: slots by size, costs of added skills, and the boosted skills.
struct Layout<'a> {
    condition: &'a SearchCondition,
    ideals: Vec<&'a IdealAugmentation>,
    furai: &'a str,
    bonus: i32,
    // Skills the bonus can raise.
    boosted: Vec<usize>,
    // Skills with an upper limit.
    limits: Vec<usize>,
    // Whether the bonus can break an upper limit, so that its strength has to be exact.
    exact: bool,
    any: bool,
}

impl<'a> Layout<'a> {
    fn new(
        condition: &'a SearchCondition,
        masters: &'a Masters,
        furai: &'a str,
        bonus: i32,
        any: bool,
    ) -> Layout<'a> {
        let skills = || condition.skills.iter().enumerate();
        let boosted = skills().filter(|(_, skill)| bonus > 0 && skill.name != furai);
        // More than the highest level counts as the highest.
        let limited =
            |skill: &Skill| skill.is_fixed && skill.level < masters.skill_max_level(&skill.name);
        let limits = skills().filter(|(_, skill)| limited(skill));
        let ideals = masters.ideals.iter();
        Layout {
            boosted: boosted.map(|(row, _)| row).collect(),
            limits: limits.map(|(row, _)| row).collect(),
            exact: skills().any(|(_, skill)| limited(skill) && skill.name != furai),
            ideals: ideals
                .filter(|ideal| condition.include_ideal_augmentation && ideal.is_enabled)
                .filter(|ideal| ideal.is_one || ideal.is_required)
                .collect(),
            condition,
            furai,
            bonus,
            any,
        }
    }

    fn has_costs(&self) -> bool {
        self.condition.include_ideal_augmentation
    }

    // Rows of the boosted skills with an upper limit, by their place in `boosted`.
    fn boosted_limits(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let boosted = self.boosted.iter().copied().enumerate();
        boosted.filter(|(_, skill)| self.limits.contains(skill))
    }

    fn stats(&self) -> [Option<i32>; 6] {
        let c = self.condition;
        [c.def, c.fire, c.water, c.thunder, c.ice, c.dragon]
    }

    fn model(&self, range: &Range, parts: &[Vec<usize>; PARTS]) -> Model {
        let levels = self.condition.skills.iter();
        let mut need: Vec<i32> = levels.map(|skill| cut_level(skill.level)).collect();
        if self.bonus > 0 {
            need.push(furai_need(self.bonus));
        }
        let skills = need.len();
        // An upper limit is the lower limit of the negated level.
        need.extend(
            self.limits
                .iter()
                .map(|row| -cut_level(self.condition.skills[*row].level)),
        );
        let filled = need.len();
        need.extend(self.stats().iter().flatten());
        for ideal in &self.ideals {
            need.push(if ideal.is_required { 1 } else { 0 });
            need.push(if ideal.is_one { -1 } else { -MAX_VALUE });
        }
        if self.has_costs() {
            // Room for skills. Never a need, but an armor with less of it is no
            // substitute for one with more.
            need.push(-MAX_VALUE);
        }
        if self.exact {
            need.push(match self.bonus {
                0 | 1 => -furai_need(self.bonus),
                _ => -MAX_VALUE,
            });
        }
        // The bonus on these can also do harm, so it takes part in the comparison of armor.
        need.extend(self.boosted_limits().map(|_| -MAX_VALUE));
        for need in &mut need {
            *need = cut(*need);
        }
        let c = self.condition;
        let mut spare = slot_rows([c.weapon_slot1, c.weapon_slot2, c.weapon_slot3]).to_vec();
        if self.has_costs() {
            spare.extend([0; COSTS]);
        }
        let single = spare.len();
        spare.extend(self.boosted.iter().map(|_| 0));
        let items: [Vec<Item>; PARTS] = std::array::from_fn(|part| {
            let items = parts[part].iter();
            let items = items.map(|id| self.item(part, *id, &range.lists[part][*id]));
            items.collect()
        });
        // Armor can lower a skill, and then more than the need has to be filled.
        let missing = need[..skills].iter().enumerate().map(|(row, need)| {
            let lowest = items.iter().map(|items| {
                let values = items.iter().map(|item| item.row[row]);
                values.min().unwrap_or(0).min(0)
            });
            need - lowest.sum::<i32>()
        });
        let missing: Vec<i32> = missing.collect();
        Model {
            parts: items.map(|items| Arc::new(Part::new(items))),
            forced: range.forced,
            fillers: self.fillers(range, &missing, single),
            imposed: self
                .boosted_limits()
                .map(|(index, skill)| self.bonus_filler(index, skill, skills, single))
                .collect(),
            need,
            skills,
            filled,
            spare,
            single,
        }
    }

    fn item(&self, part: usize, id: usize, equip: &Equipment) -> Item {
        let mut row = self.levels(equip);
        let values = [
            equip.maxdef,
            equip.fire,
            equip.water,
            equip.thunder,
            equip.ice,
            equip.dragon,
        ];
        let stats = self.stats().into_iter().zip(values);
        row.extend(stats.filter_map(|(stat, value)| stat.map(|_| cut(value))));
        for ideal in &self.ideals {
            let same = matches!(&equip.ideal, Some(own) if own.name == ideal.name);
            row.extend([same as i32, -(same as i32)]);
        }
        if self.has_costs() {
            let skills = equip.merged_skills();
            row.push(-(skills.iter().filter(|skill| skill.level > 0).count() as i32));
        }
        if self.exact {
            row.push(-level_of(equip, self.furai));
        }
        let boosted = |skill: usize| {
            let name = &self.condition.skills[skill].name;
            let mut own = equip.skills.iter().filter(|skill| !skill.is_additional);
            (part != CHARM && own.any(|skill| skill.name == *name)) as i32
        };
        row.extend(self.boosted_limits().map(|(_, skill)| -boosted(skill)));
        let slots = slot_rows([equip.slot1, equip.slot2, equip.slot3]);
        let costs = cost_rows(&equip.generic_skills);
        row.extend(slots);
        if self.has_costs() {
            row.extend(costs);
        }
        row.extend(self.boosted.iter().map(|skill| boosted(*skill)));
        let units = || slots.iter().chain(&costs).map(|v| *v as i64).sum();
        Item {
            id,
            score: if self.any {
                units()
            } else {
                score(self.condition.prioritize_no_ideal, equip)
            },
            row,
        }
    }

    fn levels(&self, equip: &Equipment) -> Vec<i32> {
        // Room for the rows that follow, to save growing.
        let mut row = Vec::with_capacity(32);
        row.resize(self.condition.skills.len() + (self.bonus > 0) as usize, 0);
        for own in &equip.skills {
            let skills = self.condition.skills.iter();
            for (row, _) in row
                .iter_mut()
                .zip(skills)
                .filter(|(_, s)| s.name == own.name)
            {
                *row += cut_level(own.level);
            }
            if self.bonus > 0 && own.name == self.furai {
                *row.last_mut().unwrap() += cut_level(own.level);
            }
        }
        for skill in &self.limits {
            row.push(-row[*skill]);
        }
        row
    }

    fn fillers(&self, range: &Range, need: &[i32], single: usize) -> Vec<Filler> {
        let masters = range.masters;
        let added = masters.generic_skills.iter().filter(|_| self.has_costs());
        let mut fillers = Vec::new();
        for (id, equip) in masters.decos.iter().chain(added).enumerate() {
            if range.excluded.contains(equip.name.as_str()) {
                continue;
            }
            let row = self.levels(equip);
            let useful = need.iter().zip(&row).filter(|(_, level)| **level > 0);
            let count = useful.map(|(need, level)| (need + level - 1) / level).max();
            let count = count.unwrap_or(0).min(MAX_SLOTS);
            if count <= 0 {
                continue;
            }
            let mut takes = Vec::new();
            let cost = if equip.kind == EquipKind::Deco {
                takes.extend(slot_rows([equip.slot1, 0, 0]));
                takes.resize(single, 0);
                -score(false, equip)
            } else {
                takes.extend([0; SIZES]);
                takes.extend(cost_rows(&equip.generic_skills));
                -score(false, equip)
            };
            let units = takes.iter().map(|v| *v as i64).sum();
            takes.resize(single + self.boosted.len(), 0);
            fillers.push(Filler {
                id,
                count,
                cost: if self.any { units } else { cost },
                row,
                takes,
                checked: equip.kind == EquipKind::GSkill,
            });
        }
        for (index, skill) in self.boosted.iter().enumerate() {
            fillers.push(self.bonus_filler(index, *skill, need.len(), single));
        }
        fillers
    }

    // What the bonus does to the boosted skill at `index`. `skills` is the number of rows
    // before the upper limits.
    fn bonus_filler(&self, index: usize, skill: usize, skills: usize, single: usize) -> Filler {
        let mut row = vec![0; skills];
        row[skill] = self.bonus;
        let limits = self.limits.iter();
        row.extend(limits.map(|limit| if *limit == skill { -self.bonus } else { 0 }));
        let mut takes = vec![0; single + self.boosted.len()];
        takes[single + index] = 1;
        Filler {
            id: BONUS,
            count: 1,
            cost: 0,
            row,
            takes,
            checked: false,
        }
    }
}

fn level_of(equip: &Equipment, name: &str) -> i32 {
    let skills = equip.skills.iter().filter(|skill| skill.name == name);
    skills.map(|skill| cut_level(skill.level)).sum()
}

fn cut_level(level: i32) -> i32 {
    level.clamp(-MAX_LEVEL, MAX_LEVEL)
}

fn cut(value: i32) -> i32 {
    value.clamp(-MAX_VALUE, MAX_VALUE)
}

// For each size, how many slots are at least that big.
fn slot_rows(slots: [i32; 3]) -> [i32; SIZES] {
    std::array::from_fn(|size| slots.iter().filter(|slot| **slot > size as i32).count() as i32)
}

// For each cost, how many added skills may cost at least that much.
fn cost_rows(generic: &[i32; COSTS]) -> [i32; COSTS] {
    std::array::from_fn(|cost| generic[cost..].iter().map(|count| cut(*count)).sum())
}

// The order of the results. The factors put defense first, then cheap added skills,
// then many slots, then big ones.
fn score(prefer_real: bool, equip: &Equipment) -> i64 {
    let slots = if equip.kind == EquipKind::Deco {
        [-equip.slot1, 0, 0]
    } else {
        [equip.slot1, equip.slot2, equip.slot3]
    };
    let mut score = cut(equip.maxdef) as i64;
    if prefer_real && equip.ideal.is_some() {
        score -= 100;
    }
    score *= 100;
    if equip.kind == EquipKind::GSkill {
        for (index, count) in equip.generic_skills.iter().enumerate() {
            score -= cut(*count) as i64 * (index as i64 + 1) * 3;
        }
    }
    score *= 20;
    score += slots.iter().map(|slot| slot.signum() as i64).sum::<i64>();
    score * 80 + slots.iter().map(|slot| *slot as i64).sum::<i64>()
}

// Finds how far one more skill can be raised on top of a condition. Only items that no
// other item beats for the condition, and items with the skill, matter.
pub(crate) struct SkillProbe<'a> {
    masters: &'a Arc<Masters>,
    condition: SearchCondition,
    furai: &'a str,
    range: Range<'a>,
    front: [Vec<usize>; PARTS],
    with_skill: HashMap<&'a str, Vec<(usize, usize)>>,
    // By skill of the masters, the highest level seen in an answer.
    seen: Vec<AtomicI32>,
}

impl<'a> SkillProbe<'a> {
    pub fn new(
        masters: &'a Arc<Masters>,
        logic: &'a LogicConfig,
        condition: &SearchCondition,
    ) -> SkillProbe<'a> {
        let furai = logic.furai_name.as_str();
        let range = Range::new(masters, condition);
        let mut front = [const { Vec::new() }; PARTS];
        // An armor that lowers a skill is no substitute when that skill is probed.
        let mut lowered: Vec<&str> = Vec::new();
        for (part, ids) in range.parts.iter().enumerate() {
            for skill in ids.iter().flat_map(|id| &range.lists[part][*id].skills) {
                if skill.level < 0 && !lowered.contains(&skill.name.as_str()) {
                    lowered.push(&skill.name);
                }
            }
        }
        // The last layout has the most rows, so its front holds those of the others.
        let layout = range.layouts(&range.parts, condition, furai, true).pop();
        if let Some(layout) = layout {
            front = std::array::from_fn(|part| {
                let items = range.parts[part].iter().map(|id| {
                    let equip = &range.lists[part][*id];
                    let mut item = layout.item(part, *id, equip);
                    let lowered = lowered.iter().map(|name| level_of(equip, name).min(0));
                    item.row.extend(lowered);
                    item
                });
                Part::new(items.collect()).front().collect()
            });
        }
        let mut with_skill: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        for (part, ids) in range.parts.iter().enumerate() {
            for id in ids {
                for skill in &range.lists[part][*id].skills {
                    let items = with_skill.entry(&skill.name).or_default();
                    items.push((part, *id));
                }
            }
        }
        // The bonus of a furai set only shows as a row when some skill can use it.
        for (part, id) in with_skill.get(furai).into_iter().flatten() {
            if !front[*part].contains(id) {
                front[*part].push(*id);
            }
        }
        SkillProbe {
            masters,
            condition: condition.clone(),
            furai,
            range,
            front,
            with_skill,
            seen: masters.skills.iter().map(|_| AtomicI32::new(0)).collect(),
        }
    }

    // The levels of a skill that can be added, lowest first.
    pub fn levels(&self, index: usize, cancel: &AtomicBool) -> Vec<Skill> {
        let master = &self.masters.skills[index];
        let old = self.condition.skills.iter().find(|s| s.name == master.name);
        if old.is_some_and(|old| old.is_fixed) {
            return Vec::new();
        }
        let lowest = old.map_or(1, |old| old.level + 1).max(1);
        // More of a skill is never easier, so the highest level decides.
        let mut highest = 0;
        for level in (lowest..=master.level).rev() {
            if self.seen[index].load(Ordering::Relaxed) >= level || self.fits(index, level, cancel)
            {
                highest = level;
                break;
            }
            if cancel.load(Ordering::Relaxed) {
                break;
            }
        }
        (lowest..=highest)
            .map(|level| Skill::new(&master.name, level))
            .collect()
    }

    fn fits(&self, index: usize, level: i32, cancel: &AtomicBool) -> bool {
        let name = self.masters.skills[index].name.as_str();
        let mut condition = self.condition.clone();
        condition.add_skill(Skill::new(name, level));
        let mut parts = self.front.clone();
        for (part, id) in self.with_skill.get(name).into_iter().flatten() {
            if !parts[*part].contains(id) {
                parts[*part].push(*id);
            }
        }
        let models = self.range.models_of(&parts, &condition, self.furai, true);
        let mut solver = Solver::new(models, true, check_for(self.masters, &condition));
        let Some(answer) = solver.next(|| cancel.load(Ordering::Relaxed)) else {
            return false;
        };
        let set = make_set(self.masters, &condition, &answer);
        // A furai set also shows a bonus on its own skill, which no search counts on.
        let skills = set.skills(self.masters, self.furai).into_iter();
        for skill in skills.filter(|skill| skill.name != self.furai) {
            let known = self
                .masters
                .skills
                .iter()
                .position(|s| s.name == skill.name);
            if let Some(known) = known {
                self.seen[known].fetch_max(skill.level, Ordering::Relaxed);
            }
        }
        true
    }
}

// The best decos for a set whose equipment and added skills are both given.
pub(crate) fn fill_pattern(
    masters: &Arc<Masters>,
    logic: &LogicConfig,
    condition: &SearchCondition,
    set: &EquipSet,
    pattern: &BTreeMap<String, i32>,
) -> Option<EquipSet> {
    let mut added: Vec<Equipment> = Vec::new();
    for (name, count) in pattern {
        let equip = masters.generic_skills.iter().find(|g| g.name == *name)?;
        added.extend((0..*count).map(|_| equip.clone()));
    }
    let armors = [&set.head, &set.body, &set.arm, &set.waist, &set.leg];
    if !can_split(&added.iter().collect::<Vec<_>>(), &armors) {
        return None;
    }

    // The added skills count as part of an armor, so no row is left for them.
    let known = masters;
    let mut masters = Masters::new();
    masters.skills = known.skills.clone();
    masters.decos = known.decos.clone();
    masters.cludes = known.cludes.clone();
    masters
        .cludes
        .retain(|clude| clude.kind == CludeKind::Exclude);
    let names: Vec<String> = set.pieces().map(|piece| piece.name.clone()).into();
    masters.cludes.retain(|clude| !names.contains(&clude.name));
    let mut pieces = set.pieces().map(|piece| piece.clone());
    for piece in &mut pieces {
        piece.ideal = None;
    }
    for equip in &added {
        let skills = equip.skills.iter();
        let mut armors = pieces[..CHARM].iter_mut();
        let armor = armors.find(|armor| !armor.name.is_empty())?;
        armor
            .skills
            .extend(skills.map(|skill| Skill::additional(&skill.name, skill.level)));
    }
    let given = pieces.each_ref().map(|piece| !piece.name.is_empty());
    let list = |piece: Equipment| Vec::from_iter((!piece.name.is_empty()).then_some(piece));
    let [head, body, arm, waist, leg, charm] = pieces.map(list);
    (masters.heads, masters.bodys, masters.arms) = (head, body, arm);
    (masters.waists, masters.legs, masters.charms) = (waist, leg, charm);

    let mut condition = condition.clone();
    condition.include_ideal_augmentation = false;
    condition.exclude_abstract = false;
    let mut range = Range::new(&masters, &condition);
    range.forced = given;
    let models = range.models(&condition, &logic.furai_name, false);
    let answer = Solver::new(models, false, None).next(|| false)?;
    let mut found = make_set(&masters, &condition, &answer);
    for (place, piece) in found.pieces_mut().into_iter().zip(set.pieces()) {
        *place = piece.clone();
    }
    found.generic_skills = added;
    found.sort_gskills();
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn armor(skills: &[&str], generic_skills: [i32; 5]) -> Equipment {
        let mut equip = Equipment::with_kind(EquipKind::Head);
        equip.skills = skills.iter().map(|name| Skill::new(name, 1)).collect();
        equip.generic_skills = generic_skills;
        equip
    }

    fn added(name: &str, cost: usize) -> Equipment {
        let mut equip = Equipment::with_kind(EquipKind::GSkill);
        equip.skills = vec![Skill::new(name, 1)];
        equip.generic_skills[cost] = 1;
        equip
    }

    #[test]
    fn added_skills_need_room_and_cost_on_one_armor() {
        let full = armor(&["a", "b", "c", "d", "e"], [0, 0, 1, 0, 0]);
        let plain = armor(&["a"], [0; 5]);
        let (new, known) = (added("f", 0), added("a", 2));
        assert!(!can_split(&[&new], &[&full, &plain]));
        assert!(can_split(&[&known], &[&full, &plain]));
        assert!(!can_split(&[&added("a", 3)], &[&full, &plain]));
        // Two armors with one place each, but not one with two.
        let one = armor(&["b"], [0, 0, 1, 0, 0]);
        assert!(can_split(&[&new, &known], &[&full, &one]));
        assert!(!can_split(&[&new, &known, &known], &[&full, &one]));
        let six = armor(&["a", "b", "c", "d", "e", "f"], [0; 5]);
        assert!(!can_split(&[&known], &[&one, &six]));
    }

    #[test]
    fn slots_and_costs_count_everything_as_big() {
        assert_eq!(slot_rows([4, 2, 0]), [2, 2, 1, 1]);
        assert_eq!(cost_rows(&[1, 0, 2, 0, 0]), [3, 2, 2, 0, 0]);
    }
}
