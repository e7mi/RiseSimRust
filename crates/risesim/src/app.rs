// The window: tabs, status bar, questions, and the search that runs in the background.
// What the tabs share is in `Core`; each tab keeps its own input.
use crate::grid::{Cell, GridEvent};
use crate::settings::{self, Settings};
use crate::tabs::*;
use crate::widgets::{install_fonts, install_style};
use eframe::egui::{self, ThemePreference};
use simmodel::charm_import::CharmImport;
use simmodel::config::ViewConfig;
use simmodel::job::{Job, JobOutput, JobResult, JobState};
use simmodel::model::*;
use simmodel::simulator::Simulator;
use simmodel::SimResult;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Skill,
    Result,
    Clude,
    Charm,
    Aug,
    Ideal,
    MySet,
    License,
}

pub const TABS: [(Tab, &str); 8] = [
    (Tab::Skill, "スキル選択"),
    (Tab::Result, "検索結果"),
    (Tab::Clude, "除外・固定設定"),
    (Tab::Charm, "護石設定"),
    (Tab::Aug, "傀異錬成設定"),
    (Tab::Ideal, "理想錬成設定"),
    (Tab::MySet, "マイセット"),
    (Tab::License, "ライセンス・謝辞"),
];

// What happens after a question is answered with yes.
pub enum Action {
    ResetCondition,
    ClearCludes,
    DeleteCondition(SearchCondition),
    SearchPattern(EquipSet),
    DeleteCharm(String),
    ImportCharms(CharmImport),
    DeleteAugmentation(Augmentation),
    DeleteIdeal(IdealAugmentation),
    DeleteMySet(EquipSet),
}

struct Question {
    title: &'static str,
    message: String,
    // None only tells something.
    action: Option<Action>,
    focused: bool,
}

pub struct Core {
    pub sim: Simulator,
    pub view: ViewConfig,
    pub data_dir: PathBuf,
    pub tab: Tab,
    pub status: String,
    pub results: Vec<EquipSet>,
    // There may be more results than shown.
    pub remaining: bool,
    // Whether `results` are those of a search, even if there are none.
    pub searched: bool,
    pub extra: Vec<Skill>,
    // Grow when the registered data or the results change, so tabs rebuild their tables.
    pub data_version: u64,
    pub result_version: u64,
    pub extra_version: u64,
    // Skills and weapon slots of a my set, on their way to the search condition.
    pub to_condition: Option<(Vec<Skill>, String)>,
    limit: i32,
    job: Option<Job>,
    question: Option<Question>,
}

impl Core {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    // Reports a change to the registered data, or why it failed.
    pub fn report<T>(&mut self, result: SimResult<T>, done: impl Into<String>) -> Option<T> {
        match result {
            Ok(value) => {
                self.data_version += 1;
                self.status = done.into();
                Some(value)
            }
            Err(error) => {
                self.status = format!("保存エラー：{error}");
                None
            }
        }
    }

    pub fn ask(&mut self, title: &'static str, message: String, action: Action) {
        self.show_question(title, message, Some(action));
    }

    pub fn tell(&mut self, title: &'static str, message: String) {
        self.show_question(title, message, None);
    }

    fn show_question(&mut self, title: &'static str, message: String, action: Option<Action>) {
        self.question = Some(Question {
            title,
            message,
            action,
            focused: false,
        });
    }

    pub fn start_search(&mut self, condition: SearchCondition, limit: i32) {
        if limit <= 0 {
            self.status = "頑張り度は 1 以上を指定してください".to_string();
            return;
        }
        self.limit = limit;
        self.start(self.sim.start_search(condition, limit), "検索開始・・・");
    }

    pub fn start_search_more(&mut self) {
        match self.sim.start_search_more(self.limit) {
            Some(job) => self.start(job, "もっと検索開始・・・"),
            None => self.remaining = false,
        }
    }

    pub fn start_extra_search(&mut self, condition: SearchCondition) {
        let job = self.sim.start_extra_search(condition);
        self.start(job, "追加スキル検索開始・・・");
    }

    fn start_pattern_search(&mut self, set: EquipSet) {
        match self.sim.start_pattern_search(set) {
            Some(job) => self.start(job, "錬成パターン検索開始・・・"),
            None => self.status = "先に検索してください".to_string(),
        }
    }

