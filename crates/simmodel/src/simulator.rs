// Loading, registering and deleting. Every write goes to the file first and to memory
// only when that worked.
use crate::charm_import::{keep_ids, parse_charms, CharmImport, ImportSummary};
use crate::config::LogicConfig;
use crate::csv_util::write_atomic;
use crate::file_operation as fop;
use crate::model::*;
use crate::searcher::{fill_pattern, Searcher, SkillProbe};
use crate::SimResult;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

pub struct Simulator {
    // Shared with running searches; a change makes a new copy for them to keep.
    pub masters: Arc<Masters>,
    pub logic: LogicConfig,
    pub root: PathBuf,
    pub(crate) searcher: Option<Searcher>,
    pub(crate) pool: Arc<rayon::ThreadPool>,
}

impl Simulator {
    // Same load order as C# Simulator.LoadData.
    pub fn load(data_root: &Path) -> SimResult<Simulator> {
        let mut logic = LogicConfig::load(data_root)?;
        let mut masters = Masters::new();

        fop::load_skill_csv(data_root, &mut masters)?;
        fop::load_head_csv(data_root, &mut masters, &logic)?;
        fop::load_body_csv(data_root, &mut masters, &logic)?;
        fop::load_arm_csv(data_root, &mut masters, &logic)?;
        fop::load_waist_csv(data_root, &mut masters, &logic)?;
        fop::load_leg_csv(data_root, &mut masters, &logic)?;
        fop::load_deco_csv(data_root, &mut masters, &logic)?;

        fop::load_clude_csv(data_root, &mut masters)?;
        fop::load_charm_csv(data_root, &mut masters, &logic)?;
        fop::load_augmentation_csv(data_root, &mut masters, &mut logic)?;
        fop::load_ideal_csv(data_root, &mut masters, &mut logic)?;
        fop::load_recent_skill_csv(data_root, &mut masters)?;
        fop::load_my_condition_csv(data_root, &mut masters)?;

        masters.refresh_equipment_masters();
        fop::load_myset_csv(data_root, &mut masters, &logic)?;

        // New ids and the use in my sets go to the files, but only now that all of them
        // could be read.
        fop::save_charm_csv(data_root, &masters.charms, &masters.my_sets, &logic)?;
        fop::save_augmentation_csv(
            data_root,
            &masters.augmentations,
            &masters,
            &masters.my_sets,
            &logic,
        )?;
        fop::save_ideal_csv(data_root, &masters.ideals, &logic)?;

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(logic.max_degree_of_parallelism.max(1) as usize)
            .build()
            .map_err(|e| crate::SimError::InvalidData(e.to_string()))?;

        Ok(Simulator {
            masters: Arc::new(masters),
            logic,
            root: data_root.to_path_buf(),
            searcher: None,
            pool: Arc::new(pool),
        })
    }

    // ---- cludes ----

    pub fn add_exclude(&mut self, name: &str) -> SimResult<Option<Clude>> {
        let mut equip = self.masters.get_equip_by_name(name, true);
        if equip.ideal.is_some() {
            if let Some(base) = &equip.base_equipment {
                equip = (**base).clone();
            }
        }
        if equip.name.is_empty() {
            return Ok(None);
        }
        let cludes = self.masters.cludes.clone();
        self.add_clude(cludes, &equip.name, CludeKind::Exclude)
    }

    pub fn add_include(&mut self, name: &str) -> SimResult<Option<Clude>> {
        let mut equip = self.masters.get_equip_by_name(name, true);
        if equip.ideal.is_some() {
            if let Some(base) = &equip.base_equipment {
                equip = (**base).clone();
            }
        }
        if equip.name.is_empty() || equip.kind == EquipKind::Deco {
            // decos are never included
            return Ok(None);
        }

        // drop ALL existing includes of the same kind (or dangling includes)
        let mut new_cludes: Vec<Clude> = Vec::new();
        for clude in &self.masters.cludes {
            if clude.kind == CludeKind::Exclude {
                new_cludes.push(clude.clone());
                continue;
            }
            let old_equip = self.masters.get_equip_by_name(&clude.name, false);
            if old_equip.kind == equip.kind || old_equip.name.is_empty() {
                continue;
            }
            new_cludes.push(clude.clone());
        }
        self.add_clude(new_cludes, &equip.name, CludeKind::Include)
    }

