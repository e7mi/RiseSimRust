// Searches running on their own thread, so a screen can stay responsive.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

use crate::model::*;
use crate::searcher::Searcher;
use crate::simulator::{search_extra_skill, search_generic_skill_pattern, Simulator};

pub enum JobOutput {
    Search {
        searcher: Box<Searcher>,
        // Every result was found.
        all: bool,
    },
    Extra(Vec<Skill>),
    Pattern(Vec<EquipSet>),
}

pub struct JobResult {
    pub output: JobOutput,
    pub canceled: bool,
}

pub enum JobState {
    Running,
    Done(JobResult),
    // The thread ended without a result.
    Lost,
}

pub struct Job {
    rx: Receiver<JobResult>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicUsize>,
    total: usize,
}

impl Job {
    fn spawn(
        total: usize,
        run: impl FnOnce(&AtomicBool, &AtomicUsize) -> JobOutput + Send + 'static,
    ) -> Job {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        let (flag, count) = (cancel.clone(), progress.clone());
        std::thread::spawn(move || {
            let output = run(&flag, &count);
            let canceled = flag.load(Ordering::SeqCst);
            let _ = tx.send(JobResult { output, canceled });
        });
        Job {
            rx,
            cancel,
            progress,
            total,
        }
    }

    pub fn poll(&self) -> JobState {
        match self.rx.try_recv() {
            Ok(result) => JobState::Done(result),
            Err(TryRecvError::Empty) => JobState::Running,
            Err(TryRecvError::Disconnected) => JobState::Lost,
        }
    }

    // Blocks until the search ends. None when its thread died.
    pub fn wait(self) -> Option<JobResult> {
        self.rx.recv().ok()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    // From 0 to 1, or None when the amount of work is unknown.
    pub fn progress(&self) -> Option<f32> {
        let done = self.progress.load(Ordering::Relaxed) as f32;
        (self.total > 0).then(|| (done / self.total as f32).clamp(0.0, 1.0))
    }
}

impl Simulator {
    pub fn start_search(&self, condition: SearchCondition, limit: i32) -> Job {
        let (masters, logic) = (self.masters.clone(), self.logic.clone());
        Job::spawn(0, move |cancel, _| {
            run_search(Searcher::new(masters, &logic, condition), limit, cancel)
        })
    }

    // Continues the last search. None when there is none.
    pub fn start_search_more(&mut self, limit: i32) -> Option<Job> {
        let searcher = self.searcher.take()?;
        Some(Job::spawn(0, move |cancel, _| {
            run_search(searcher, limit, cancel)
        }))
    }

    // Finds every skill level that still fits on top of a condition.
    pub fn start_extra_search(&self, condition: SearchCondition) -> Job {
        let (masters, logic) = (self.masters.clone(), self.logic.clone());
        let pool = self.pool.clone();
        Job::spawn(masters.skills.len(), move |cancel, progress| {
            let search = || search_extra_skill(&masters, &logic, &condition, cancel, progress);
            JobOutput::Extra(pool.install(search))
        })
    }

    // Finds other ways to spend the added skills of a set from the last search. None
    // when there is no such search.
    pub fn start_pattern_search(&self, set: EquipSet) -> Option<Job> {
        let condition = self.searcher.as_ref()?.condition.clone();
        let (masters, logic) = (self.masters.clone(), self.logic.clone());
        let pool = self.pool.clone();
        Some(Job::spawn(0, move |cancel, _| {
            let search =
                || search_generic_skill_pattern(&masters, &logic, &condition, &set, cancel);
            JobOutput::Pattern(pool.install(search))
        }))
    }

    // Keeps a finished search for `start_search_more` and returns its results.
    pub fn adopt_searcher(&mut self, searcher: Searcher) -> Vec<EquipSet> {
        let results = searcher.result_sets.clone();
        self.searcher = Some(searcher);
        results
    }

    // The last search still knows equipment that was changed or deleted since.
    pub fn forget_search(&mut self) {
        self.searcher = None;
    }
}

fn run_search(mut searcher: Searcher, limit: i32, cancel: &AtomicBool) -> JobOutput {
    let all = searcher.exec_search(limit, cancel);
    JobOutput::Search {
        searcher: Box::new(searcher),
        all,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_reaches_the_thread_and_is_reported() {
        let job = Job::spawn(4, |cancel, progress| {
            progress.fetch_add(1, Ordering::Relaxed);
            while !cancel.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
            JobOutput::Extra(Vec::new())
        });
        assert!(matches!(job.poll(), JobState::Running));
        job.cancel();
        let progress = job.progress.clone();
        assert!(job.wait().unwrap().canceled);
        assert_eq!(progress.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_dead_thread_is_reported() {
        let job = Job::spawn(0, |_, _| panic!("expected by the test"));
        assert_eq!(job.progress(), None);
        assert!(job.wait().is_none());
    }
}
