use std::io::{BufRead, BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::charset::{dedup_chars, preset_chars, preset_hashcat_mask};
use super::task::{Outcome, PreparedTask, TaskHandle, TaskRequest, TaskSnapshot};
use super::verifier::{Format, Verifier, VerifyOutcome};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default)]
pub struct HashcatInfo {
    pub exe: Option<PathBuf>,
    pub version: Option<String>,
}

pub fn detect() -> HashcatInfo {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        if let Some(parent) = dir.parent() {
            for rel in ["hashcat-7.1.2/hashcat.exe", "hashcat-7.0.0/hashcat.exe", "hashcat.exe"] {
                candidates.push(parent.join(rel));
            }
        }
        for rel in [
            "hashcat.exe",
            "hashcat-7.1.2/hashcat.exe",
            "hashcat-7.0.0/hashcat.exe",
            "hashcat-6.2.6/hashcat.exe",
            "hashcat/hashcat.exe",
            "bin/hashcat.exe",
            "tools/hashcat.exe",
            "tools/hashcat-7.1.2/hashcat.exe",
            "tools/hashcat/hashcat.exe",
        ] {
            candidates.push(dir.join(rel));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for rel in [
            "hashcat.exe",
            "hashcat-7.1.2/hashcat.exe",
            "tools/hashcat-7.1.2/hashcat.exe",
        ] {
            candidates.push(cwd.join(rel));
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join("hashcat.exe"));
        }
    }
    candidates.push(PathBuf::from("C:/Program Files/hashcat/hashcat.exe"));
    candidates.push(PathBuf::from("C:/hashcat/hashcat.exe"));
    for c in candidates {
        if c.is_file()
            && let Some(version) = run_version(&c)
        {
            return HashcatInfo {
                exe: Some(c),
                version: Some(version),
            };
        }
    }
    HashcatInfo::default()
}

fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn run_version(exe: &Path) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Query the NVIDIA GPU name and memory with nvidia-smi (if present).
pub fn gpu_name() -> Option<String> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args(["--query-gpu=name,memory.total", "--format=csv,noheader"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn zip_is_aes(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let head = &bytes[..bytes.len().min(4096)];
    head.windows(2).any(|w| w == [0x01, 0x99])
}

pub fn hash_modes(format: Format, path: &Path) -> Vec<u32> {
    match format {
        Format::Zip => {
            if zip_is_aes(path) {
                vec![13600]
            } else {
                vec![17200, 17210, 17225]
            }
        }
        Format::SevenZ => vec![11600],
        Format::Rar => {
            let rar5 = std::fs::read(path)
                .map(|b| b.starts_with(b"Rar!\x1a\x07\x01\x00"))
                .unwrap_or(false);
            if rar5 { vec![13000] } else { vec![12500] }
        }
        Format::Pdf => vec![10500, 10600, 10700],
        Format::Office => vec![],
    }
}

pub struct HashcatPlan {
    pub exe: PathBuf,
    pub version: String,
    pub modes: Vec<u32>,
    pub target: PathBuf,
    /// When set, this hash string is written to a temporary hash file and passed
    /// to hashcat instead of the raw target file (needed for WinZip AES ZIPs).
    pub hash_text: Option<String>,
    pub verifier: Arc<Verifier>,
    pub charset: String,
    pub min_len: usize,
    pub max_len: usize,
    pub summary: String,
}

/// Build a hashcat `$zip2$` hash from the first encrypted WinZip AES entry.
/// Returns None for ZipCrypto archives (handled by the native wgpu kernel).
pub fn build_zip2_hash(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).ok()?;
    for i in 0..archive.len() {
        let raw = archive.by_index_raw(i).ok()?;
        if !raw.encrypted() {
            continue;
        }
        let hs = raw.header_start() as usize;
        if hs + 30 > bytes.len() {
            return None;
        }
        let lh = &bytes[hs..];
        let method = u16::from_le_bytes([lh[8], lh[9]]);
        if method != 99 {
            return None;
        }
        let csize = raw.compressed_size() as usize;
        let fnl = u16::from_le_bytes([lh[26], lh[27]]) as usize;
        let exl = u16::from_le_bytes([lh[28], lh[29]]) as usize;
        let extra = &lh[30 + fnl..30 + fnl + exl];
        let mut pos = 0usize;
        let mut strength = 3u8;
        while pos + 4 <= extra.len() {
            let id = u16::from_le_bytes([extra[pos], extra[pos + 1]]);
            let size = u16::from_le_bytes([extra[pos + 2], extra[pos + 3]]) as usize;
            if pos + 4 + size > extra.len() {
                break;
            }
            if id == 0x9901 && size >= 5 {
                strength = extra[pos + 8];
                break;
            }
            pos += 4 + size;
        }
        let salt_len = match strength {
            1 => 8,
            2 => 12,
            _ => 16,
        };
        let ds = hs + 30 + fnl + exl;
        if ds + csize > bytes.len() || csize < salt_len + 2 + 10 {
            return None;
        }
        let data = &bytes[ds..ds + csize];
        let salt = &data[..salt_len];
        let ver = &data[salt_len..salt_len + 2];
        let ct = &data[salt_len + 2..];
        let (body, auth) = ct.split_at(ct.len() - 10);
        let hex = |b: &[u8]| -> String { b.iter().map(|x| format!("{:02x}", x)).collect() };
        return Some(format!(
            "$zip2$*0*{}*0*{}*{}*0*{}*{}*$/zip2$",
            strength,
            hex(salt),
            hex(ver),
            hex(body),
            hex(auth)
        ));
    }
    None
}

pub fn plan(
    request: &TaskRequest,
    target: &Path,
    format: Format,
    verifier: Arc<Verifier>,
) -> Result<Option<HashcatPlan>, String> {
    let info = detect();
    let Some(exe) = info.exe else {
        return Ok(None);
    };
    let (modes, hash_text): (Vec<u32>, Option<String>) = match format {
        Format::Zip => match build_zip2_hash(target) {
            Some(h) => (vec![13600], Some(h)),
            None => return Ok(None),
        },
        Format::SevenZ => (vec![11600], None),
        Format::Rar => {
            let rar5 = std::fs::read(target)
                .map(|b| b.starts_with(b"Rar!\x1a\x07\x01\x00"))
                .unwrap_or(false);
            (if rar5 { vec![13000] } else { vec![12500] }, None)
        }
        Format::Pdf => (vec![10500, 10600, 10700], None),
        Format::Office => return Ok(None),
    };
    if modes.is_empty() {
        return Ok(None);
    }
    if request.min_len < 1 || request.max_len < request.min_len || request.max_len > 32 {
        return Err("请输入有效的长度范围（1 - 32）".into());
    }
    let chars = dedup_chars(&request.charset);
    if chars.is_empty() {
        return Err("字符集不能为空".into());
    }
    let summary = format!(
        "GPU 加速 · Hashcat {} · {} · {} 个字符 · 长度 {}-{}",
        info.version.clone().unwrap_or_default(),
        format.label(),
        chars.len(),
        request.min_len,
        request.max_len
    );
    Ok(Some(HashcatPlan {
        exe,
        version: info.version.unwrap_or_default(),
        modes,
        target: target.to_path_buf(),
        hash_text,
        verifier,
        charset: request.charset.clone(),
        min_len: request.min_len,
        max_len: request.max_len,
        summary,
    }))
}

fn build_mask(plan: &HashcatPlan) -> (Vec<String>, String) {
    let chars = dedup_chars(&plan.charset);
    let preset = (0..22).find(|i| {
        preset_chars(*i)
            .map(|s| dedup_chars(&s) == chars)
            .unwrap_or(false)
    });
    if let Some(mask) = preset.and_then(preset_hashcat_mask) {
        (Vec::new(), mask.repeat(plan.max_len))
    } else {
        let escaped = plan.charset.replace('?', "??");
        (
            vec!["-1".to_string(), escaped],
            "?1".repeat(plan.max_len),
        )
    }
}

fn build_args(plan: &HashcatPlan, mode: u32, outfile: &Path, hash_arg: &str, mask_args: &[String], mask: &str) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-m".into(),
        mode.to_string(),
        "-a".into(),
        "3".into(),
        "-w".into(),
        "3".into(),
        "-D".into(),
        "2".into(),
        "--potfile-disable".into(),
        "--status".into(),
        "--status-timer=1".into(),
        "-o".into(),
        outfile.display().to_string(),
        "--outfile-format".into(),
        "2".into(),
    ];
    if plan.min_len != plan.max_len {
        args.extend([
            "--increment".into(),
            "--increment-min".into(),
            plan.min_len.to_string(),
            "--increment-max".into(),
            plan.max_len.to_string(),
        ]);
    }
    args.extend(mask_args.iter().cloned());
    args.push(hash_arg.to_string());
    args.push(mask.to_string());
    args
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c2 in chars.by_ref() {
                    if ('@'..='~').contains(&c2) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_speed(text: &str) -> Option<f64> {
    let t = text.trim();
    let mut it = t.split_whitespace();
    let num: f64 = it.next()?.replace(',', "").parse().ok()?;
    let unit = it.next().unwrap_or("H/s");
    let mult = match unit {
        "H/s" => 1.0,
        "kH/s" => 1e3,
        "MH/s" => 1e6,
        "GH/s" => 1e9,
        "TH/s" => 1e12,
        _ => 1.0,
    };
    Some(num * mult)
}

enum Phase {
    Running,
    Fallback,
    Done,
}

struct HcState {
    phase: Phase,
    attempts: u64,
    total: u64,
    progress: f32,
    speed: f64,
    eta: String,
    note: String,
    started: Instant,
    paused: bool,
    paused_accum_ms: u64,
    pause_started: Option<Instant>,
    outcome: Option<Outcome>,
    fallback_handle: Option<TaskHandle>,
}

struct HcShared {
    state: Mutex<HcState>,
    child: Mutex<Option<Child>>,
    stop: AtomicBool,
    fallback: Mutex<Option<PreparedTask>>,
    reported: AtomicBool,
}

enum RunResult {
    Cracked(String, u64),
    Exhausted,
    Stopped,
    Failed(String),
}

pub struct HashcatTask {
    shared: Arc<HcShared>,
}

impl HashcatTask {
    pub fn spawn(plan: HashcatPlan, fallback: Option<PreparedTask>) -> Self {
        let shared = Arc::new(HcShared {
            state: Mutex::new(HcState {
                phase: Phase::Running,
                attempts: 0,
                total: 0,
                progress: 0.0,
                speed: 0.0,
                eta: String::new(),
                note: String::new(),
                started: Instant::now(),
                paused: false,
                paused_accum_ms: 0,
                pause_started: None,
                outcome: None,
                fallback_handle: None,
            }),
            child: Mutex::new(None),
            stop: AtomicBool::new(false),
            fallback: Mutex::new(fallback),
            reported: AtomicBool::new(false),
        });
        let s2 = shared.clone();
        let _ = std::thread::Builder::new()
            .name("fileunlock-hashcat".into())
            .spawn(move || run_task(s2, plan));
        Self { shared }
    }

    pub fn snapshot(&self) -> TaskSnapshot {
        let st = self.shared.state.lock().unwrap();
        if matches!(st.phase, Phase::Fallback)
            && let Some(h) = st.fallback_handle.as_ref()
        {
            return h.snapshot();
        }
        let wall = st.started.elapsed().as_millis() as u64;
        let mut paused = st.paused_accum_ms;
        if let Some(t) = st.pause_started {
            paused = paused.saturating_add(t.elapsed().as_millis() as u64);
        }
        TaskSnapshot {
            attempts: st.attempts,
            total: st.total as u128,
            elapsed_ms: wall.saturating_sub(paused),
            paused: st.paused,
            progress_percent: Some(st.progress),
            speed_hint: Some(st.speed),
            eta_hint: if st.eta.is_empty() { None } else { Some(st.eta.clone()) },
            note: if st.note.is_empty() { None } else { Some(st.note.clone()) },
        }
    }

    pub fn pause(&self) {
        let mut st = self.shared.state.lock().unwrap();
        if matches!(st.phase, Phase::Fallback) {
            if let Some(h) = st.fallback_handle.as_ref() {
                h.pause();
            }
            return;
        }
        if st.paused {
            return;
        }
        st.paused = true;
        st.pause_started = Some(Instant::now());
        if let Some(child) = self.shared.child.lock().unwrap().as_ref() {
            suspend_child(child, true);
        }
    }

    pub fn resume(&self) {
        let mut st = self.shared.state.lock().unwrap();
        if matches!(st.phase, Phase::Fallback) {
            if let Some(h) = st.fallback_handle.as_ref() {
                h.resume();
            }
            return;
        }
        if !st.paused {
            return;
        }
        st.paused = false;
        if let Some(t) = st.pause_started.take() {
            st.paused_accum_ms
                .saturating_add(t.elapsed().as_millis() as u64);
        }
        if let Some(child) = self.shared.child.lock().unwrap().as_ref() {
            suspend_child(child, false);
        }
    }

    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
        let st = self.shared.state.lock().unwrap();
        if matches!(st.phase, Phase::Fallback) {
            if let Some(h) = st.fallback_handle.as_ref() {
                h.stop();
            }
        }
    }

    pub fn poll(&self) -> Option<Outcome> {
        let mut st = self.shared.state.lock().unwrap();
        if matches!(st.phase, Phase::Done) && !self.shared.reported.swap(true, Ordering::AcqRel) {
            return st.outcome.take();
        }
        None
    }
}

