use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use super::builtin;
use super::charset::dedup_chars;
use super::generator::{BruteForceSource, CandidateSource, ChainSource, DictSource, MaskSource};
use super::mask::parse_mask;
use super::verifier::{Format, Verifier, VerifyOutcome};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Brute,
    Dictionary,
    Mask,
    Ai,
    Hybrid,
    Gpu,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Brute => "brute",
            Self::Dictionary => "dict",
            Self::Mask => "mask",
            Self::Ai => "ai",
            Self::Hybrid => "hybrid",
            Self::Gpu => "gpu",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s {
            "dict" => Self::Dictionary,
            "mask" => Self::Mask,
            "ai" => Self::Ai,
            "hybrid" => Self::Hybrid,
            "gpu" => Self::Gpu,
            _ => Self::Brute,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Brute => "暴力破解",
            Self::Dictionary => "字典破解",
            Self::Mask => "掩码破解",
            Self::Ai => "AI 智能",
            Self::Hybrid => "混合破解",
            Self::Gpu => "GPU 加速",
        }
    }
}

#[derive(Clone)]
pub struct TaskRequest {
    pub mode: Mode,
    pub charset: String,
    pub min_len: usize,
    pub max_len: usize,
    pub mask: String,
    pub wordlist_path: Option<PathBuf>,
    pub variants: bool,
    pub threads: usize,
}

pub struct PreparedTask {
    pub source: Arc<dyn CandidateSource>,
    pub verifier: Arc<Verifier>,
    pub total: u128,
    pub chunk: u64,
    pub threads: usize,
    pub mode: Mode,
    pub summary: String,
    pub start_index: u128,
}

fn brute_source(request: &TaskRequest) -> Result<BruteForceSource, String> {
    if request.min_len < 1 {
        return Err("最小长度至少为 1".into());
    }
    if request.max_len < request.min_len {
        return Err("最大长度不能小于最小长度".into());
    }
    if request.max_len > 32 {
        return Err("最大长度不能超过 32".into());
    }
    let chars = dedup_chars(&request.charset);
    if chars.is_empty() {
        return Err("字符集不能为空".into());
    }
    Ok(BruteForceSource::new(chars, request.min_len, request.max_len))
}

fn load_wordlist(request: &TaskRequest) -> Result<Vec<String>, String> {
    match &request.wordlist_path {
        Some(path) => {
            let content =
                std::fs::read_to_string(path).map_err(|e| format!("无法读取字典文件：{e}"))?;
            let mut words = Vec::new();
            for line in content.lines() {
                let w = line.trim_end_matches(['\r', '\n']);
                if !w.is_empty() {
                    words.push(w.to_string());
                    if words.len() >= 2_000_000 {
                        break;
                    }
                }
            }
            if words.is_empty() {
                return Err("字典文件为空".into());
            }
            Ok(words)
        }
        None => Ok(builtin::common_passwords()),
    }
}

fn dict_words(request: &TaskRequest) -> Result<(Vec<String>, &'static str), String> {
    let base = load_wordlist(request)?;
    if request.variants {
        Ok((builtin::expand_variants(&base), " + 变体"))
    } else {
        Ok((base, ""))
    }
}