    fn add_clude(
        &mut self,
        mut new_cludes: Vec<Clude>,
        name: &str,
        kind: CludeKind,
    ) -> SimResult<Option<Clude>> {
        let ret;
        if let Some(existing) = new_cludes.iter_mut().find(|c| c.name == name) {
            existing.kind = kind;
            ret = existing.clone();
        } else {
            let clude = Clude {
                name: name.to_string(),
                kind,
            };
            new_cludes.push(clude.clone());
            ret = clude;
        }
        fop::save_clude_csv(&self.root, &new_cludes)?;
        Arc::make_mut(&mut self.masters).cludes = new_cludes;
        Ok(Some(ret))
    }

    pub fn delete_clude(&mut self, name: &str) -> SimResult<()> {
        let mut new_cludes = self.masters.cludes.clone();
        if let Some(pos) = new_cludes.iter().position(|c| c.name == name) {
            new_cludes.remove(pos);
        }
        fop::save_clude_csv(&self.root, &new_cludes)?;
        Arc::make_mut(&mut self.masters).cludes = new_cludes;
        Ok(())
    }

    pub fn delete_all_clude(&mut self) -> SimResult<()> {
        fop::save_clude_csv(&self.root, &[])?;
        Arc::make_mut(&mut self.masters).cludes = Vec::new();
        Ok(())
    }

    pub fn exclude_all_augmentation(&mut self) -> SimResult<bool> {
        let mut new_cludes = self.masters.cludes.clone();
        for aug in &self.masters.augmentations {
            let equip = self.masters.get_equip_by_name(&aug.name, false);
            if equip.name.is_empty() {
                return Ok(false);
            }
            upsert_clude(&mut new_cludes, &aug.name, CludeKind::Exclude);
        }
        fop::save_clude_csv(&self.root, &new_cludes)?;
        Arc::make_mut(&mut self.masters).cludes = new_cludes;
        Ok(true)
    }

    pub fn exclude_by_rare(&mut self, rare: i32) -> SimResult<()> {
        let mut new_cludes = self.masters.cludes.clone();
        for list in [
            &self.masters.heads,
            &self.masters.bodys,
            &self.masters.arms,
            &self.masters.waists,
            &self.masters.legs,
        ] {
            for equip in list {
                if equip.rare <= rare {
                    upsert_clude(&mut new_cludes, &equip.name, CludeKind::Exclude);
                }
            }
        }
        fop::save_clude_csv(&self.root, &new_cludes)?;
        Arc::make_mut(&mut self.masters).cludes = new_cludes;
        Ok(())
    }

    // ---- charms ----

    pub fn add_charm(
        &mut self,
        skills: Vec<Skill>,
        slot1: i32,
        slot2: i32,
        slot3: i32,
    ) -> SimResult<Equipment> {
        let mut equipment = Equipment::with_kind(EquipKind::Charm);
        equipment.name = uuid::Uuid::new_v4().to_string();
        equipment.slot1 = slot1;
        equipment.slot2 = slot2;
        equipment.slot3 = slot3;
        equipment.skills = skills;

        let mut new_charms = self.masters.charms.clone();
        new_charms.push(equipment.clone());
        fop::save_charm_csv(&self.root, &new_charms, &self.masters.my_sets, &self.logic)?;
        Arc::make_mut(&mut self.masters).charms = new_charms;
        Arc::make_mut(&mut self.masters).rebuild_lookup();
        Ok(equipment)
    }

    pub fn delete_charm(&mut self, guid: &str) -> SimResult<()> {
        let mut charms = self.masters.charms.clone();
        charms.retain(|charm| charm.name != guid);
        self.replace_charms(charms).map(|_| ())
    }