impl Drop for HashcatTask {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(mut child) = self.shared.child.lock().unwrap().take() {
            let _ = child.kill();
        }
        let st = self.shared.state.lock().unwrap();
        if let Some(h) = st.fallback_handle.as_ref() {
            h.stop();
        }
    }
}

#[cfg(windows)]
fn suspend_child(child: &Child, suspend: bool) {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(handle: *mut std::ffi::c_void) -> i32;
        fn NtResumeProcess(handle: *mut std::ffi::c_void) -> i32;
    }
    let h = child.as_raw_handle() as *mut std::ffi::c_void;
    unsafe {
        if suspend {
            NtSuspendProcess(h);
        } else {
            NtResumeProcess(h);
        }
    }
}

#[cfg(not(windows))]
fn suspend_child(_child: &Child, _suspend: bool) {}

fn finish(shared: &HcShared, outcome: Outcome) {
    let mut st = shared.state.lock().unwrap();
    st.phase = Phase::Done;
    st.outcome = Some(outcome);
}

fn run_task(shared: Arc<HcShared>, plan: HashcatPlan) {
    let (mask_args, mask) = build_mask(&plan);
    let mut last_error = String::from("未知错误");

    for mode in plan.modes.clone() {
        if shared.stop.load(Ordering::Acquire) {
            let ms = elapsed_ms(&shared);
            finish(
                &shared,
                Outcome::Stopped {
                    attempts: shared.state.lock().unwrap().attempts,
                    elapsed_ms: ms,
                },
            );
            return;
        }
        match run_one(&shared, &plan, mode, &mask_args, &mask) {
            RunResult::Cracked(password, attempts) => {
                let ms = elapsed_ms(&shared);
                finish(
                    &shared,
                    Outcome::Found {
                        password,
                        attempts,
                        elapsed_ms: ms,
                    },
                );
                return;
            }
            RunResult::Exhausted => {
                let (attempts, ms) = {
                    let st = shared.state.lock().unwrap();
                    (st.attempts, elapsed_ms(&shared))
                };
                finish(&shared, Outcome::Exhausted { attempts, elapsed_ms: ms });
                return;
            }
            RunResult::Stopped => {
                let (attempts, ms) = {
                    let st = shared.state.lock().unwrap();
                    (st.attempts, elapsed_ms(&shared))
                };
                finish(&shared, Outcome::Stopped { attempts, elapsed_ms: ms });
                return;
            }
            RunResult::Failed(msg) => {
                last_error = msg;
            }
        }
    }

    // All hashcat modes failed: fall back to CPU if a prepared task is available.
    let fallback = shared.fallback.lock().unwrap().take();
    if let Some(prepared) = fallback {
        let handle = TaskHandle::spawn(prepared);
        {
            let mut st = shared.state.lock().unwrap();
            st.phase = Phase::Fallback;
            st.note = format!("Hashcat 不可用，已回退 CPU（{}）", last_error);
            st.fallback_handle = Some(handle);
        }
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let mut st = shared.state.lock().unwrap();
            if let Some(h) = st.fallback_handle.as_ref() {
                if let Some(outcome) = h.poll() {
                    st.phase = Phase::Done;
                    st.outcome = Some(outcome);
                    return;
                }
            }
        }
    } else {
        let ms = elapsed_ms(&shared);
        let attempts = shared.state.lock().unwrap().attempts;
        finish(
            &shared,
            Outcome::Error {
                message: format!("Hashcat 执行失败：{}", last_error),
                attempts,
                elapsed_ms: ms,
            },
        );
    }
}