pub fn prepare(
    request: TaskRequest,
    target_path: &Path,
    format: Format,
) -> Result<PreparedTask, String> {
    let verifier = Arc::new(Verifier::new(target_path, format)?);
    let (source, summary): (Arc<dyn CandidateSource>, String) = match request.mode {
        Mode::Brute | Mode::Gpu => {
            let src = brute_source(&request)?;
            let summary = format!(
                "{} · {} 个字符 · 长度 {}-{}",
                request.mode.label(),
                dedup_chars(&request.charset).len(),
                request.min_len,
                request.max_len
            );
            (Arc::new(src), summary)
        }
        Mode::Mask => {
            let pattern = parse_mask(&request.mask)?;
            let summary = format!("掩码破解 · {}", pattern.normalized);
            (Arc::new(MaskSource::new(pattern)), summary)
        }
        Mode::Dictionary => {
            let origin = if request.wordlist_path.is_some() {
                "自定义字典"
            } else {
                "内置字典"
            };
            let (words, suffix) = dict_words(&request)?;
            let src = DictSource::new(words);
            let total = src.total();
            if total == 0 {
                return Err("没有可用的候选密码".into());
            }
            let summary = format!("字典破解 · {}{} · {} 条", origin, suffix, total);
            (Arc::new(src), summary)
        }
        Mode::Ai => {
            let brute = brute_source(&request)?;
            let stem = target_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let prefix = builtin::ai_prefix(stem);
            let prefix_len = prefix.len();
            let chain = ChainSource::new(vec![
                Arc::new(DictSource::new(prefix)),
                Arc::new(brute),
            ]);
            let summary = format!(
                "AI 智能 · 规则候选 {} 条 + 字符集 {} 个 · 长度 {}-{}",
                prefix_len,
                dedup_chars(&request.charset).len(),
                request.min_len,
                request.max_len
            );
            (Arc::new(chain), summary)
        }
        Mode::Hybrid => {
            let brute = brute_source(&request)?;
            let origin = if request.wordlist_path.is_some() {
                "自定义字典"
            } else {
                "内置字典"
            };
            let (words, suffix) = dict_words(&request)?;
            let dict_len = words.len();
            let chain = ChainSource::new(vec![
                Arc::new(DictSource::new(words)),
                Arc::new(brute),
            ]);
            let summary = format!(
                "混合破解 · 字典 {}{} {} 条 → 字符集 {} 个 · 长度 {}-{}",
                origin,
                suffix,
                dict_len,
                dedup_chars(&request.charset).len(),
                request.min_len,
                request.max_len
            );
            (Arc::new(chain), summary)
        }
    };
    let total = source.total();
    if total == 0 {
        return Err("候选密码空间为空".into());
    }
    let threads = if request.threads == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 16)
    } else {
        request.threads.clamp(1, 32)
    };
    let chunk = match format {
        Format::Zip => 16,
        _ => 1,
    };
    Ok(PreparedTask {
        source,
        verifier,
        total,
        chunk,
        threads,
        mode: request.mode,
        summary,
        start_index: 0,
    })
}

#[derive(Clone, Debug, Default)]
pub struct TaskSnapshot {
    pub attempts: u64,
    pub total: u128,
    pub elapsed_ms: u64,
    pub paused: bool,
    pub progress_percent: Option<f32>,
    pub speed_hint: Option<f64>,
    pub eta_hint: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Found {
        password: String,
        attempts: u64,
        elapsed_ms: u64,
    },
    Exhausted {
        attempts: u64,
        elapsed_ms: u64,
    },
    Stopped {
        attempts: u64,
        elapsed_ms: u64,
    },
    Error {
        message: String,
        attempts: u64,
        elapsed_ms: u64,
    },
}

struct Shared {
    stop: AtomicBool,
    paused: AtomicBool,
    gate: Mutex<()>,
    gate_cv: Condvar,
    attempts: AtomicU64,
    next_index: Mutex<u128>,
    found: Mutex<Option<String>>,
    error: Mutex<Option<String>>,
    active_workers: AtomicUsize,
    finished: AtomicBool,
}

impl Shared {
    fn new(start_index: u128) -> Self {
        Self {
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            gate: Mutex::new(()),
            gate_cv: Condvar::new(),
            attempts: AtomicU64::new(start_index.min(u64::MAX as u128) as u64),
            next_index: Mutex::new(start_index),
            found: Mutex::new(None),
            error: Mutex::new(None),
            active_workers: AtomicUsize::new(0),
            finished: AtomicBool::new(false),
        }
    }

    fn wait_if_paused(&self) {
        if !self.paused.load(Ordering::Acquire) {
            return;
        }
        let mut guard = self.gate.lock().unwrap();
        while self.paused.load(Ordering::Acquire) && !self.stop.load(Ordering::Acquire) {
            guard = self.gate_cv.wait(guard).unwrap();
        }
    }
}

pub struct TaskHandle {
    shared: Arc<Shared>,
    total: u128,
    started_at: Instant,
    paused_accum_ms: AtomicU64,
    pause_started: Mutex<Option<Instant>>,
    reported_done: AtomicBool,
}

