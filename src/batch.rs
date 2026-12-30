use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::engine::runner::{RunningTask, plan};
use crate::engine::task::{Outcome, TaskRequest};
use crate::engine::verifier::{Format, ProbeResult, Verifier};

#[derive(Clone, Debug)]
pub enum BatchEvent {
    Started {
        index: usize,
    },
    Progress {
        index: usize,
        attempts: u64,
        total: u128,
        elapsed_ms: u64,
    },
    Finished {
        index: usize,
        outcome: Outcome,
        format: String,
        elapsed_ms: u64,
    },
}

pub fn spawn_batch(
    paths: Vec<PathBuf>,
    request: TaskRequest,
    stop: Arc<AtomicBool>,
    tx: Sender<BatchEvent>,
) {
    std::thread::spawn(move || {
        for (index, path) in paths.into_iter().enumerate() {
            if stop.load(Ordering::Acquire) {
                break;
            }
            tx.send(BatchEvent::Started { index }).ok();
            let Some(format) = Format::from_path(&path) else {
                tx.send(BatchEvent::Finished {
                    index,
                    outcome: Outcome::Error {
                        message: "不支持的文件类型".into(),
                        attempts: 0,
                        elapsed_ms: 0,
                    },
                    format: "?".into(),
                    elapsed_ms: 0,
                })
                .ok();
                continue;
            };
            let started = Instant::now();
            let probe_path = path.clone();
            let probe = std::thread::spawn(move || {
                let v = Verifier::new(&probe_path, format)?;
                Ok::<ProbeResult, String>(v.probe())
            })
            .join()
            .unwrap_or_else(|_| Err("分析线程崩溃".into()));

            match probe {
                Ok(ProbeResult::Encrypted) => {}
                Ok(ProbeResult::Unencrypted) => {
                    let ms = started.elapsed().as_millis() as u64;
                    tx.send(BatchEvent::Finished {
                        index,
                        outcome: Outcome::Exhausted {
                            attempts: 0,
                            elapsed_ms: ms,
                        },
                        format: format.label().into(),
                        elapsed_ms: ms,
                    })
                    .ok();
                    continue;
                }
                Ok(ProbeResult::Invalid(msg)) | Err(msg) => {
                    tx.send(BatchEvent::Finished {
                        index,
                        outcome: Outcome::Error {
                            message: msg,
                            attempts: 0,
                            elapsed_ms: 0,
                        },
                        format: format.label().into(),
                        elapsed_ms: 0,
                    })
                    .ok();
                    continue;
                }
            }

            let task_plan = match plan(request.clone(), &path, format) {
                Ok(p) => p,
                Err(msg) => {
                    tx.send(BatchEvent::Finished {
                        index,
                        outcome: Outcome::Error {
                            message: msg,
                            attempts: 0,
                            elapsed_ms: 0,
                        },
                        format: format.label().into(),
                        elapsed_ms: 0,
                    })
                    .ok();
                    continue;
                }
            };
            let task = RunningTask::spawn(task_plan);
            loop {
                if stop.load(Ordering::Acquire) {
                    task.stop();
                }
                std::thread::sleep(Duration::from_millis(100));
                let snap = task.snapshot();
                tx.send(BatchEvent::Progress {
                    index,
                    attempts: snap.attempts,
                    total: snap.total,
                    elapsed_ms: snap.elapsed_ms,
                })
                .ok();
                if let Some(outcome) = task.poll() {
                    tx.send(BatchEvent::Finished {
                        index,
                        outcome,
                        format: format.label().into(),
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    })
                    .ok();
                    break;
                }
            }
        }
    });
}