fn elapsed_ms(shared: &HcShared) -> u64 {
    let st = shared.state.lock().unwrap();
    let wall = st.started.elapsed().as_millis() as u64;
    let mut paused = st.paused_accum_ms;
    if let Some(t) = st.pause_started {
        paused = paused.saturating_add(t.elapsed().as_millis() as u64);
    }
    wall.saturating_sub(paused)
}

fn run_one(
    shared: &Arc<HcShared>,
    plan: &HashcatPlan,
    mode: u32,
    mask_args: &[String],
    mask: &str,
) -> RunResult {
    let pid = std::process::id();
    let outfile = std::env::temp_dir().join(format!("fileunlock_hc_{}_{}.out", pid, mode));
    let errfile = std::env::temp_dir().join(format!("fileunlock_hc_{}_{}.err", pid, mode));
    let _ = std::fs::remove_file(&outfile);
    let _ = std::fs::remove_file(&errfile);

    let hash_file = plan.hash_text.as_ref().map(|hash| {
        let hf = std::env::temp_dir().join(format!("fileunlock_hc_{}_{}.hash", pid, mode));
        let _ = std::fs::write(&hf, hash);
        hf
    });
    let hash_arg = match &hash_file {
        Some(hf) => hf.display().to_string(),
        None => plan.target.display().to_string(),
    };
    let args = build_args(plan, mode, &outfile, &hash_arg, mask_args, mask);
    let mut cmd = Command::new(&plan.exe);
    if let Some(dir) = plan.exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(
            std::fs::File::create(&errfile).unwrap_or_else(|_| {
                std::fs::File::open("NUL").unwrap_or_else(|_| panic!("cannot open NUL"))
            }),
        ));
    hide_window(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return RunResult::Failed(format!("无法启动 Hashcat：{e}")),
    };
    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => return RunResult::Failed("无法读取 Hashcat 输出".into()),
    };
    *shared.child.lock().unwrap() = Some(child);

    {
        let mut st = shared.state.lock().unwrap();
        st.attempts = 0;
        st.total = 0;
        st.progress = 0.0;
        st.speed = 0.0;
        st.eta.clear();
        st.note.clear();
    }

    let reader = BufReader::new(stdout);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let line = strip_ansi(&line);
        parse_line(&line, shared);
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
    }

    let child = shared.child.lock().unwrap().take();
    let status = match child {
        Some(mut c) => {
            if shared.stop.load(Ordering::Acquire) {
                let _ = c.kill();
            }
            c.wait().ok()
        }
        None => None,
    };

    if let Some(hf) = &hash_file {
        let _ = std::fs::remove_file(hf);
    }
    if shared.stop.load(Ordering::Acquire) {
        let _ = std::fs::remove_file(&outfile);
        let _ = std::fs::remove_file(&errfile);
        return RunResult::Stopped;
    }

    // A password written to the outfile is verified natively before being accepted.
    if let Ok(content) = std::fs::read_to_string(&outfile) {
        if let Some(pw) = content.lines().next().map(|s| s.trim_end_matches(['\r', '\n'])).filter(|s| !s.is_empty()) {
            let pw = pw.to_string();
            let _ = std::fs::remove_file(&outfile);
            let _ = std::fs::remove_file(&errfile);
            if matches!(plan.verifier.verify(&pw), VerifyOutcome::Correct) {
                let attempts = shared.state.lock().unwrap().attempts;
                return RunResult::Cracked(pw, attempts);
            }
            return RunResult::Failed("Hashcat 输出的密码未通过本地校验".into());
        }
    }
    let _ = std::fs::remove_file(&outfile);

    let stderr = std::fs::read_to_string(&errfile).unwrap_or_default();
    let _ = std::fs::remove_file(&errfile);
    let code = status.and_then(|s| s.code()).unwrap_or(-1);
    let note = shared.state.lock().unwrap().note.clone();

    if code == 1 {
        return RunResult::Exhausted;
    }
    let detail = if !stderr.trim().is_empty() {
        stderr.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
    } else {
        note.clone()
    };
    RunResult::Failed(format!("退出码 {}：{}", code, detail))
}