    pub fn ask_pattern_search(&mut self, set: &EquipSet) {
        const TITLE: &str = "錬成パターン検索";
        let armors = [&set.head, &set.body, &set.arm, &set.waist, &set.leg];
        let count: i32 = armors.iter().flat_map(|e| e.generic_skills).sum();
        let time = match count {
            ..=0 => {
                let message = "錬成スキルの枠がないので計算できません。";
                self.tell(TITLE, message.to_string());
                return;
            }
            1 | 2 => {
                self.start_pattern_search(set.clone());
                return;
            }
            3 => "錬成スキルの枠が多いので少し時間がかかります。",
            _ => "錬成スキルの枠が多いのでかなり時間がかかります。",
        };
        let message = format!("{time}\nよろしいですか？");
        self.ask(TITLE, message, Action::SearchPattern(set.clone()));
    }

    fn start(&mut self, job: Job, status: &str) {
        self.job = Some(job);
        self.status = status.to_string();
    }

    fn poll_job(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        match job.poll() {
            JobState::Running => {}
            JobState::Done(result) => {
                self.job = None;
                self.finish_job(result);
            }
            JobState::Lost => {
                self.job = None;
                self.remaining = false;
                self.status = "検索エラー：検索スレッドが異常終了しました".to_string();
            }
        }
    }

    fn finish_job(&mut self, result: JobResult) {
        let done = match result.output {
            JobOutput::Search { searcher, all } => {
                let skills = searcher.condition.skills.clone();
                let sets = self.sim.adopt_searcher(*searcher);
                self.show_results(sets, result.canceled || !all);
                let done = format!("検索完了：{}件", self.results.len());
                let recent = self.sim.update_recent_skill(&skills);
                if self.report(recent, "").is_none() {
                    return;
                }
                done
            }
            JobOutput::Pattern(sets) => {
                self.show_results(sets, false);
                format!("錬成パターン検索：{}件", self.results.len())
            }
            JobOutput::Extra(skills) => {
                self.extra = skills;
                self.extra_version += 1;
                "追加スキル検索完了".to_string()
            }
        };
        self.status = if result.canceled {
            "処理中断：中断時の検索状態を表示します".to_string()
        } else {
            done
        };
    }

    fn show_results(&mut self, sets: Vec<EquipSet>, remaining: bool) {
        self.results = sets;
        self.remaining = remaining;
        self.searched = true;
        self.result_version += 1;
        self.tab = Tab::Result;
    }

    // Drops results with equipment that was changed or deleted. Going on from the last
    // search would bring it back.
    pub fn drop_stale_results(&mut self) {
        let masters = &self.sim.masters;
        let count = self.results.len();
        self.results.retain(|set| {
            let equips = set.existing_equips_without_decos();
            let same = |equip: &&Equipment| masters.get_equip_by_name(&equip.name, true) == **equip;
            equips.iter().all(same)
        });
        self.sim.forget_search();
        self.remaining = false;
        if self.results.len() != count {
            self.result_version += 1;
        }
    }

    // Handles the exclude and include boxes and buttons of every tab.
    pub fn set_clude(&mut self, event: GridEvent) {
        let (name, value) = match &event {
            GridEvent::Exclude(name, value) | GridEvent::Include(name, value) => (name, *value),
            _ => return,
        };
        let disp = self.sim.masters.get_equip_by_name(name, true).disp_name();
        let (result, done) = match event {
            _ if !value => (self.sim.delete_clude(name), "除外・固定解除完了"),
            GridEvent::Exclude(..) => (self.sim.add_exclude(name).map(|_| ()), "除外登録完了"),
            _ => (self.sim.add_include(name).map(|_| ()), "固定登録完了"),
        };
        self.report(result, format!("{done}：{disp}"));
    }
}