    pub fn read_charms(&self, text: &str) -> SimResult<CharmImport> {
        let charms = parse_charms(text, self.logic.max_charm_skill_count)?;
        let mut unknown_skills: Vec<String> = Vec::new();
        for skill in charms.iter().flat_map(|charm| &charm.skills) {
            if !self.masters.is_skill_name(&skill.name) && !unknown_skills.contains(&skill.name) {
                unknown_skills.push(skill.name.clone());
            }
        }
        Ok(CharmImport {
            charms,
            unknown_skills,
        })
    }

    // Replaces every registered charm. My sets and cludes of charms that are not among
    // the new ones go too.
    pub fn import_charms(&mut self, mut charms: Vec<Equipment>) -> SimResult<ImportSummary> {
        let masters = &self.masters;
        let used: HashSet<&str> = masters
            .my_sets
            .iter()
            .map(|set| set.charm.name.as_str())
            .chain(masters.cludes.iter().map(|clude| clude.name.as_str()))
            .collect();
        keep_ids(&masters.charms, &mut charms, |name| used.contains(name));
        self.replace_charms(charms)
    }

    fn replace_charms(&mut self, charms: Vec<Equipment>) -> SimResult<ImportSummary> {
        let kept: HashSet<&str> = charms.iter().map(|charm| charm.name.as_str()).collect();
        let old = self.masters.charms.iter().map(|charm| charm.name.as_str());
        let gone: HashSet<&str> = old.filter(|name| !kept.contains(name)).collect();
        let mut my_sets = self.masters.my_sets.clone();
        my_sets.retain(|set| !gone.contains(set.charm.name.as_str()));
        let mut cludes = self.masters.cludes.clone();
        cludes.retain(|clude| !gone.contains(clude.name.as_str()));
        let summary = ImportSummary {
            removed_my_sets: self.masters.my_sets.len() - my_sets.len(),
            removed_cludes: self.masters.cludes.len() - cludes.len(),
        };

        self.write_all(|| {
            self.write_mysets(&my_sets, &charms, &self.masters.augmentations)?;
            fop::save_clude_csv(&self.root, &cludes)
        })?;
        Arc::make_mut(&mut self.masters).charms = charms;
        Arc::make_mut(&mut self.masters).my_sets = my_sets;
        Arc::make_mut(&mut self.masters).cludes = cludes;
        Arc::make_mut(&mut self.masters).rebuild_lookup();
        Ok(summary)
    }