fn parse_line(line: &str, shared: &HcShared) {
    let mut st = shared.state.lock().unwrap();
    if let Some(rest) = line.split("Progress.........:").nth(1) {
        let mut parts = rest.trim().split_whitespace();
        if let Some(counts) = parts.next() {
            let mut it = counts.split('/');
            if let (Some(a), Some(b)) = (it.next(), it.next()) {
                if let (Ok(a), Ok(b)) = (
                    a.replace(',', "").parse::<u64>(),
                    b.replace(',', "").parse::<u64>(),
                ) {
                    st.attempts = a;
                    st.total = b;
                    if b > 0 {
                        st.progress = (a as f32 / b as f32) * 100.0;
                    }
                }
            }
        }
    } else if let Some(rest) = line.split("Speed.#1.........:").nth(1) {
        if let Some(v) = parse_speed(rest) {
            st.speed = v;
        }
    } else if let Some(rest) = line.split("Estimated.........:").nth(1) {
        st.eta = rest.trim().to_string();
    } else if let Some(rest) = line.split("Status...........:").nth(1) {
        st.note = rest.trim().to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::task::{Mode, TaskRequest};
    use std::io::Write;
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
        zw.write_all(b"hello fileunlock hashcat test data 1234567890").unwrap();
        zw.finish().unwrap();
    }

    fn run_hashcat(path: &Path, format: Format) -> Option<Outcome> {
        let info = detect();
        if info.exe.is_none() {
            return None;
        }
        let verifier = Arc::new(Verifier::new(path, format).unwrap());
        let request = TaskRequest {
            mode: Mode::Gpu,
            charset: "abc123".into(),
            min_len: 1,
            max_len: 6,
            mask: String::new(),
            wordlist_path: None,
            variants: false,
            threads: 0,
        };
        let plan = plan(&request, path, format, verifier).unwrap().expect("hashcat plan");
        let task = HashcatTask::spawn(plan, None);
        loop {
            std::thread::sleep(Duration::from_millis(200));
            if let Some(o) = task.poll() {
                return Some(o);
            }
        }
    }

    #[test]
    fn hashcat_finds_aes_zip_password() {
        let dir = std::env::temp_dir().join("fileunlock_hc_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("aes.zip");
        make_zip(&path, "abc123", true);
        match run_hashcat(&path, Format::Zip) {
            None => eprintln!("hashcat not installed; skipped"),
            Some(Outcome::Found { password, .. }) => assert_eq!(password, "abc123"),
            other => panic!("unexpected: {:?}", other),
        }
    }

    #[test]
    fn zipcrypto_is_handled_by_native_gpu() {
        let dir = std::env::temp_dir().join("fileunlock_hc_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crypto.zip");
        make_zip(&path, "abc123", false);
        let verifier = Arc::new(Verifier::new(&path, Format::Zip).unwrap());
        let request = TaskRequest {
            mode: Mode::Gpu,
            charset: "abc123".into(),
            min_len: 1,
            max_len: 6,
            mask: String::new(),
            wordlist_path: None,
            variants: false,
            threads: 0,
        };
        assert!(plan(&request, &path, Format::Zip, verifier).unwrap().is_none());
    }
}