pub struct App {
    core: Core,
    settings: Settings,
    // The settings as they are in the file.
    saved: Settings,
    skill: SkillTab,
    result: ResultTab,
    clude: CludeTab,
    charm: CharmTab,
    aug: AugTab,
    ideal: IdealTab,
    myset: MySetTab,
    license: LicenseTab,
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        sim: Simulator,
        view: ViewConfig,
        data_dir: PathBuf,
        status: String,
    ) -> App {
        install_style(ctx);
        install_fonts(ctx);
        let settings = settings::load(&data_dir);
        let core = Core {
            sim,
            view,
            data_dir,
            tab: Tab::Skill,
            status,
            results: Vec::new(),
            remaining: false,
            searched: false,
            extra: Vec::new(),
            data_version: 1,
            result_version: 1,
            extra_version: 0,
            to_condition: None,
            limit: 0,
            job: None,
            question: None,
        };
        let mut app = App {
            skill: SkillTab::new(&core),
            result: ResultTab::new(),
            clude: CludeTab::new(),
            charm: CharmTab::new(&core),
            aug: AugTab::new(&core),
            ideal: IdealTab::new(&core),
            myset: MySetTab::new(),
            license: LicenseTab::new(),
            core,
            saved: settings.clone(),
            settings,
        };
        ctx.set_theme(app.settings.theme());
        if app.core.view.use_saved_column_indexes {
            let settings = &app.settings;
            for (grid, order) in [
                (&mut app.result.grid, &settings.simulator_columns),
                (&mut app.aug.grid, &settings.augmentation_columns),
                (&mut app.myset.grid, &settings.myset_columns),
            ] {
                if let Some(order) = order {
                    grid.set_order(order);
                }
            }
        }
        app
    }

    fn save_settings(&mut self) {
        // Another tab may be in the middle of a drag, so orders are compared, not tracked.
        if self.core.view.use_saved_column_indexes {
            let order = |grid: &crate::grid::Grid| Some(grid.order().to_vec());
            self.settings.simulator_columns = order(&self.result.grid);
            self.settings.augmentation_columns = order(&self.aug.grid);
            self.settings.myset_columns = order(&self.myset.grid);
        }
        if self.settings == self.saved {
            return;
        }
        if let Err(error) = settings::save(&self.core.data_dir, &self.settings) {
            self.core.status = format!("保存エラー：{error}");
        }
        self.saved = self.settings.clone();
    }

    fn act(&mut self, action: Action) {
        let core = &mut self.core;
        match action {
            Action::ResetCondition => self.skill.reset(),
            Action::ClearCludes => {
                let result = core.sim.delete_all_clude();
                core.report(result, "固定・除外の全解除完了");
            }
            Action::DeleteCondition(condition) => {
                let result = core.sim.delete_my_condition(&condition);
                let done = format!("マイ検索条件削除完了：{}", condition.disp_name);
                core.report(result, done);
            }
            Action::SearchPattern(set) => core.start_pattern_search(set),
            Action::DeleteCharm(name) => {
                let disp = core.sim.masters.get_equip_by_name(&name, true).disp_name();
                let result = core.sim.delete_charm(&name);
                if core
                    .report(result, format!("護石削除完了：{disp}"))
                    .is_some()
                {
                    core.drop_stale_results();
                }
            }
            Action::ImportCharms(import) => {
                let count = import.charms.len();
                let result = core.sim.import_charms(import.charms);
                if let Some(summary) = core.report(result, "") {
                    core.drop_stale_results();
                    core.status = format!("護石インポート完了：{count}件");
                    for (removed, label) in [
                        (summary.removed_my_sets, "マイセット"),
                        (summary.removed_cludes, "除外・固定"),
                    ] {
                        if removed > 0 {
                            core.status += &format!("、{label}{removed}件を削除");
                        }
                    }
                }
            }
            Action::DeleteAugmentation(aug) => {
                let result = core.sim.delete_augmentation(&aug);
                let done = format!("錬成防具削除完了：{}", aug.disp_name);
                if core.report(result, done).is_some() {
                    core.drop_stale_results();
                }
            }
            Action::DeleteIdeal(ideal) => {
                let result = core.sim.delete_ideal_augmentation(&ideal);
                let done = format!("理想錬成削除完了：{}", ideal.disp_name);
                if core.report(result, done).is_some() {
                    core.drop_stale_results();
                }
            }
            Action::DeleteMySet(set) => {
                let result = core.sim.delete_myset(&set);
                core.report(result, format!("マイセット削除完了：{}", set.name));
            }
        }
    }

    fn draw_question(&mut self, ctx: &egui::Context) {
        let Some(question) = &mut self.core.question else {
            return;
        };
        // Modal, so that nothing behind can change what the question is about.
        let mut answer = None;
        let id = egui::Id::unique("question");
        let response = egui::Modal::new(id).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading(question.title);
            ui.label(&question.message);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let size = egui::vec2(90.0, 28.0);
                if question.action.is_some() {
                    let yes = ui.add_sized(size, egui::Button::new("はい"));
                    answer = yes.clicked().then_some(true);
                }
                let no = if question.action.is_some() {
                    "いいえ"
                } else {
                    "OK"
                };
                let no = ui.add_sized(size, egui::Button::new(no));
                if !std::mem::replace(&mut question.focused, true) {
                    no.request_focus();
                }
                if no.clicked() {
                    answer = Some(false);
                }
            });
        });
        if response.should_close() {
            answer = answer.or(Some(false));
        }
        if let Some(yes) = answer {
            let question = self.core.question.take();
            if let Some(action) = question.and_then(|q| q.action).filter(|_| yes) {
                self.act(action);
            }
        }
    }

    fn draw_tab_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, name) in TABS {
                let name = egui::RichText::new(name).size(15.0);
                ui.selectable_value(&mut self.core.tab, tab, name);
            }
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| {
                ui.menu_button("表示", |ui| {
                    for (theme, name) in [
                        (ThemePreference::System, "Windows の設定に合わせる"),
                        (ThemePreference::Light, "ライト"),
                        (ThemePreference::Dark, "ダーク"),
                    ] {
                        let chosen = self.settings.theme() == theme;
                        if ui.radio(chosen, name).clicked() {
                            self.settings.set_theme(theme);
                            ui.ctx().set_theme(theme);
                            ui.close();
                        }
                    }
                });
            });
        });
    }

    fn draw_status(&mut self, ui: &mut egui::Ui) {
        let right = egui::Layout::right_to_left(egui::Align::Center);
        ui.with_layout(right, |ui| {
            if let Some(job) = &self.core.job {
                if ui.button("処理中断").clicked() {
                    job.cancel();
                }
                match job.progress() {
                    Some(done) => {
                        let bar = egui::ProgressBar::new(done).desired_width(200.0);
                        ui.add(bar.show_percentage());
                    }
                    None => {
                        ui.spinner();
                    }
                }
            }
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.with_layout(left, |ui| {
                ui.add(egui::Label::new(&self.core.status).truncate());
            });
        });
    }

    fn draw_page(&mut self, ui: &mut egui::Ui) {
        let core = &mut self.core;
        if core.busy() && core.tab != Tab::License {
            ui.disable();
        }
        match core.tab {
            Tab::Skill => self.skill.show(core, ui),
            Tab::Result => self.result.show(core, ui),
            Tab::Clude => self.clude.show(core, ui),
            Tab::Charm => self.charm.show(core, ui),
            Tab::Aug => self.aug.show(core, ui),
            Tab::Ideal => self.ideal.show(core, ui),
            Tab::MySet => self.myset.show(core, ui),
            Tab::License => self.license.show(ui, &core.data_dir),
        }
        self.charm.show_paste(core, ui.ctx());
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.core.poll_job();
        if self.core.busy() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        egui::Panel::top("tabs").show(ui, |ui| self.draw_tab_bar(ui));
        egui::Panel::bottom("status")
            .exact_size(36.0)
            .show(ui, |ui| self.draw_status(ui));
        egui::CentralPanel::default().show(ui, |ui| self.draw_page(ui));
        self.draw_question(&ctx);
        if !ctx.input(|input| input.pointer.any_down()) {
            self.save_settings();
        }
    }
}