    // Several files refer to each other. When one cannot be written, the others get their
    // old bytes back.
    fn write_all(&self, write: impl FnOnce() -> SimResult<()>) -> SimResult<()> {
        let names = ["charm", "augmentation", "ideal", "myset", "clude"];
        let paths = names.map(|name| self.root.join("save").join(format!("{name}.csv")));
        let before = paths.map(|path| (std::fs::read(&path), path));
        write().inspect_err(|_| {
            for (bytes, path) in &before {
                let _ = match bytes {
                    Ok(bytes) => write_atomic(path, bytes),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        std::fs::remove_file(path).map_err(Into::into)
                    }
                    Err(_) => continue,
                };
            }
        })
    }

    // ---- mysets ----

    fn save_mysets(&mut self, my_sets: Vec<EquipSet>) -> SimResult<()> {
        let masters = &self.masters;
        self.write_all(|| self.write_mysets(&my_sets, &masters.charms, &masters.augmentations))?;
        Arc::make_mut(&mut self.masters).my_sets = my_sets;
        Ok(())
    }

    fn write_mysets(
        &self,
        my_sets: &[EquipSet],
        charms: &[Equipment],
        augmentations: &[Augmentation],
    ) -> SimResult<()> {
        fop::save_myset_csv(
            &self.root,
            my_sets,
            charms,
            augmentations,
            &self.masters,
            &self.logic,
        )
    }

    pub fn add_myset(&mut self, set: EquipSet) -> SimResult<EquipSet> {
        let mut new_mysets = self.masters.my_sets.clone();
        new_mysets.push(set.clone());
        self.save_mysets(new_mysets)?;
        Ok(set)
    }

    pub fn delete_myset(&mut self, set: &EquipSet) -> SimResult<()> {
        let mut new_mysets = self.masters.my_sets.clone();
        if let Some(pos) = new_mysets.iter().position(|s| s == set) {
            new_mysets.remove(pos);
        }
        self.save_mysets(new_mysets)
    }

    pub fn rename_myset(&mut self, index: usize, name: &str) -> SimResult<()> {
        let mut my_sets = self.masters.my_sets.clone();
        my_sets[index].name = name.to_string();
        self.save_mysets(my_sets)
    }

    // ---- recent skills ----

    pub fn update_recent_skill(&mut self, skills: &[Skill]) -> SimResult<()> {
        let max_count = self.logic.max_recent_skill_count as usize;
        let mut new_names: Vec<String> = Vec::new();
        for skill in skills {
            new_names.push(skill.name.clone());
        }
        for old_name in &self.masters.recent_skill_names {
            if !new_names.iter().any(|n| n == old_name) {
                new_names.push(old_name.clone());
            }
            if max_count <= new_names.len() {
                break;
            }
        }
        fop::save_recent_skill_csv(&self.root, &new_names)?;
        Arc::make_mut(&mut self.masters).recent_skill_names = new_names;
        Ok(())
    }

    // ---- augmentations ----

    fn save_augmentation_full(
        &self,
        augmentations: &[Augmentation],
        my_sets: &[EquipSet],
    ) -> SimResult<()> {
        fop::save_augmentation_csv(
            &self.root,
            augmentations,
            &self.masters,
            my_sets,
            &self.logic,
        )
    }

    pub fn add_augmentation(&mut self, aug: Augmentation) -> SimResult<()> {
        let mut new_augs = self.masters.augmentations.clone();
        new_augs.push(aug);
        self.save_augmentation_full(&new_augs, &self.masters.my_sets)?;
        Arc::make_mut(&mut self.masters).augmentations = new_augs;
        Arc::make_mut(&mut self.masters).refresh_equipment_masters();
        Ok(())
    }

    pub fn delete_augmentation(&mut self, aug: &Augmentation) -> SimResult<()> {
        let mut cludes = self.masters.cludes.clone();
        cludes.retain(|clude| clude.name != aug.name);
        let mut my_sets = self.masters.my_sets.clone();
        my_sets.retain(|set| set.pieces()[..5].iter().all(|piece| piece.name != aug.name));
        let mut augs = self.masters.augmentations.clone();
        augs.retain(|known| known.name != aug.name);
        self.write_all(|| {
            fop::save_clude_csv(&self.root, &cludes)?;
            self.write_mysets(&my_sets, &self.masters.charms, &augs)
        })?;
        let masters = Arc::make_mut(&mut self.masters);
        masters.cludes = cludes;
        masters.my_sets = my_sets;
        masters.augmentations = augs;
        masters.refresh_equipment_masters();
        Ok(())
    }

    pub fn update_augmentation(&mut self, new_aug: &Augmentation) -> SimResult<()> {
        let mut new_augs = self.masters.augmentations.clone();
        let mut found = false;
        for aug in new_augs.iter_mut() {
            if aug.name == new_aug.name {
                aug.disp_name = new_aug.disp_name.clone();
                aug.kind = new_aug.kind;
                aug.base_name = new_aug.base_name.clone();
                aug.slot1 = new_aug.slot1;
                aug.slot2 = new_aug.slot2;
                aug.slot3 = new_aug.slot3;
                aug.def = new_aug.def;
                aug.fire = new_aug.fire;
                aug.water = new_aug.water;
                aug.thunder = new_aug.thunder;
                aug.ice = new_aug.ice;
                aug.dragon = new_aug.dragon;
                aug.skills = new_aug.skills.clone();
                found = true;
                break;
            }
        }
        if !found {
            return self.add_augmentation(new_aug.clone());
        }
        self.save_augmentation_full(&new_augs, &self.masters.my_sets)?;
        Arc::make_mut(&mut self.masters).augmentations = new_augs;
        self.refresh_with_my_sets()
    }

    // ---- ideal augmentations ----

    pub fn add_ideal_augmentation(&mut self, ideal: IdealAugmentation) -> SimResult<()> {
        let mut new_ideals = self.masters.ideals.clone();
        new_ideals.push(ideal);
        fop::save_ideal_csv(&self.root, &new_ideals, &self.logic)?;
        Arc::make_mut(&mut self.masters).ideals = new_ideals;
        Arc::make_mut(&mut self.masters).refresh_equipment_masters();
        Ok(())
    }

    pub fn delete_ideal_augmentation(&mut self, ideal: &IdealAugmentation) -> SimResult<()> {
        let mut my_sets = self.masters.my_sets.clone();
        let uses = |piece: &&Equipment| matches!(&piece.ideal, Some(i) if i.name == ideal.name);
        my_sets.retain(|set| !set.pieces().iter().any(uses));
        let mut ideals = self.masters.ideals.clone();
        // Ids can be empty in files written by hand, so only one goes.
        if let Some(pos) = ideals.iter().position(|known| known.name == ideal.name) {
            ideals.remove(pos);
        }
        self.write_all(|| {
            self.write_mysets(&my_sets, &self.masters.charms, &self.masters.augmentations)?;
            fop::save_ideal_csv(&self.root, &ideals, &self.logic)
        })?;
        let masters = Arc::make_mut(&mut self.masters);
        masters.my_sets = my_sets;
        masters.ideals = ideals;
        masters.refresh_equipment_masters();
        Ok(())
    }

    pub fn update_ideal_augmentation(&mut self, new_ideal: &IdealAugmentation) -> SimResult<()> {
        let mut new_ideals = self.masters.ideals.clone();
        let mut found = false;
        for ideal in new_ideals.iter_mut() {
            if ideal.name == new_ideal.name {
                ideal.table = new_ideal.table;
                ideal.is_include_lower = new_ideal.is_include_lower;
                ideal.is_enabled = new_ideal.is_enabled;
                // C# forgets to copy IsRequired; Rust updates it explicitly
                ideal.is_required = new_ideal.is_required;
                ideal.disp_name = new_ideal.disp_name.clone();
                ideal.slot_increment = new_ideal.slot_increment;
                ideal.generic_skills = new_ideal.generic_skills;
                ideal.skills = new_ideal.skills.clone();
                ideal.skill_minuses = new_ideal.skill_minuses.clone();
                ideal.is_one = new_ideal.is_one;
                found = true;
                break;
            }
        }
        if !found {
            return self.add_ideal_augmentation(new_ideal.clone());
        }
        fop::save_ideal_csv(&self.root, &new_ideals, &self.logic)?;
        Arc::make_mut(&mut self.masters).ideals = new_ideals;
        self.refresh_with_my_sets()
    }

    pub fn set_ideal_flags(&mut self, name: &str, enabled: bool, required: bool) -> SimResult<()> {
        self.change_ideals(|ideal| {
            if ideal.name == name {
                ideal.is_enabled = enabled;
                ideal.is_required = required;
            }
        })
    }

    pub fn enable_all_ideals(&mut self, enabled: bool) -> SimResult<()> {
        self.change_ideals(|ideal| ideal.is_enabled = enabled)
    }

    fn change_ideals(&mut self, change: impl Fn(&mut IdealAugmentation)) -> SimResult<()> {
        let mut ideals = self.masters.ideals.clone();
        ideals.iter_mut().for_each(change);
        fop::save_ideal_csv(&self.root, &ideals, &self.logic)?;
        Arc::make_mut(&mut self.masters).ideals = ideals;
        Arc::make_mut(&mut self.masters).refresh_equipment_masters();
        Ok(())
    }

    // My sets hold copies of their equipment.
    fn refresh_with_my_sets(&mut self) -> SimResult<()> {
        Arc::make_mut(&mut self.masters).refresh_equipment_masters();
        fop::load_myset_csv(&self.root, Arc::make_mut(&mut self.masters), &self.logic)
    }

    // ---- my conditions ----

    pub fn add_my_condition(&mut self, condition: SearchCondition) -> SimResult<()> {
        let mut new_conditions = self.masters.my_conditions.clone();
        new_conditions.push(condition);
        fop::save_my_condition_csv(&self.root, &new_conditions)?;
        Arc::make_mut(&mut self.masters).my_conditions = new_conditions;
        Ok(())
    }

    pub fn delete_my_condition(&mut self, condition: &SearchCondition) -> SimResult<()> {
        let mut new_conditions = self.masters.my_conditions.clone();
        if let Some(pos) = new_conditions.iter().position(|c| c == condition) {
            new_conditions.remove(pos);
        }
        fop::save_my_condition_csv(&self.root, &new_conditions)?;
        Arc::make_mut(&mut self.masters).my_conditions = new_conditions;
        Ok(())
    }

    pub fn update_my_condition(&mut self, new_condition: &SearchCondition) -> SimResult<()> {
        let mut new_conditions = self.masters.my_conditions.clone();
        let mut found = false;
        for condition in new_conditions.iter_mut() {
            if condition.id == new_condition.id {
                condition.disp_name = new_condition.disp_name.clone();
                condition.weapon_slot1 = new_condition.weapon_slot1;
                condition.weapon_slot2 = new_condition.weapon_slot2;
                condition.weapon_slot3 = new_condition.weapon_slot3;
                condition.def = new_condition.def;
                condition.fire = new_condition.fire;
                condition.water = new_condition.water;
                condition.thunder = new_condition.thunder;
                condition.ice = new_condition.ice;
                condition.dragon = new_condition.dragon;
                condition.sex = new_condition.sex;
                condition.skills = new_condition.skills.clone();
                found = true;
                break;
            }
        }
        if !found {
            return self.add_my_condition(new_condition.clone());
        }
        fop::save_my_condition_csv(&self.root, &new_conditions)?;
        Arc::make_mut(&mut self.masters).my_conditions = new_conditions;
        Ok(())
    }

    // ---- reordering ----

    pub fn move_augmentation(&mut self, drop_index: usize, target_index: usize) -> SimResult<()> {
        let len = self.masters.augmentations.len();
        if drop_index < len && target_index < len {
            let mut new_augs = self.masters.augmentations.clone();
            let aug = new_augs.remove(drop_index);
            new_augs.insert(target_index, aug);
            self.save_augmentation_full(&new_augs, &self.masters.my_sets)?;
            Arc::make_mut(&mut self.masters).augmentations = new_augs;
        }
        Ok(())
    }

    pub fn move_ideals(&mut self, drop_index: usize, target_index: usize) -> SimResult<()> {
        let len = self.masters.ideals.len();
        if drop_index < len && target_index < len {
            let mut new_ideals = self.masters.ideals.clone();
            let ideal = new_ideals.remove(drop_index);
            new_ideals.insert(target_index, ideal);
            fop::save_ideal_csv(&self.root, &new_ideals, &self.logic)?;
            Arc::make_mut(&mut self.masters).ideals = new_ideals;
        }
        Ok(())
    }

    pub fn move_charm(&mut self, drop_index: usize, target_index: usize) -> SimResult<()> {
        let len = self.masters.charms.len();
        if drop_index < len && target_index < len {
            let mut new_charms = self.masters.charms.clone();
            let charm = new_charms.remove(drop_index);
            new_charms.insert(target_index, charm);
            fop::save_charm_csv(&self.root, &new_charms, &self.masters.my_sets, &self.logic)?;
            Arc::make_mut(&mut self.masters).charms = new_charms;
        }
        Ok(())
    }
}