fn worker(
    shared: Arc<Shared>,
    source: Arc<dyn CandidateSource>,
    verifier: Arc<Verifier>,
    total: u128,
    chunk: u128,
) {
    'outer: loop {
        shared.wait_if_paused();
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let start = {
            let mut idx = shared.next_index.lock().unwrap();
            if *idx >= total {
                break;
            }
            let s = *idx;
            *idx = s.saturating_add(chunk);
            s
        };
        let end = start.saturating_add(chunk).min(total);
        let mut i = start;
        while i < end {
            if shared.stop.load(Ordering::Acquire) {
                break 'outer;
            }
            if shared.paused.load(Ordering::Acquire) {
                shared.wait_if_paused();
                if shared.stop.load(Ordering::Acquire) {
                    break 'outer;
                }
            }
            if let Some(candidate) = source.get(i) {
                shared.attempts.fetch_add(1, Ordering::Relaxed);
                match verifier.verify(&candidate) {
                    VerifyOutcome::Correct => {
                        let mut found = shared.found.lock().unwrap();
                        if found.is_none() {
                            *found = Some(candidate);
                        }
                        drop(found);
                        shared.stop.store(true, Ordering::Release);
                        shared.gate_cv.notify_all();
                        break 'outer;
                    }
                    VerifyOutcome::Wrong => {}
                    VerifyOutcome::Fatal(msg) => {
                        let mut err = shared.error.lock().unwrap();
                        if err.is_none() {
                            *err = Some(msg);
                        }
                        drop(err);
                        shared.stop.store(true, Ordering::Release);
                        shared.gate_cv.notify_all();
                        break 'outer;
                    }
                }
            }
            i += 1;
        }
    }
    if shared.active_workers.fetch_sub(1, Ordering::AcqRel) == 1 {
        shared.finished.store(true, Ordering::Release);
    }
}

impl TaskHandle {
    pub fn spawn(prepared: PreparedTask) -> Self {
        let total = prepared.total;
        let shared = Arc::new(Shared::new(prepared.start_index));
        let n = prepared.threads.max(1);
        shared.active_workers.store(n, Ordering::Relaxed);
        for _ in 0..n {
            let shared = shared.clone();
            let source = prepared.source.clone();
            let verifier = prepared.verifier.clone();
            let chunk = prepared.chunk as u128;
            let _ = std::thread::Builder::new()
                .name("fileunlock-worker".into())
                .spawn(move || worker(shared, source, verifier, total, chunk));
        }
        Self {
            shared,
            total,
            started_at: Instant::now(),
            paused_accum_ms: AtomicU64::new(0),
            pause_started: Mutex::new(None),
            reported_done: AtomicBool::new(false),
        }
    }

    pub fn total(&self) -> u128 {
        self.total
    }

    pub fn attempts(&self) -> u64 {
        self.shared.attempts.load(Ordering::Relaxed)
    }

    pub fn next_index(&self) -> u128 {
        *self.shared.next_index.lock().unwrap()
    }

    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Acquire)
    }

    pub fn is_finished(&self) -> bool {
        self.shared.finished.load(Ordering::Acquire)
    }

    pub fn elapsed_ms(&self) -> u64 {
        let wall = self.started_at.elapsed().as_millis() as u64;
        let mut paused = self.paused_accum_ms.load(Ordering::Relaxed);
        if let Some(t) = *self.pause_started.lock().unwrap() {
            paused = paused.saturating_add(t.elapsed().as_millis() as u64);
        }
        wall.saturating_sub(paused)
    }

    pub fn pause(&self) {
        if !self.shared.paused.swap(true, Ordering::AcqRel) {
            *self.pause_started.lock().unwrap() = Some(Instant::now());
        }
    }

    pub fn resume(&self) {
        if self.shared.paused.swap(false, Ordering::AcqRel) {
            if let Some(t) = self.pause_started.lock().unwrap().take() {
                self.paused_accum_ms
                    .fetch_add(t.elapsed().as_millis() as u64, Ordering::Relaxed);
            }
            self.shared.gate_cv.notify_all();
        }
    }

    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.gate_cv.notify_all();
    }

    pub fn snapshot(&self) -> TaskSnapshot {
        TaskSnapshot {
            attempts: self.attempts(),
            total: self.total,
            elapsed_ms: self.elapsed_ms(),
            paused: self.is_paused(),
            progress_percent: None,
            speed_hint: None,
            eta_hint: None,
            note: None,
        }
    }

    pub fn poll(&self) -> Option<Outcome> {
        if !self.shared.finished.load(Ordering::Acquire) {
            return None;
        }
        if self.reported_done.swap(true, Ordering::AcqRel) {
            return None;
        }
        let attempts = self.shared.attempts.load(Ordering::Relaxed);
        let elapsed_ms = self.elapsed_ms();
        if let Some(password) = self.shared.found.lock().unwrap().take() {
            Some(Outcome::Found {
                password,
                attempts,
                elapsed_ms,
            })
        } else if let Some(message) = self.shared.error.lock().unwrap().take() {
            Some(Outcome::Error {
                message,
                attempts,
                elapsed_ms,
            })
        } else if self.shared.stop.load(Ordering::Acquire) {
            Some(Outcome::Stopped {
                attempts,
                elapsed_ms,
            })
        } else {
            Some(Outcome::Exhausted {
                attempts,
                elapsed_ms,
            })
        }
    }
}

