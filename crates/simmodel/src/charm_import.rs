use crate::model::{EquipKind, Equipment, Skill};
use crate::{SimError, SimResult};

const COLUMNS: usize = 7;
const MAX_SLOT_SIZE: i32 = 4;
const MAX_LEVEL: i32 = 99;

pub struct CharmImport {
    pub charms: Vec<Equipment>,
    // Skill names the masters do not have.
    pub unknown_skills: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub struct ImportSummary {
    pub removed_my_sets: usize,
    pub removed_cludes: usize,
}

// Reads the text of 泣シミュ's charm export (https://mhrise.wiki-db.com/sim/): one
// charm per line, two skills with levels, then three slots.
pub fn parse_charms(text: &str, max_skill_count: i32) -> SimResult<Vec<Equipment>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut charms = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.iter().all(|field| field.is_empty()) {
            continue;
        }
        let charm = parse_line(&fields, max_skill_count).map_err(|reason| {
            SimError::InvalidData(format!("護石データの{}行目: {reason}", index + 1))
        })?;
        charms.push(charm);
    }
    if charms.is_empty() {
        return Err(SimError::InvalidData(
            "護石データに有効な行がありません".to_string(),
        ));
    }
    Ok(charms)
}

fn parse_line(fields: &[&str], max_skill_count: i32) -> Result<Equipment, String> {
    if fields.len() != COLUMNS {
        return Err(format!("{COLUMNS}列必要ですが{}列です", fields.len()));
    }
    let mut charm = Equipment::with_kind(EquipKind::Charm);
    charm.name = uuid::Uuid::new_v4().to_string();
    for pair in fields[..4].chunks(2) {
        let (name, level) = (pair[0], pair[1]);
        // An unused skill is written as an empty name with level 0.
        if name.is_empty() && !matches!(level, "" | "0") {
            return Err("スキル名が空の欄にスキル値があります".to_string());
        }
        if name.is_empty() || level == "0" {
            continue;
        }
        let level = match level.parse::<i32>() {
            Ok(level) if (1..=MAX_LEVEL).contains(&level) => level,
            _ => return Err(format!("スキル値が不正です ({level})")),
        };
        if charm.skills.iter().any(|skill| skill.name == name) {
            return Err(format!("スキル {name} が重複しています"));
        }
        charm.skills.push(Skill::new(name, level));
    }
    if charm.skills.len() as i32 > max_skill_count {
        return Err(format!("スキル数が設定値{max_skill_count}を超えています"));
    }
    let slot = |text: &str| match text.parse::<i32>() {
        Ok(size) if (0..=MAX_SLOT_SIZE).contains(&size) => Ok(size),
        _ => Err(format!("スロットが不正です ({text})")),
    };
    charm.slot1 = slot(fields[4])?;
    charm.slot2 = slot(fields[5])?;
    charm.slot3 = slot(fields[6])?;
    Ok(charm)
}

// Gives imported charms the ids of the registered ones with the same content, so my
// sets and cludes that use them stay valid. Among equal charms, the ones in use first.
pub(crate) fn keep_ids(
    registered: &[Equipment],
    imported: &mut [Equipment],
    in_use: impl Fn(&str) -> bool,
) {
    let mut left: Vec<&Equipment> = registered.iter().collect();
    left.sort_by_key(|charm| !in_use(&charm.name));
    for charm in imported {
        if let Some(index) = left.iter().position(|old| content(old) == content(charm)) {
            charm.name = left.remove(index).name.clone();
        }
    }
}

fn content(charm: &Equipment) -> (Vec<(&str, i32)>, [i32; 3]) {
    let skills = charm.skills.iter().map(|s| (s.name.as_str(), s.level));
    let mut skills: Vec<_> = skills.collect();
    skills.sort_unstable();
    let mut slots = [charm.slot1, charm.slot2, charm.slot3];
    slots.sort_unstable();
    (skills, slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<String> {
        let charms = parse_charms(text, 2).unwrap();
        charms.iter().map(|charm| charm.disp_name()).collect()
    }

    fn error(text: &str) -> String {
        parse_charms(text, 2).err().unwrap().to_string()
    }

    // Copied from the export box of the web simulator.
    #[test]
    fn reads_an_export() {
        let text = "攻撃,2,見切り,1,2,1,0\n弱点特効,1,,0,3,0,0\nＫＯ術,1,,0,4,0,0";
        let expected = ["攻撃2,見切り1,2-1-0", "弱点特効1,3-0-0", "ＫＯ術1,4-0-0"];
        assert_eq!(read(text), expected);
        // The same through a file saved on Windows.
        let file = format!("\u{feff}{}\r\n\r\n", text.replace('\n', "\r\n"));
        assert_eq!(read(&file), expected);
    }

    #[test]
    fn unused_skills_are_skipped() {
        assert_eq!(read("攻撃,1,,,0,0,0"), ["攻撃1,0-0-0"]);
        assert_eq!(read("攻撃,0,見切り,2,1,0,0"), ["見切り2,1-0-0"]);
        assert_eq!(read(",0,,0,4,1,1"), ["4-1-1"]);
    }

    #[test]
    fn bad_lines_are_named() {
        assert!(error("").contains("有効な行がありません"));
        assert!(error("\n,,,,,,\n").contains("有効な行がありません"));
        let good = "攻撃,1,,0,0,0,0\n";
        for (line, reason) in [
            ("攻撃,1,,0,0,0", "6列"),
            ("攻撃,1,見切り,1,,0,1,0,0,0,0,0", "12列"),
            ("攻撃,x,,0,0,0,0", "スキル値"),
            ("攻撃,-1,,0,0,0,0", "スキル値"),
            ("攻撃,2147483647,,0,0,0,0", "スキル値"),
            ("攻撃,,,0,0,0,0", "スキル値"),
            (",3,,0,0,0,0", "スキル名が空"),
            ("攻撃,1,攻撃,2,0,0,0", "重複"),
            ("攻撃,1,,0,5,0,0", "スロット"),
            ("攻撃,1,,0,,0,0", "スロット"),
        ] {
            let message = error(&format!("{good}{line}\n"));
            assert!(message.contains("2行目"), "{message}");
            assert!(message.contains(reason), "{message}");
        }
        let two = parse_charms("攻撃,1,見切り,1,0,0,0", 1).err().unwrap();
        assert!(two.to_string().contains("設定値1"));
    }

    #[test]
    fn same_charms_keep_their_ids() {
        let text = "攻撃,1,,0,1,0,0\n攻撃,1,,0,1,0,0\n見切り,1,,0,0,0,0\n";
        let old = parse_charms(text, 2).unwrap();
        let mut new = parse_charms("攻撃,1,,0,1,0,0\n攻撃,2,,0,1,0,0\n", 2).unwrap();
        let added = new[1].name.clone();
        keep_ids(&old, &mut new, |name| name == old[1].name);
        assert_eq!(new[0].name, old[1].name);
        assert_eq!(new[1].name, added);
    }
}