// Tables show text only in most columns.
pub fn texts(texts: impl IntoIterator<Item = String>) -> Vec<Cell> {
    texts.into_iter().map(Cell::Text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;
    use crate::data::tests::{temp_dir, TempDir};
    use egui::{accesskit, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect};

    // The app without a window. Every step draws a few frames.
    struct Screen {
        app: App,
        ctx: egui::Context,
        size: egui::Vec2,
        // Name and place of everything a screen reader would find.
        names: Vec<(String, Rect)>,
        _dir: TempDir,
    }

    impl Screen {
        fn new() -> Screen {
            let dir = temp_dir();
            data::deploy_embedded(&dir.0).unwrap();
            let sim = Simulator::load(&dir.0).unwrap();
            let view = ViewConfig::load(&dir.0).unwrap();
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let app = App::new(&ctx, sim, view, dir.0.clone(), String::new());
            let mut screen = Screen {
                app,
                ctx,
                size: vec2(1280.0, 860.0),
                names: Vec::new(),
                _dir: dir,
            };
            screen.frames(vec![]);
            screen
        }

        // Focus and popups take effect a frame later.
        fn frames(&mut self, events: Vec<Event>) {
            for events in [events, vec![], vec![]] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                    events,
                    ..Default::default()
                };
                let mut frame = eframe::Frame::_new_kittest();
                let app = &mut self.app;
                let mut output = self
                    .ctx
                    .run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
                // egui insists that textures nobody draws are given up on purpose.
                output.textures_delta.clear();
                let update = output.platform_output.accesskit_update;
                let nodes = update.map_or(Vec::new(), |update| update.nodes);
                let named = |(_, node): &(accesskit::NodeId, accesskit::Node)| {
                    let name = node.label().or(node.value())?.to_string();
                    let b = node.bounds()?;
                    let min = pos2(b.x0 as f32, b.y0 as f32);
                    Some((
                        name,
                        Rect::from_min_max(min, pos2(b.x1 as f32, b.y1 as f32)),
                    ))
                };
                self.names = nodes.iter().filter_map(named).collect();
            }
        }

        fn find(&self, name: &str) -> Option<Rect> {
            let mut names = self.names.iter();
            names
                .find(|(known, _)| known == name)
                .map(|(_, rect)| *rect)
        }

        fn press(&mut self, name: &str) {
            let Some(rect) = self.find(name) else {
                panic!("no {name} in {:?}", self.names);
            };
            self.click(rect.center());
        }

        fn click(&mut self, pos: Pos2) {
            self.frames(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frames(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }

        fn key(&mut self, key: Key) {
            for pressed in [true, false] {
                self.frames(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }

        fn wait(&mut self) {
            while self.app.core.busy() {
                std::thread::sleep(Duration::from_millis(1));
                self.app.core.poll_job();
            }
            self.frames(vec![]);
        }

        fn import(&mut self, text: &str) {
            let charms = self.app.core.sim.read_charms(text).unwrap();
            self.app.act(Action::ImportCharms(charms));
        }
    }

    fn set_with(charm: &Equipment) -> EquipSet {
        EquipSet {
            charm: charm.clone(),
            ..Default::default()
        }
    }

    #[test]
    fn every_tab_draws_at_every_size_and_theme() {
        let mut screen = Screen::new();
        screen.import("攻撃,1,,0,1,0,0\n");
        let set = set_with(&screen.app.core.sim.masters.charms[0]);
        screen.app.core.sim.add_myset(set.clone()).unwrap();
        screen.app.core.show_results(vec![set], true);
        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            screen.ctx.set_theme(theme);
            for size in [vec2(1280.0, 860.0), vec2(1000.0, 640.0), vec2(200.0, 100.0)] {
                screen.size = size;
                for (tab, _) in TABS {
                    screen.app.core.tab = tab;
                    screen.frames(vec![]);
                }
            }
        }
    }

    #[test]
    fn a_skill_is_picked_and_searched() {
        let mut screen = Screen::new();
        screen.press("攻撃");
        screen.press("攻撃 Lv7");
        let skills = screen.app.skill.skills(&screen.app.core);
        assert_eq!((skills[0].name.as_str(), skills[0].level), ("攻撃", 7));
        screen.press("検索する");
        screen.wait();
        assert_eq!(screen.app.core.tab, Tab::Result);
        assert_eq!(screen.app.core.results.len(), 10);
        assert_eq!(screen.app.core.sim.masters.recent_skill_names, ["攻撃"]);
        let sets = screen.app.core.results.clone();
        assert_eq!(screen.app.result.detail(), Some(&sets[0]));

        // Arrow keys move the selection of the table that was clicked last.
        let row = screen.find(&sets[0].maxdef().to_string()).unwrap();
        screen.click(pos2(row.left() + 20.0, row.center().y));
        screen.key(Key::ArrowDown);
        assert_eq!(screen.app.result.detail(), Some(&sets[1]));

        screen.press("もっと検索する");
        screen.wait();
        assert_eq!(screen.app.core.results.len(), 20);
        assert_eq!(screen.app.core.results[..10], sets[..]);
    }

    #[test]
    fn a_chosen_skill_goes_away_with_a_click() {
        let mut screen = Screen::new();
        screen.press("見切り");
        screen.press("見切り Lv3");
        screen.press("見切り Lv3  ×");
        assert!(screen.app.skill.skills(&screen.app.core).is_empty());
        assert!(screen.find("見切り Lv3  ×").is_none());
    }

    #[test]
    fn charms_are_pasted_and_imported() {
        let mut screen = Screen::new();
        screen.press("護石設定");
        screen.press("護石インポート");
        let text = "攻撃,2,見切り,1,2,1,0\n弱点特効,1,,0,3,0,0\n";
        screen.frames(vec![Event::Paste(text.to_string())]);
        assert_eq!(screen.app.charm.pasted(), Some(text));
        screen.press("読み込む");
        assert!(screen.app.core.sim.masters.charms.is_empty());
        screen.press("はい");
        let charms = &screen.app.core.sim.masters.charms;
        assert_eq!(charms.len(), 2);
        assert_eq!(charms[0].disp_name(), "攻撃2,見切り1,2-1-0");
    }

    #[test]
    fn rows_move_only_while_the_table_is_not_sorted() {
        let mut screen = Screen::new();
        screen.import("攻撃,3,,0,1,0,0\n攻撃,2,,0,2,0,0\n攻撃,1,,0,3,0,0\n");
        screen.press("護石設定");
        let first = |screen: &Screen| screen.app.core.sim.masters.charms[0].disp_name();
        screen.press("攻撃Lv2");
        screen.press("上へ");
        assert_eq!(first(&screen), "攻撃2,2-0-0");
        screen.press("スキル1");
        screen.press("攻撃Lv3");
        screen.press("上へ");
        assert_eq!(first(&screen), "攻撃2,2-0-0");
    }

    #[test]
    fn skill_names_are_completed_while_typing() {
        let mut screen = Screen::new();
        screen.press("護石設定");
        let slots = screen.find("スロット").unwrap();
        // The two fields are above the slots, 32 points apart.
        let first = pos2(slots.left() + 60.0, slots.center().y - 64.0);
        screen.click(first);
        screen.frames(vec![Event::Text("見切".to_string())]);
        screen.key(Key::ArrowDown);
        screen.key(Key::Enter);
        assert_eq!(screen.app.charm.input()[0], ("見切り".to_string(), 7));

        screen.click(first + vec2(0.0, 32.0));
        screen.frames(vec![Event::Text("ＫＯ".to_string())]);
        screen.press("ＫＯ術");
        assert_eq!(screen.app.charm.input()[1], ("ＫＯ術".to_string(), 3));
    }

    #[test]
    fn cludes_are_cleared_only_after_a_question() {
        let mut screen = Screen::new();
        let name = screen.app.core.sim.masters.heads[0].name.clone();
        screen.app.core.sim.add_exclude(&name).unwrap();
        screen.press("除外・固定設定");
        screen.press("除外・固定を全て解除");
        assert_eq!(screen.app.core.sim.masters.cludes.len(), 1);
        screen.press("はい");
        assert!(screen.app.core.sim.masters.cludes.is_empty());
    }

    #[test]
    fn questions_start_at_no_and_block_the_rest() {
        let mut screen = Screen::new();
        let set = EquipSet::default();
        screen.app.core.sim.add_myset(set.clone()).unwrap();
        for left in [1, 0] {
            let action = Action::DeleteMySet(set.clone());
            screen.app.core.ask("t", "m".to_string(), action);
            screen.frames(vec![]);
            if left == 0 {
                screen.key(Key::Tab);
            }
            screen.key(Key::Enter);
            assert!(screen.app.core.question.is_none());
            assert_eq!(screen.app.core.sim.masters.my_sets.len(), left);
        }
        let action = Action::ResetCondition;
        screen.app.core.ask("t", "m".to_string(), action);
        screen.frames(vec![]);
        // A click outside answers no and does not reach the tab behind.
        screen.press("検索結果");
        assert!(screen.app.core.question.is_none());
        assert_eq!(screen.app.core.tab, Tab::Skill);
        screen.press("検索結果");
        assert_eq!(screen.app.core.tab, Tab::Result);
    }

    #[test]
    fn results_with_deleted_equipment_go_away() {
        let mut screen = Screen::new();
        screen.import("攻撃,3,見切り,3,4,0,0\n弱点特効,1,,0,0,0,0\n");
        let core = &mut screen.app.core;
        let charms = core.sim.masters.charms.clone();
        let none = Equipment::default();
        let equips = charms.iter().chain([&none]);
        let sets = equips.map(set_with).collect();
        core.show_results(sets, true);
        let name = charms[0].name.clone();
        screen.app.act(Action::DeleteCharm(name));
        let core = &screen.app.core;
        assert_eq!(core.results.len(), 2);
        assert_eq!(core.results[0].charm.name, charms[1].name);
        assert!(!core.remaining);
        screen.frames(vec![]);
    }

    #[test]
    fn the_theme_is_chosen_and_kept() {
        let mut screen = Screen::new();
        for (name, dark) in [("ダーク", true), ("ライト", false)] {
            screen.press("表示");
            screen.press(name);
            screen.frames(vec![]);
            assert_eq!(screen.ctx.global_style().visuals.dark_mode, dark);
        }
        let saved = settings::load(&screen.app.core.data_dir);
        assert_eq!(saved.theme(), ThemePreference::Light);
    }
}