impl Drop for TaskHandle {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.paused.store(false, Ordering::Release);
        self.shared.gate_cv.notify_all();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::Duration;
    use zip::unstable::write::FileOptionsExt;
    use zip::write::SimpleFileOptions;

    fn make_zip(path: &Path, password: &str, aes: bool) {
        let file = std::fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let opts = if aes {
            opts.with_aes_encryption(zip::AesMode::Aes256, password)
        } else {
            opts.with_deprecated_encryption(password.as_bytes()).unwrap()
        };
        zw.start_file("secret.txt", opts).unwrap();
        zw.write_all(b"hello fileunlock cpu test data 1234567890").unwrap();
        zw.finish().unwrap();
    }

    #[test]
    fn brute_force_enumeration_order() {
        let src = BruteForceSource::new("ab".chars().collect(), 1, 2);
        let all: Vec<String> = (0..src.total()).filter_map(|i| src.get(i)).collect();
        assert_eq!(all, vec!["a", "b", "aa", "ab", "ba", "bb"]);
    }

    #[test]
    fn mask_enumeration_order() {
        let p = parse_mask("?d?d").unwrap();
        assert_eq!(p.total, 100);
        assert_eq!(p.candidate(0), "00");
        assert_eq!(p.candidate(42), "42");
        let q = parse_mask("ab?d").unwrap();
        assert_eq!(q.candidate(7), "ab7");
    }

    fn run_cpu(path: &Path, format: Format) -> Outcome {
        let request = TaskRequest {
            mode: Mode::Brute,
            charset: "abc123".into(),
            min_len: 1,
            max_len: 6,
            mask: String::new(),
            wordlist_path: None,
            variants: false,
            threads: 2,
        };
        let prepared = prepare(request, path, format).unwrap();
        let handle = TaskHandle::spawn(prepared);
        loop {
            std::thread::sleep(Duration::from_millis(20));
            if let Some(o) = handle.poll() {
                return o;
            }
        }
    }

    #[test]
    fn cpu_cracks_zipcrypto() {
        let dir = std::env::temp_dir().join("fileunlock_cpu_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crypto.zip");
        make_zip(&path, "abc123", false);
        match run_cpu(&path, Format::Zip) {
            Outcome::Found { password, .. } => assert_eq!(password, "abc123"),
            other => panic!("unexpected: {:?}", other),
        }
    }

    #[test]
    fn cpu_cracks_aes256() {
        let dir = std::env::temp_dir().join("fileunlock_cpu_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("aes.zip");
        make_zip(&path, "abc123", true);
        match run_cpu(&path, Format::Zip) {
            Outcome::Found { password, .. } => assert_eq!(password, "abc123"),
            other => panic!("unexpected: {:?}", other),
        }
    }

    #[test]
    fn resume_from_start_index() {
        let dir = std::env::temp_dir().join("fileunlock_cpu_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("resume.zip");
        make_zip(&path, "abc123", false);
        let request = TaskRequest {
            mode: Mode::Brute,
            charset: "abc123".into(),
            min_len: 1,
            max_len: 6,
            mask: String::new(),
            wordlist_path: None,
            variants: false,
            threads: 1,
        };
        let mut prepared = prepare(request, &path, Format::Zip).unwrap();
        // "abc123" is at index 1+6+36+216+1296+7776 = 9331 (after all lengths 1..5)
        prepared.start_index = 9331;
        let handle = TaskHandle::spawn(prepared);
        loop {
            std::thread::sleep(Duration::from_millis(20));
            if let Some(o) = handle.poll() {
                match o {
                    Outcome::Found { password, .. } => assert_eq!(password, "abc123"),
                    other => panic!("unexpected: {:?}", other),
                }
                break;
            }
        }
    }
}