// Every level of every skill that still fits on top of the condition.
pub(crate) fn search_extra_skill(
    masters: &Arc<Masters>,
    logic: &LogicConfig,
    condition: &SearchCondition,
    cancel: &AtomicBool,
    progress: &AtomicUsize,
) -> Vec<Skill> {
    let probe = SkillProbe::new(masters, logic, condition);
    let found: Vec<Vec<Skill>> = (0..masters.skills.len())
        .into_par_iter()
        .map(|index| {
            let levels = probe.levels(index, cancel);
            progress.fetch_add(1, Ordering::Relaxed);
            levels
        })
        .collect();
    found.into_iter().flatten().collect()
}

// Other ways to spend the free skills of a set, with its equipment fixed.
pub(crate) fn search_generic_skill_pattern(
    masters: &Arc<Masters>,
    logic: &LogicConfig,
    base_condition: &SearchCondition,
    set: &EquipSet,
    cancel: &AtomicBool,
) -> Vec<EquipSet> {
    // augmentable skills within the search condition
    let mut target_equip_names: Vec<String> = Vec::new();
    for skill in &base_condition.skills {
        for gskill in &masters.generic_skills {
            if !gskill.skills.is_empty() && skill.name == gskill.skills[0].name {
                target_equip_names.push(gskill.name.clone());
            }
        }
    }

    // total generic-skill slots of the set's armor
    let mut gskill_count = 0i32;
    for equip in [&set.head, &set.body, &set.arm, &set.waist, &set.leg] {
        gskill_count += equip.generic_skills.iter().sum::<i32>();
    }

    // exact-size non-decreasing multiset combinations
    let mut patterns: Vec<BTreeMap<String, i32>> = Vec::new();
    if gskill_count > 0 && !target_equip_names.is_empty() {
        let mut current: Vec<usize> = Vec::new();
        combine_non_decreasing(
            &target_equip_names,
            gskill_count as usize,
            0,
            &mut current,
            &mut patterns,
            cancel,
        );
    } else {
        patterns.push(BTreeMap::new());
    }

    // exact cost pruning
    let budget = budget_of(set);
    patterns.retain(|pattern| {
        let mut req = [0i32; 5];
        for (name, count) in pattern {
            match masters.skill_cost_by_gskill_equip_name(name) {
                Some(cost) => {
                    for i in 0..5 {
                        req[i] += cost[i] * count;
                    }
                }
                None => return false,
            }
        }
        covers_cost(&budget, &req)
    });

    patterns
        .par_iter()
        .filter(|_| !cancel.load(Ordering::Relaxed))
        .filter_map(|pattern| fill_pattern(masters, logic, base_condition, set, pattern))
        .collect()
}

fn combine_non_decreasing(
    names: &[String],
    size: usize,
    start: usize,
    current: &mut Vec<usize>,
    out: &mut Vec<BTreeMap<String, i32>>,
    cancel: &AtomicBool,
) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    if current.len() == size {
        let mut map = BTreeMap::new();
        for idx in current.iter() {
            *map.entry(names[*idx].clone()).or_insert(0) += 1;
        }
        out.push(map);
        return;
    }
    for i in start..names.len() {
        current.push(i);
        combine_non_decreasing(names, size, i, current, out, cancel);
        current.pop();
    }
}

fn budget_of(set: &EquipSet) -> [i32; 5] {
    let mut budget = [0i32; 5];
    for equip in [&set.head, &set.body, &set.arm, &set.waist, &set.leg] {
        for i in 0..5 {
            budget[i] += equip.generic_skills[i];
        }
    }
    budget
}

fn upsert_clude(cludes: &mut Vec<Clude>, name: &str, kind: CludeKind) {
    if let Some(existing) = cludes.iter_mut().find(|c| c.name == name) {
        existing.kind = kind;
    } else {
        cludes.push(Clude {
            name: name.to_string(),
            kind,
        });
    }
}
