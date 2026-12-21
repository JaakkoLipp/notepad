use std::time::Duration;

use chrono::Local;
use gpui_kit::*;

use super::{SORTING, Workspace};
use crate::agent::{self, Event};
use crate::jobs::is_due;
use crate::store::{Job, STAMP};

impl Workspace {
    pub(super) fn background(&mut self, label: &str, prompt: &str, cx: &mut Context<Self>) -> Task<Result<(), String>> {
        self.busy.push(label.to_string());
        self.error = None;
        cx.notify();
        let events = agent::start(&self.cfg, &(agent::header(&self.cfg) + prompt), None);
        cx.spawn(async move |_, _| {
            let mut result = Err("the run ended without a result".to_string());
            while let Ok(event) = events.recv().await {
                if let Event::Done(done) = event {
                    result = done;
                }
            }
            result
        })
    }

    pub(super) fn finish(&mut self, label: &str, result: &Result<(), String>, cx: &mut Context<Self>) {
        if let Some(ix) = self.busy.iter().position(|b| b == label) {
            self.busy.remove(ix);
        }
        if let Err(e) = result {
            self.error = Some(format!("{label}: {e}").into());
        }
        self.reload(cx);
    }

    pub(super) fn arm_sorting(&mut self, cx: &mut Context<Self>) {
        self.sort_timer = Some(cx.spawn(async |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            this.update(cx, |this, cx| {
                this.sort_timer = None;
                this.sort_journal(cx);
            })
            .ok();
        }));
    }

    /// Whether a sorting run is under way or about to start.
    pub(super) fn sorting(&self) -> bool {
        self.sorting || self.sort_timer.is_some()
    }

    pub(super) fn sort_journal(&mut self, cx: &mut Context<Self>) {
        if self.sorting {
            self.sort_again = true;
            return;
        }
        self.sorting = true;
        let run = self.background(SORTING, agent::SORT_PROMPT, cx);
        cx.spawn(async move |this, cx| {
            let result = run.await;
            this.update(cx, |this, cx| {
                this.sorting = false;
                this.finish(SORTING, &result, cx);
                if std::mem::take(&mut this.sort_again) {
                    this.sort_journal(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn run_due_jobs(&mut self, cx: &mut Context<Self>) {
        let now = Local::now().naive_local();
        let due: Vec<Job> = self.jobs.iter().filter(|j| is_due(j, now)).cloned().collect();
        for job in due {
            self.run_job(job, cx);
        }
    }

    pub(super) fn run_job(&mut self, job: Job, cx: &mut Context<Self>) {
        if !self.running_jobs.insert(job.id) {
            return;
        }
        let label = format!("Running ‘{}’", job.name);
        let run = self.background(&label, &job.prompt, cx);
        cx.spawn(async move |this, cx| {
            let result = run.await;
            this.update(cx, |this, cx| {
                let at = Local::now().format(STAMP).to_string();
                let recorded = this.store.record_run(job.id, &at, result.as_ref().err().map_or("ok", String::as_str));
                this.report(recorded);
                this.running_jobs.remove(&job.id);
                this.finish(&label, &result, cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn remove_job(&mut self, id: i64, cx: &mut Context<Self>) {
        let removed = self.store.remove_job(id);
        self.report(removed);
        self.reload(cx);
    }
}
