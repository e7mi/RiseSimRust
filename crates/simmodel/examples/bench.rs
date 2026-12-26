// Representative search benchmark: cargo run --release -p simmodel --example bench
use simmodel::job::{Job, JobOutput};
use simmodel::model::*;
use simmodel::simulator::Simulator;
use std::path::Path;
use std::time::Instant;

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

fn run(name: &str, job: impl FnOnce() -> Job) {
    let start = Instant::now();
    let count = match job().wait().expect("search thread").output {
        JobOutput::Search { searcher, .. } => searcher.result_sets.len(),
        JobOutput::Extra(skills) => skills.len(),
        JobOutput::Pattern(sets) => sets.len(),
    };
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    println!("{name}: {count} results in {ms:.2} ms");
}

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let dst = std::env::temp_dir().join(format!("risesim_bench_{}", std::process::id()));
    copy_dir(&src, &dst);
    let sim = Simulator::load(&dst).expect("load");

    let mut attack = SearchCondition {
        sex: Sex::Male,
        ..Default::default()
    };
    attack.add_skill(Skill::new("攻撃", 7));
    attack.add_skill(Skill::new("見切り", 5));
    run("attack, 10 sets", || sim.start_search(attack.clone(), 10));

    let mut resist = SearchCondition {
        def: Some(600),
        fire: Some(5),
        water: Some(0),
        thunder: Some(0),
        ice: Some(0),
        dragon: Some(0),
        ..Default::default()
    };
    resist.add_skill(Skill::new("攻撃", 3));
    run("resistances, 5 sets", || sim.start_search(resist, 5));

    attack.weapon_slot1 = 2;
    attack.weapon_slot2 = 1;
    run("extra skills", || sim.start_extra_search(attack));
    let _ = std::fs::remove_dir_all(&dst);
}
