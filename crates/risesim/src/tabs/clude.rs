use super::*;
use crate::app::Action;
use crate::grid::Cell;
use std::collections::{BTreeMap, HashMap};

pub struct CludeTab {
    grid: Grid,
    name: String,
    only_set: bool,
    // The filter the table was built with.
    applied: (String, bool),
    data_version: u64,
}

impl CludeTab {
    pub fn new() -> CludeTab {
        let columns =
            ["頭", "胴", "腕", "腰", "足", "護石", "装飾品"].map(|title| (title, 176.0, false));
        CludeTab {
            grid: Grid::new("cludes", &columns, false),
            name: String::new(),
            only_set: false,
            applied: (String::new(), false),
            data_version: 0,
        }
    }

    pub fn show(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("絞り込み");
            line_edit(ui, 200.0, &mut self.name);
            ui.checkbox(&mut self.only_set, "除外・固定が設定されている装備のみ");
            if ui.button("クリア").clicked() {
                self.clear();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("除外・固定を全て解除").clicked() {
                let count = core.sim.masters.cludes.len();
                let message =
                    format!("除外・固定の設定{count}件を全て解除します。\nよろしいですか？");
                core.ask("除外・固定の全解除", message, Action::ClearCludes);
            }
            if ui.button("錬成防具を全て除外").clicked() {
                let result = core.sim.exclude_all_augmentation();
                core.report(result, "錬成防具の全除外完了");
            }
            if ui.button("レア9以下を全て除外").clicked() {
                let result = core.sim.exclude_by_rare(9);
                core.report(result, "レア9以下防具の全除外完了");
            }
        });

        let filter = (self.name.trim().to_string(), self.only_set);
        if self.data_version != core.data_version || self.applied != filter {
            self.data_version = core.data_version;
            self.grid
                .set_rows(rows(&core.sim.masters, &filter.0, filter.1));
            self.applied = filter;
        }
        let rect = ui.available_rect_before_wrap();
        if let Some(event) = self.grid.show(ui, rect) {
            core.set_clude(event);
        }
    }

    fn clear(&mut self) {
        self.name.clear();
        self.only_set = false;
    }
}

// Armor of one series shares a row. Charms and decos just fill their columns.
fn rows(masters: &Masters, filter: &str, only_set: bool) -> Vec<Vec<Cell>> {
    let cludes: HashMap<&str, CludeKind> = masters
        .cludes
        .iter()
        .map(|clude| (clude.name.as_str(), clude.kind))
        .collect();
    let keep = |equip: &&Equipment| {
        equip.disp_name().contains(filter)
            && (!only_set || cludes.contains_key(equip.name.as_str()))
    };
    let mut series: BTreeMap<i32, [Vec<&Equipment>; 5]> = BTreeMap::new();
    let armors = [
        &masters.heads,
        &masters.bodys,
        &masters.arms,
        &masters.waists,
        &masters.legs,
    ];
    for (part, armors) in armors.into_iter().enumerate() {
        for equip in armors.iter().filter(keep) {
            series.entry(equip.row_no).or_default()[part].push(equip);
        }
    }
    let mut lines: Vec<[Option<&Equipment>; 7]> = Vec::new();
    for parts in series.values() {
        let count = parts.iter().map(|part| part.len()).max().unwrap_or(0);
        for index in 0..count {
            let mut line = [None; 7];
            for (place, part) in line.iter_mut().zip(parts) {
                *place = part.get(index).copied();
            }
            lines.push(line);
        }
    }
    for (column, equips) in [(5, &masters.charms), (6, &masters.decos)] {
        for (index, equip) in equips.iter().filter(keep).enumerate() {
            if index == lines.len() {
                lines.push([None; 7]);
            }
            lines[index][column] = Some(equip);
        }
    }

    let cell = |equip: Option<&Equipment>| {
        let Some(equip) = equip else {
            return Cell::Text(String::new());
        };
        let kind = cludes.get(equip.name.as_str());
        Cell::Clude {
            equip: equip.name.clone(),
            name: equip.disp_name(),
            exclude: kind == Some(&CludeKind::Exclude),
            include: kind == Some(&CludeKind::Include),
            can_include: equip.kind != EquipKind::Deco,
        }
    };
    let lines = lines.into_iter();
    lines.map(|line| line.map(cell).into()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn equip(kind: EquipKind, name: &str, row_no: i32) -> Equipment {
        let mut equip = Equipment::with_kind(kind);
        equip.name = name.to_string();
        equip.set_disp_name(name);
        equip.row_no = row_no;
        equip
    }

    fn names(rows: &[Vec<Cell>]) -> Vec<String> {
        let name = |cell: &Cell| match cell {
            Cell::Clude { name, exclude, .. } => format!("{name}{}", ["", "!"][*exclude as usize]),
            _ => "-".to_string(),
        };
        let line = |row: &Vec<Cell>| row.iter().map(name).collect::<Vec<_>>().join(" ");
        rows.iter().map(line).collect()
    }

    #[test]
    fn armor_lines_up_by_series() {
        let mut masters = Masters::new();
        let (head, leg) = (EquipKind::Head, EquipKind::Leg);
        masters.heads = vec![
            equip(head, "h2", 2),
            equip(head, "h1", 1),
            equip(head, "x2", 2),
        ];
        masters.legs = vec![equip(leg, "l2", 2)];
        masters.charms = vec![equip(EquipKind::Charm, "c", 0)];
        masters.decos = ["d1", "d2", "d3", "d4"]
            .map(|name| equip(EquipKind::Deco, name, 0))
            .into();
        masters.cludes = vec![Clude {
            name: "x2".to_string(),
            kind: CludeKind::Exclude,
        }];
        let all = [
            "h1 - - - - c d1",
            "h2 - - - l2 - d2",
            "x2! - - - - - d3",
            "- - - - - - d4",
        ];
        assert_eq!(names(&rows(&masters, "", false)), all);
        assert_eq!(names(&rows(&masters, "", true)), ["x2! - - - - - -"]);
        assert_eq!(names(&rows(&masters, "2", false)).len(), 2);
    }
}
