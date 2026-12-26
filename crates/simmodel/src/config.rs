use crate::csv_util::{read_csv_text, CsvTable};
use crate::model::Sex;
use crate::SimResult;
use std::path::Path;

const MIN_AUGMENTATION_SKILL_COUNT: i32 = 5;

// C# LogicConfig.cs 相当。インスタンス化せず Simulator ごとに保持する。
#[derive(Debug, Clone)]
pub struct LogicConfig {
    pub max_recent_skill_count: i32,
    pub max_equip_skill_count: i32,
    pub max_deco_skill_count: i32,
    pub max_charm_skill_count: i32,
    pub max_augmentation_skill_count: i32,
    pub max_augmentation_skill_count_actual: i32,
    pub max_degree_of_parallelism: i32,
    pub furai_name: String,
    pub default_my_set_name: String,
}

impl LogicConfig {
    pub fn load(data_root: &Path) -> SimResult<Self> {
        // C# は conf/logicConfig.csv (小文字) だが Windows の大文字小文字非区別で
        // LogicConfig.csv を読んでいる。両方を試す。
        let mut text = read_csv_text(&data_root.join("conf").join("LogicConfig.csv"))?;
        if text.is_empty() {
            text = read_csv_text(&data_root.join("conf").join("logicConfig.csv"))?;
        }
        let mut cfg = LogicConfig {
            max_recent_skill_count: 20,
            max_equip_skill_count: 5,
            max_deco_skill_count: 2,
            max_charm_skill_count: 2,
            max_augmentation_skill_count: 7,
            max_augmentation_skill_count_actual: 7,
            max_degree_of_parallelism: 4,
            furai_name: "風雷合一".to_string(),
            default_my_set_name: "マイセット".to_string(),
        };
        if text.is_empty() {
            return Ok(cfg);
        }
        let table = CsvTable::parse(&text)?;
        for row in &table.rows {
            cfg.max_recent_skill_count = table.config_int(row, "最近使ったスキルの記憶容量", 20);
            cfg.max_equip_skill_count = table.config_int(row, "防具のスキル最大個数", 5);
            cfg.max_deco_skill_count = table.config_int(row, "装飾品のスキル最大個数", 2);
            cfg.max_charm_skill_count = table.config_int(row, "護石のスキル最大個数", 2).max(1);
            cfg.max_augmentation_skill_count =
                table.config_int(row, "傀異錬成防具のスキル最大個数", 7);
            if cfg.max_augmentation_skill_count < MIN_AUGMENTATION_SKILL_COUNT {
                cfg.max_augmentation_skill_count = MIN_AUGMENTATION_SKILL_COUNT;
            }
            cfg.max_augmentation_skill_count_actual = cfg.max_augmentation_skill_count;
            cfg.max_degree_of_parallelism = table.config_int(row, "最大並列処理数", 4);
        }
        Ok(cfg)
    }
}

// C# RiseSim/Config/ViewConfig.cs 相当。
#[derive(Debug, Clone)]
pub struct ViewConfig {
    pub max_slot_size: i32,
    pub default_limit: String,
    pub no_skill_name: String,
    pub default_sex: Sex,
    pub use_saved_column_indexes: bool,
}

impl ViewConfig {
    pub fn load(data_root: &Path) -> SimResult<Self> {
        let text = read_csv_text(&data_root.join("conf").join("viewConfig.csv"))?;
        let mut cfg = ViewConfig {
            max_slot_size: 4,
            default_limit: "100".to_string(),
            no_skill_name: "スキル選択".to_string(),
            default_sex: Sex::Male,
            use_saved_column_indexes: true,
        };
        if text.is_empty() {
            return Ok(cfg);
        }
        let table = CsvTable::parse(&text)?;
        for row in &table.rows {
            cfg.max_slot_size = table.config_int(row, "スロットの最大の大きさ", 4);
            cfg.default_limit = table
                .config_int(row, "デフォルトの頑張り度", 100)
                .to_string();
            cfg.no_skill_name = table.config_str(row, "スキル未選択時の表示", "スキル選択");
            let sex_str = table.config_str(row, "性別の初期値", "男性");
            let mut def_sex = Sex::from_str_ja(&sex_str);
            if def_sex == Sex::All {
                // 指定が不正な場合、ひとまず男性とする
                def_sex = Sex::Male;
            }
            cfg.default_sex = def_sex;
            cfg.use_saved_column_indexes =
                table.config_str(row, "グリッドの列順保存有無", "有") == "有";
        }
        Ok(cfg)
    }
}
