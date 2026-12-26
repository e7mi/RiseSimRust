mod aug;
mod charm;
mod clude;
mod ideal;
mod license;
mod myset;
mod result;
mod skill;

pub use aug::AugTab;
pub use charm::CharmTab;
pub use clude::CludeTab;
pub use ideal::IdealTab;
pub use license::LicenseTab;
pub use myset::MySetTab;
pub use result::ResultTab;
pub use skill::SkillTab;

use crate::app::Core;
use crate::grid::{Grid, GridEvent};
use crate::widgets::*;
use eframe::egui::{self, Id, Panel, Ui};
use simmodel::model::*;

const SIDE_WIDTH: f32 = 330.0;

// Every way to fill three slots, biggest slot first.
fn slot_choices(max: i32) -> Vec<String> {
    let mut choices = Vec::new();
    for first in 0..=max {
        for second in 0..=first {
            for third in 0..=second {
                choices.push(format!("{first}-{second}-{third}"));
            }
        }
    }
    choices
}

fn parse_slots(text: &str) -> [i32; 3] {
    let mut sizes = text.split('-').map(number);
    std::array::from_fn(|_| sizes.next().unwrap_or(0))
}

fn number(text: &str) -> i32 {
    text.trim().parse().unwrap_or(0)
}

fn index_of(items: &[String], text: &str) -> Option<usize> {
    items.iter().position(|item| item == text)
}

fn strings<T: ToString>(items: impl IntoIterator<Item = T>) -> Vec<String> {
    items.into_iter().map(|item| item.to_string()).collect()
}

fn skill_names(core: &Core) -> Vec<String> {
    strings(core.sim.masters.skills.iter().map(|skill| &skill.name))
}

fn field(tab: &str, index: usize) -> Id {
    Id::unique((tab, index))
}

// Input on the left of a table, scrolled when the window is low.
fn input_panel(ui: &mut Ui, id: &str, width: f32, add: impl FnOnce(&mut Ui)) {
    Panel::left(id)
        .resizable(false)
        .exact_size(width)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false; 2])
                .show(ui, add);
        });
}

// A skill added to an armor: its name is typed, its level picked.
#[derive(Clone)]
struct AddedSkill {
    name: String,
    level: usize,
}

impl AddedSkill {
    fn none(levels: &[String]) -> AddedSkill {
        AddedSkill {
            name: String::new(),
            level: index_of(levels, "1").unwrap_or(0),
        }
    }

    fn list(skills: &[Skill], levels: &[String], count: usize) -> Vec<AddedSkill> {
        let mut list = vec![AddedSkill::none(levels); count];
        for (place, skill) in list.iter_mut().zip(skills) {
            place.name.clone_from(&skill.name);
            place.level = index_of(levels, &skill.level.to_string()).unwrap_or(place.level);
        }
        list
    }

    fn collect(list: &[AddedSkill], levels: &[String], masters: &Masters) -> Vec<Skill> {
        let known = list
            .iter()
            .filter(|skill| masters.is_skill_name(skill.name.trim()));
        known
            .map(|skill| Skill::additional(skill.name.trim(), number(&levels[skill.level])))
            .collect()
    }

    fn show(
        ui: &mut Ui,
        core: &Core,
        tab: &str,
        list: &mut [AddedSkill],
        names: &[String],
        levels: &[String],
    ) {
        let hint = &core.view.no_skill_name;
        for (index, skill) in list.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let id = field(tab, index);
                search_edit(ui, 190.0, id, hint, &mut skill.name, names);
                combo(ui, 64.0, (tab, index), &mut skill.level, levels);
            });
        }
    }
}

