use std::path::Path;
use std::sync::Arc;

use super::gpuzip::{self, GpuZipPlan, GpuZipTask};
use super::hashcat::{self, HashcatPlan, HashcatTask};
use super::task::{Mode, Outcome, PreparedTask, TaskHandle, TaskRequest, TaskSnapshot};
use super::verifier::{Format, Verifier};

pub enum TaskPlan {
    Cpu(PreparedTask),
    Hashcat {
        plan: HashcatPlan,
        fallback: Option<PreparedTask>,
    },
    GpuZip {
        plan: GpuZipPlan,
        fallback: Option<PreparedTask>,
    },
}

/// Decide which engine runs the request: native CPU, Hashcat (GPU), or the
/// built-in wgpu ZIP kernel (GPU), falling back to CPU when GPU is unavailable.
pub fn plan(request: TaskRequest, target_path: &Path, format: Format) -> Result<TaskPlan, String> {
    let verifier = Arc::new(Verifier::new(target_path, format)?);
    if request.mode == Mode::Gpu {
        if let Some(hc_plan) = hashcat::plan(&request, target_path, format, verifier.clone())? {
            let fallback = super::task::prepare(request.clone(), target_path, format).ok();
            return Ok(TaskPlan::Hashcat {
                plan: hc_plan,
                fallback,
            });
        }
        if format == Format::Zip
            && let Some(gpu_plan) = gpuzip::plan(&request, target_path, format, verifier.clone())?
        {
            let fallback = super::task::prepare(request.clone(), target_path, format).ok();
            return Ok(TaskPlan::GpuZip {
                plan: gpu_plan,
                fallback,
            });
        }
        return Ok(TaskPlan::Cpu(super::task::prepare(request, target_path, format)?));
    }
    Ok(TaskPlan::Cpu(super::task::prepare(request, target_path, format)?))
}

impl TaskPlan {
    pub fn summary(&self) -> (String, u128) {
        match self {
            Self::Cpu(p) => (p.summary.clone(), p.total),
            Self::Hashcat { plan, .. } => (plan.summary.clone(), 0),
            Self::GpuZip { plan, .. } => (plan.summary.clone(), plan.total),
        }
    }
}

pub enum RunningTask {
    Cpu(TaskHandle),
    Hashcat(HashcatTask),
    GpuZip(GpuZipTask),
}

impl RunningTask {
    pub fn spawn(plan: TaskPlan) -> Self {
        match plan {
            TaskPlan::Cpu(p) => Self::Cpu(TaskHandle::spawn(p)),
            TaskPlan::Hashcat { plan, fallback } => Self::Hashcat(HashcatTask::spawn(plan, fallback)),
            TaskPlan::GpuZip { plan, fallback } => Self::GpuZip(GpuZipTask::spawn(plan, fallback)),
        }
    }

    pub fn snapshot(&self) -> TaskSnapshot {
        match self {
            Self::Cpu(h) => h.snapshot(),
            Self::Hashcat(h) => h.snapshot(),
            Self::GpuZip(h) => h.snapshot(),
        }
    }

    pub fn pause(&self) {
        match self {
            Self::Cpu(h) => h.pause(),
            Self::Hashcat(h) => h.pause(),
            Self::GpuZip(h) => h.pause(),
        }
    }

    pub fn resume(&self) {
        match self {
            Self::Cpu(h) => h.resume(),
            Self::Hashcat(h) => h.resume(),
            Self::GpuZip(h) => h.resume(),
        }
    }

    pub fn stop(&self) {
        match self {
            Self::Cpu(h) => h.stop(),
            Self::Hashcat(h) => h.stop(),
            Self::GpuZip(h) => h.stop(),
        }
    }

    pub fn next_index(&self) -> Option<u128> {
        match self {
            Self::Cpu(h) => Some(h.next_index()),
            _ => None,
        }
    }

    pub fn poll(&self) -> Option<Outcome> {
        match self {
            Self::Cpu(h) => h.poll(),
            Self::Hashcat(h) => h.poll(),
            Self::GpuZip(h) => h.poll(),
        }
    }
}
