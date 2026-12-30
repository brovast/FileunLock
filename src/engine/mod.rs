pub mod builtin;
pub mod charset;
pub mod generator;
pub mod gpuzip;
pub mod hashcat;
pub mod mask;
pub mod progress;
pub mod runner;
pub mod task;
pub mod verifier;

pub use runner::{RunningTask, TaskPlan, plan};
pub use task::{Mode, Outcome, PreparedTask, TaskHandle, TaskRequest, TaskSnapshot, prepare};
pub use verifier::{Format, ProbeResult, Verifier, VerifyOutcome};

/// Group digits with commas, or use scientific notation for very large values.
pub fn format_count(n: u128) -> String {
    if n >= 1_000_000_000_000_000 {
        let exp = n.ilog10();
        let mantissa = n as f64 / 10f64.powi(exp as i32);
        format!("{mantissa:.2} × 10^{exp}")
    } else {
        let s = n.to_string();
        let bytes = s.as_bytes();
        let mut out = String::with_capacity(s.len() + s.len() / 3);
        for (i, b) in bytes.iter().enumerate() {
            if i > 0 && (bytes.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(*b as char);
        }
        out
    }
}

pub fn format_duration(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "—".into();
    }
    if secs < 1.0 {
        return "不到 1 秒".into();
    }
    let s = secs as u64;
    if s < 60 {
        return format!("{s} 秒");
    }
    if s < 3600 {
        return format!("{} 分 {} 秒", s / 60, s % 60);
    }
    if s < 86_400 {
        return format!("{} 小时 {} 分", s / 3600, (s % 3600) / 60);
    }
    if s < 86_400 * 365 {
        return format!("{} 天 {} 小时", s / 86_400, (s % 86_400) / 3600);
    }
    let years = s as f64 / (86_400.0 * 365.0);
    if years > 100_000.0 {
        return "远超 10 万年".into();
    }
    format!("约 {:.1} 年", years)
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}