// The pieces of a set with buttons to exclude or include each.
fn piece_rows(core: &mut Core, ui: &mut Ui, set: &EquipSet) {
    let mut event = None;
    for equip in set.pieces() {
        ui.horizontal(|ui| {
            ui.add_sized([32.0, 24.0], egui::Label::new(equip.kind.str_ja()));
            let on = !equip.name.is_empty();
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| {
                if ui.add_enabled(on, egui::Button::new("固定")).clicked() {
                    event = Some(GridEvent::Include(equip.name.clone(), true));
                }
                if ui.add_enabled(on, egui::Button::new("除外")).clicked() {
                    event = Some(GridEvent::Exclude(equip.name.clone(), true));
                }
                let name = egui::Label::new(equip.disp_name()).truncate();
                let left = egui::Layout::left_to_right(egui::Align::Center);
                ui.with_layout(left, |ui| ui.add(name));
            });
        });
    }
    if let Some(event) = event {
        core.set_clude(event);
    }
}

const SET_COLUMNS: [(&str, f32, bool); 16] = [
    ("防御", 58.0, true),
    ("武器スロ", 78.0, false),
    ("頭", 172.0, false),
    ("胴", 172.0, false),
    ("腕", 172.0, false),
    ("腰", 172.0, false),
    ("足", 172.0, false),
    ("護石", 170.0, false),
    ("空きスロ(目安)", 210.0, false),
    ("火", 42.0, true),
    ("水", 42.0, true),
    ("雷", 42.0, true),
    ("氷", 42.0, true),
    ("龍", 42.0, true),
    ("装飾品", 260.0, false),
    ("発動スキル", 360.0, false),
];

fn set_texts(core: &Core, set: &EquipSet) -> [String; 16] {
    let (masters, furai) = (&core.sim.masters, &core.sim.logic.furai_name);
    [
        set.maxdef().to_string(),
        set.weapon_slot_disp(),
        set.head.disp_name(),
        set.body.disp_name(),
        set.arm.disp_name(),
        set.waist.disp_name(),
        set.leg.disp_name(),
        set.charm.disp_name(),
        set.empty_slot_num(),
        set.fire().to_string(),
        set.water().to_string(),
        set.thunder().to_string(),
        set.ice().to_string(),
        set.dragon().to_string(),
        set.deco_name_csv(),
        set.skills_disp(masters, furai),
    ]
}

fn set_description(core: &Core, set: Option<&EquipSet>) -> String {
    let furai = &core.sim.logic.furai_name;
    set.map(|set| set.description(&core.sim.masters, furai))
        .unwrap_or_default()
}

// A table with buttons for its selected row below.
fn table_with_buttons(
    ui: &mut Ui,
    grid: &mut Grid,
    count: usize,
    delete: &str,
) -> Option<GridEvent> {
    let mut event = None;
    Panel::bottom("row_buttons")
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let row = grid.selected.unwrap_or(0);
                let on = grid.selected.is_some();
                // The saved order is not on screen while the table is sorted.
                let movable = on && !grid.is_sorted();
                let mut button = |on, text: &str, then| {
                    if ui.add_enabled(on, egui::Button::new(text)).clicked() {
                        event = Some(then);
                    }
                };
                let up = GridEvent::Move(row, row.max(1) - 1);
                button(movable && row > 0, "上へ", up);
                let down = GridEvent::Move(row, row + 1);
                button(movable && row + 1 < count, "下へ", down);
                button(on, delete, GridEvent::Delete(row));
            });
        });
    let rect = ui.available_rect_before_wrap();
    grid.show(ui, rect).or(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_listed_once_and_read_back() {
        let choices = slot_choices(4);
        assert_eq!(choices.len(), 35);
        assert_eq!(choices[0], "0-0-0");
        assert_eq!(parse_slots(&choices[34]), [4, 4, 4]);
        assert_eq!(parse_slots("2-1"), [2, 1, 0]);
    }

    #[test]
    fn added_skills_keep_their_levels() {
        let levels = strings([3, 2, 1, -1, -2, -3]);
        let mut masters = Masters::new();
        masters.skills = vec![Skill::new("攻撃", 7), Skill::new("見切り", 7)];
        let skills = [Skill::additional("攻撃", -2), Skill::additional("無い", 1)];
        let list = AddedSkill::list(&skills, &levels, 4);
        assert_eq!(list.len(), 4);
        assert_eq!(AddedSkill::collect(&list, &levels, &masters), skills[..1]);
    }
}
