use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::charset::dedup_chars;
use super::generator::pow_sat;
use super::task::{Outcome, PreparedTask, TaskHandle, TaskRequest, TaskSnapshot};
use super::verifier::{Format, Verifier, VerifyOutcome};

const WG: u32 = 128;
const MAX_HITS: usize = 65536;
const OUT_SIZE: u64 = 8 + (MAX_HITS as u64) * 8;
const PARAMS_SIZE: usize = 576;

#[derive(Clone)]
enum ZipScheme {
    ZipCrypto {
        header: [u8; 12],
        check: u8,
    },
    Aes {
        salt: Vec<u8>,
        verifier: [u8; 2],
        key_len: usize,
    },
}

pub struct GpuZipPlan {
    pub target: PathBuf,
    pub verifier: Arc<Verifier>,
    pub total: u128,
    pub summary: String,
    pub charset: Vec<char>,
    pub min_len: usize,
    pub max_len: usize,
    scheme: ZipScheme,
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn inspect_zip(path: &Path, bytes: &[u8]) -> Result<ZipScheme, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("无法解析 ZIP 文件：{e}"))?;
    for i in 0..archive.len() {
        let raw = archive
            .by_index_raw(i)
            .map_err(|e| format!("无法读取 ZIP 条目：{e}"))?;
        if !raw.encrypted() {
            continue;
        }
        let header_start = raw.header_start() as usize;
        if header_start + 30 > bytes.len() {
            return Err("ZIP 本地文件头越界".into());
        }
        let lh = &bytes[header_start..];
        if &lh[0..4] != b"PK\x03\x04" {
            return Err("ZIP 本地文件头签名无效".into());
        }
        let flags = read_u16(lh, 6);
        let method = read_u16(lh, 8);
        let mod_time = read_u16(lh, 10);
        let crc32 = read_u32(lh, 14);
        let fname_len = read_u16(lh, 26) as usize;
        let extra_len = read_u16(lh, 28) as usize;
        let data_start = header_start + 30 + fname_len + extra_len;
        if data_start >= bytes.len() {
            return Err("ZIP 数据区越界".into());
        }
        if method == 99 {
            // WinZip AES: parse the 0x9901 extra field for the key strength.
            let extra = &lh[30 + fname_len..30 + fname_len + extra_len];
            let mut pos = 0usize;
            let mut strength = 3u8;
            let mut found = false;
            while pos + 4 <= extra.len() {
                let id = read_u16(extra, pos);
                let size = read_u16(extra, pos + 2) as usize;
                if pos + 4 + size > extra.len() {
                    break;
                }
                if id == 0x9901 && size >= 5 {
                    strength = extra[pos + 4 + 4];
                    found = true;
                    break;
                }
                pos += 4 + size;
            }
            if !found {
                return Err("AES 条目缺少 0x9901 扩展字段".into());
            }
            let key_len = match strength {
                1 => 16,
                2 => 24,
                _ => 32,
            };
            let salt_len = key_len / 2;
            let data = &bytes[data_start..];
            if data.len() < salt_len + 2 {
                return Err("AES 加密头不完整".into());
            }
            let salt = data[..salt_len].to_vec();
            let verifier = [data[salt_len], data[salt_len + 1]];
            return Ok(ZipScheme::Aes {
                salt,
                verifier,
                key_len,
            });
        }
        if data_start + 12 > bytes.len() {
            return Err("ZipCrypto 加密头不完整".into());
        }
        let mut header = [0u8; 12];
        header.copy_from_slice(&bytes[data_start..data_start + 12]);
        let check = if flags & 0x08 != 0 {
            ((mod_time >> 8) & 0xFF) as u8
        } else {
            ((crc32 >> 24) & 0xFF) as u8
        };
        return Ok(ZipScheme::ZipCrypto { header, check });
    }
    Err("ZIP 中没有加密条目".into())
}

pub fn plan(
    request: &TaskRequest,
    target: &Path,
    format: Format,
    verifier: Arc<Verifier>,
) -> Result<Option<GpuZipPlan>, String> {
    if format != Format::Zip {
        return Ok(None);
    }
    if request.min_len < 1 || request.max_len < request.min_len || request.max_len > 32 {
        return Err("请输入有效的长度范围（1 - 32）".into());
    }
    let chars = dedup_chars(&request.charset);
    if chars.is_empty() {
        return Err("字符集不能为空".into());
    }
    let base = chars.len() as u128;
    let mut total: u128 = 0;
    for len in request.min_len..=request.max_len {
        let count = pow_sat(base, len);
        if count > u64::MAX as u128 {
            // A single length exceeds the GPU's 64-bit index space; use CPU for the whole task.
            return Ok(None);
        }
        total = total.saturating_add(count);
    }
    let bytes = std::fs::read(target).map_err(|e| format!("无法读取 ZIP 文件：{e}"))?;
    let scheme = inspect_zip(target, &bytes)?;
    let label = match &scheme {
        ZipScheme::ZipCrypto { .. } => "ZipCrypto",
        ZipScheme::Aes { key_len, .. } => match key_len {
            16 => "WinZip AES-128",
            24 => "WinZip AES-192",
            _ => "WinZip AES-256",
        },
    };
    let summary = format!(
        "GPU 加速 · 内置 wgpu ZIP 内核（{}）· {} 个字符 · 长度 {}-{}",
        label,
        chars.len(),
        request.min_len,
        request.max_len
    );
    Ok(Some(GpuZipPlan {
        target: target.to_path_buf(),
        verifier,
        total,
        summary,
        charset: chars,
        min_len: request.min_len,
        max_len: request.max_len,
        scheme,
    }))
}

enum GpuPhase {
    Running,
    Fallback,
    Done,
}

struct GpuState {
    phase: GpuPhase,
    started: Instant,
    attempts: u64,
    total: u128,
    paused: bool,
    paused_accum_ms: u64,
    pause_started: Option<Instant>,
    outcome: Option<Outcome>,
    fallback_handle: Option<TaskHandle>,
    note: String,
}

struct GpuShared {
    stop: AtomicBool,
    reported: AtomicBool,
    state: Mutex<GpuState>,
}

pub struct GpuZipTask {
    shared: Arc<GpuShared>,
}

impl GpuZipTask {
    pub fn spawn(plan: GpuZipPlan, fallback: Option<PreparedTask>) -> Self {
        let shared = Arc::new(GpuShared {
            stop: AtomicBool::new(false),
            reported: AtomicBool::new(false),
            state: Mutex::new(GpuState {
                phase: GpuPhase::Running,
                started: Instant::now(),
                attempts: 0,
                total: plan.total,
                paused: false,
                paused_accum_ms: 0,
                pause_started: None,
                outcome: None,
                fallback_handle: None,
                note: String::new(),
            }),
        });
        let s2 = shared.clone();
        let _ = std::thread::Builder::new()
            .name("fileunlock-gpuzip".into())
            .spawn(move || run_task(s2, plan, fallback));
        Self { shared }
    }

    pub fn snapshot(&self) -> TaskSnapshot {
        let st = self.shared.state.lock().unwrap();
        if matches!(st.phase, GpuPhase::Fallback)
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
            total: st.total,
            elapsed_ms: wall.saturating_sub(paused),
            paused: st.paused,
            progress_percent: None,
            speed_hint: None,
            eta_hint: None,
            note: if st.note.is_empty() { None } else { Some(st.note.clone()) },
        }
    }

    pub fn pause(&self) {
        let mut st = self.shared.state.lock().unwrap();
        if matches!(st.phase, GpuPhase::Fallback) {
            if let Some(h) = st.fallback_handle.as_ref() {
                h.pause();
            }
            return;
        }
        if !st.paused {
            st.paused = true;
            st.pause_started = Some(Instant::now());
        }
    }

    pub fn resume(&self) {
        let mut st = self.shared.state.lock().unwrap();
        if matches!(st.phase, GpuPhase::Fallback) {
            if let Some(h) = st.fallback_handle.as_ref() {
                h.resume();
            }
            return;
        }
        if st.paused {
            st.paused = false;
            if let Some(t) = st.pause_started.take() {
                st.paused_accum_ms = st.paused_accum_ms.saturating_add(t.elapsed().as_millis() as u64);
            }
        }
    }

    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
        let st = self.shared.state.lock().unwrap();
        if matches!(st.phase, GpuPhase::Fallback) {
            if let Some(h) = st.fallback_handle.as_ref() {
                h.stop();
            }
        }
    }

    pub fn poll(&self) -> Option<Outcome> {
        let mut st = self.shared.state.lock().unwrap();
        if matches!(st.phase, GpuPhase::Done) && !self.shared.reported.swap(true, Ordering::AcqRel) {
            return st.outcome.take();
        }
        None
    }
}

impl Drop for GpuZipTask {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
    }
}

fn elapsed_ms(shared: &GpuShared) -> u64 {
    let st = shared.state.lock().unwrap();
    let wall = st.started.elapsed().as_millis() as u64;
    let mut paused = st.paused_accum_ms;
    if let Some(t) = st.pause_started {
        paused = paused.saturating_add(t.elapsed().as_millis() as u64);
    }
    wall.saturating_sub(paused)
}

fn finish(shared: &GpuShared, outcome: Outcome) {
    let mut st = shared.state.lock().unwrap();
    st.phase = GpuPhase::Done;
    st.outcome = Some(outcome);
}

fn wait_if_paused(shared: &GpuShared) -> bool {
    loop {
        {
            let st = shared.state.lock().unwrap();
            if shared.stop.load(Ordering::Acquire) {
                return false;
            }
            if !st.paused {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn run_task(shared: Arc<GpuShared>, plan: GpuZipPlan, fallback: Option<PreparedTask>) {
    let result = pollster::block_on(run_gpu(&shared, &plan));
    match result {
        Ok(Some(password)) => {
            let ms = elapsed_ms(&shared);
            let attempts = shared.state.lock().unwrap().attempts;
            finish(
                &shared,
                Outcome::Found {
                    password,
                    attempts,
                    elapsed_ms: ms,
                },
            );
        }
        Ok(None) => {
            let ms = elapsed_ms(&shared);
            let attempts = shared.state.lock().unwrap().attempts;
            if shared.stop.load(Ordering::Acquire) {
                finish(&shared, Outcome::Stopped { attempts, elapsed_ms: ms });
            } else {
                finish(&shared, Outcome::Exhausted { attempts, elapsed_ms: ms });
            }
        }
        Err(msg) => {
            if let Some(prepared) = fallback {
                let handle = TaskHandle::spawn(prepared);
                {
                    let mut st = shared.state.lock().unwrap();
                    st.phase = GpuPhase::Fallback;
                    st.note = format!("GPU 不可用，已回退 CPU（{}）", msg);
                    st.fallback_handle = Some(handle);
                }
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let mut st = shared.state.lock().unwrap();
                    if let Some(h) = st.fallback_handle.as_ref() {
                        if let Some(outcome) = h.poll() {
                            st.phase = GpuPhase::Done;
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
                        message: format!("GPU 内核失败：{}", msg),
                        attempts,
                        elapsed_ms: ms,
                    },
                );
            }
        }
    }
}

const WGSL: &str = r#"
struct Params {
    start_lo: u32,
    start_hi: u32,
    len: u32,
    base: u32,
    charset_len: u32,
    check: u32,
    salt_len: u32,
    block_index: u32,
    verify_word: u32,
    verifier: u32,
    limit: u32,
    pad0: u32,
    header: vec4<u32>,
    charset: array<vec4<u32>, 32>,
};

struct Output {
    count: atomic<u32>,
    pad: u32,
    hits: array<u32, 131072>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read_write> out: Output;

fn decode_index(start_lo: u32, start_hi: u32, gid: u32, len: u32, base: u32) -> array<u32, 32> {
    var digits: array<u32, 32>;
    var lo = start_lo + gid;
    var hi = start_hi;
    if (lo < start_lo) {
        hi = hi + 1u;
    }
    for (var pos = 0u; pos < len; pos = pos + 1u) {
        let q_hi = hi / base;
        let rem_hi = hi % base;
        let x = rem_hi * 65536u + (lo >> 16u);
        let q2 = x / base;
        let r2 = x % base;
        let y = r2 * 65536u + (lo & 0xFFFFu);
        let q1 = y / base;
        let r = y % base;
        hi = q_hi;
        lo = (q2 << 16u) | q1;
        digits[len - 1u - pos] = r;
    }
    return digits;
}

fn crc_update(crc: u32, b: u32) -> u32 {
    var c = crc ^ b;
    for (var i = 0u; i < 8u; i = i + 1u) {
        if ((c & 1u) != 0u) {
            c = (c >> 1u) ^ 0xEDB88320u;
        } else {
            c = c >> 1u;
        }
    }
    return c;
}

fn update_keys(k0: ptr<function, u32>, k1: ptr<function, u32>, k2: ptr<function, u32>, c: u32) {
    *k0 = crc_update(*k0, c & 0xFFu);
    *k1 = (*k1 + (*k0 & 0xFFu)) * 134775813u + 1u;
    *k2 = crc_update(*k2, (*k1 >> 24u) & 0xFFu);
}

@compute @workgroup_size(128)
fn main_zipcrypto(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= p.limit) {
        return;
    }
    let digits = decode_index(p.start_lo, p.start_hi, gid.x, p.len, p.base);
    var k0 = 0x12345678u;
    var k1 = 0x23456789u;
    var k2 = 0x34567890u;
    for (var i = 0u; i < p.len; i = i + 1u) {
        let d = digits[i];
        update_keys(&k0, &k1, &k2, p.charset[d / 4u][d % 4u]);
    }
    var last = 0u;
    for (var i = 0u; i < 12u; i = i + 1u) {
        let word = p.header[i / 4u];
        let cipher = (word >> ((i % 4u) * 8u)) & 0xFFu;
        let temp = (k2 | 2u) & 0xFFFFu;
        let keyb = ((temp * (temp ^ 1u)) >> 8u) & 0xFFu;
        let plain = (cipher ^ keyb) & 0xFFu;
        update_keys(&k0, &k1, &k2, plain);
        last = plain;
    }
    if (last == (p.check & 0xFFu)) {
        let lo = p.start_lo + gid.x;
        var hi = p.start_hi;
        if (lo < p.start_lo) {
            hi = hi + 1u;
        }
        let idx = atomicAdd(&out.count, 1u);
        if (idx < 65536u) {
            out.hits[idx * 2u] = lo;
            out.hits[idx * 2u + 1u] = hi;
        }
    }
}

fn rotl32(x: u32, n: u32) -> u32 {
    return (x << n) | (x >> (32u - n));
}

fn sha1_init() -> array<u32, 5> {
    return array<u32, 5>(0x67452301u, 0xEFCDAB89u, 0x98BADCFEu, 0x10325476u, 0xC3D2E1F0u);
}

fn sha1_compress(state: array<u32, 5>, block: array<u32, 16>) -> array<u32, 5> {
    var w: array<u32, 80>;
    for (var i = 0u; i < 16u; i = i + 1u) {
        w[i] = block[i];
    }
    for (var i = 16u; i < 80u; i = i + 1u) {
        w[i] = rotl32(w[i - 3u] ^ w[i - 8u] ^ w[i - 14u] ^ w[i - 16u], 1u);
    }
    var a = state[0];
    var b = state[1];
    var c = state[2];
    var d = state[3];
    var e = state[4];
    for (var i = 0u; i < 80u; i = i + 1u) {
        var f: u32;
        var k: u32;
        if (i < 20u) {
            f = (b & c) | ((~b) & d);
            k = 0x5A827999u;
        } else if (i < 40u) {
            f = b ^ c ^ d;
            k = 0x6ED9EBA1u;
        } else if (i < 60u) {
            f = (b & c) | (b & d) | (c & d);
            k = 0x8F1BBCDCu;
        } else {
            f = b ^ c ^ d;
            k = 0xCA62C1D6u;
        }
        let temp = rotl32(a, 5u) + f + e + k + w[i];
        e = d;
        d = c;
        c = rotl32(b, 30u);
        b = a;
        a = temp;
    }
    return array<u32, 5>(state[0] + a, state[1] + b, state[2] + c, state[3] + d, state[4] + e);
}

fn hmac_sha1(ipad: array<u32, 16>, opad: array<u32, 16>, msg: array<u32, 5>, msg_len: u32) -> array<u32, 5> {
    var st = sha1_compress(sha1_init(), ipad);
    var blk: array<u32, 16>;
    let full_words = msg_len / 4u;
    for (var i = 0u; i < 5u; i = i + 1u) {
        if (i < full_words) {
            blk[i] = msg[i];
        }
    }
    blk[full_words] = 0x80000000u;
    blk[15] = (64u + msg_len) * 8u;
    st = sha1_compress(st, blk);

    var st2 = sha1_compress(sha1_init(), opad);
    var blk2: array<u32, 16>;
    for (var i = 0u; i < 5u; i = i + 1u) {
        blk2[i] = st[i];
    }
    blk2[5] = 0x80000000u;
    blk2[15] = 672u;
    return sha1_compress(st2, blk2);
}

@compute @workgroup_size(128)
fn main_aes(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= p.limit) {
        return;
    }
    let digits = decode_index(p.start_lo, p.start_hi, gid.x, p.len, p.base);
    var ipad: array<u32, 16>;
    var opad: array<u32, 16>;
    for (var j = 0u; j < 16u; j = j + 1u) {
        var word = 0u;
        for (var k = 0u; k < 4u; k = k + 1u) {
            let pos = j * 4u + k;
            var byte = 0u;
            if (pos < p.len) {
                let d = digits[pos];
                byte = p.charset[d / 4u][d % 4u] & 0xFFu;
            }
            word = (word << 8u) | byte;
        }
        ipad[j] = word ^ 0x36363636u;
        opad[j] = word ^ 0x5C5C5C5Cu;
    }
    var msg: array<u32, 5>;
    for (var i = 0u; i < 4u; i = i + 1u) {
        msg[i] = p.header[i];
    }
    msg[p.salt_len / 4u] = p.block_index;
    let msg_len = p.salt_len + 4u;
    var u = hmac_sha1(ipad, opad, msg, msg_len);
    var t = u;
    for (var j = 1u; j < 1000u; j = j + 1u) {
        u = hmac_sha1(ipad, opad, u, 20u);
        for (var k = 0u; k < 5u; k = k + 1u) {
            t[k] = t[k] ^ u[k];
        }
    }
    let w = t[p.verify_word];
    let b0 = (w >> 24u) & 0xFFu;
    let b1 = (w >> 16u) & 0xFFu;
    let v0 = p.verifier & 0xFFu;
    let v1 = (p.verifier >> 8u) & 0xFFu;
    if (b0 == v0 && b1 == v1) {
        let lo = p.start_lo + gid.x;
        var hi = p.start_hi;
        if (lo < p.start_lo) {
            hi = hi + 1u;
        }
        let idx = atomicAdd(&out.count, 1u);
        if (idx < 65536u) {
            out.hits[idx * 2u] = lo;
            out.hits[idx * 2u + 1u] = hi;
        }
    }
}
"#;

struct GpuCtx {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline_crypto: wgpu::ComputePipeline,
    pipeline_aes: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    params_buf: wgpu::Buffer,
    output_buf: wgpu::Buffer,
    readback_buf: wgpu::Buffer,
    adapter_name: String,
}

fn init_gpu() -> Result<GpuCtx, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: Default::default(),
        backend_options: Default::default(),
        display: None,
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .map_err(|e| format!("无法获取 GPU 适配器：{e}"))?;
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu {
        return Err("仅找到 CPU 软件适配器".into());
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("fileunlock-gpu"),
        ..Default::default()
    }))
    .map_err(|e| format!("无法创建 GPU 设备：{e}"))?;

    let error_guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("zip-gpu-shader"),
        source: wgpu::ShaderSource::Wgsl(WGSL.into()),
    });
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("zip-gpu-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("zip-gpu-layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let make_pipeline = |entry: &str| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("zip-gpu-pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    let pipeline_crypto = make_pipeline("main_zipcrypto");
    let pipeline_aes = make_pipeline("main_aes");

    let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("zip-gpu-params"),
        size: PARAMS_SIZE as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let output_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("zip-gpu-output"),
        size: OUT_SIZE,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("zip-gpu-readback"),
        size: OUT_SIZE,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let validation = pollster::block_on(error_guard.pop());
    if let Some(err) = validation {
        let info = pollster::block_on(shader.get_compilation_info());
        let detail = info
            .messages
            .iter()
            .map(|m| format!("{}: {:?}", m.message, m.location))
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(format!("GPU 着色器校验失败：{err} {detail}"));
    }

    Ok(GpuCtx {
        device,
        queue,
        pipeline_crypto,
        pipeline_aes,
        bind_group_layout,
        params_buf,
        output_buf,
        readback_buf,
        adapter_name: info.name,
    })
}

fn put_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

struct BatchParams {
    start: u64,
    limit: u32,
    len: u32,
    base: u32,
    charset_len: u32,
    check: u32,
    salt_len: u32,
    block_index: u32,
    verify_word: u32,
    verifier: u32,
    header: [u32; 4],
    charset: Vec<char>,
}

fn build_params(p: &BatchParams) -> [u8; PARAMS_SIZE] {
    let mut buf = [0u8; PARAMS_SIZE];
    put_u32(&mut buf, 0, p.start as u32);
    put_u32(&mut buf, 4, (p.start >> 32) as u32);
    put_u32(&mut buf, 8, p.len);
    put_u32(&mut buf, 12, p.base);
    put_u32(&mut buf, 16, p.charset_len);
    put_u32(&mut buf, 20, p.check);
    put_u32(&mut buf, 24, p.salt_len);
    put_u32(&mut buf, 28, p.block_index);
    put_u32(&mut buf, 32, p.verify_word);
    put_u32(&mut buf, 36, p.verifier);
    put_u32(&mut buf, 40, p.limit);
    for i in 0..4 {
        put_u32(&mut buf, 48 + i * 4, p.header[i]);
    }
    for (i, ch) in p.charset.iter().enumerate() {
        if i >= 128 {
            break;
        }
        put_u32(&mut buf, 64 + i * 4, *ch as u32);
    }
    buf
}

fn candidate_from_index(index: u64, len: usize, chars: &[char]) -> String {
    let base = chars.len() as u128;
    let mut idx = index as u128;
    let mut buf = vec![' '; len];
    for pos in (0..len).rev() {
        buf[pos] = chars[(idx % base) as usize];
        idx /= base;
    }
    buf.into_iter().collect()
}

async fn run_gpu(shared: &Arc<GpuShared>, plan: &GpuZipPlan) -> Result<Option<String>, String> {
    let ctx = init_gpu()?;
    {
        let mut st = shared.state.lock().unwrap();
        st.note = format!("GPU：{}", ctx.adapter_name);
    }
    let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("zip-gpu-bg"),
        layout: &ctx.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: ctx.params_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: ctx.output_buf.as_entire_binding(),
            },
        ],
    });

    let chars = &plan.charset;
    let base = chars.len() as u128;
    let is_crypto = matches!(plan.scheme, ZipScheme::ZipCrypto { .. });

    // Build scheme-specific header words / KDF parameters.
    let (header, salt_len, block_index, verify_word, verifier, check): (
        [u32; 4],
        u32,
        u32,
        u32,
        u32,
        u32,
    ) = match &plan.scheme {
        ZipScheme::ZipCrypto { header, check } => {
            let mut words = [0u32; 4];
            for i in 0..3 {
                words[i] = u32::from_le_bytes([
                    header[i * 4],
                    header[i * 4 + 1],
                    header[i * 4 + 2],
                    header[i * 4 + 3],
                ]);
            }
            (words, 0, 0, 0, 0, *check as u32)
        }
        ZipScheme::Aes {
            salt,
            verifier,
            key_len,
        } => {
            let mut words = [0u32; 4];
            for i in 0..salt.len() / 4 {
                words[i] = u32::from_be_bytes([
                    salt[i * 4],
                    salt[i * 4 + 1],
                    salt[i * 4 + 2],
                    salt[i * 4 + 3],
                ]);
            }
            let dk_len = 2 * key_len + 2;
            let block_index = (dk_len + 19) / 20;
            let offset = (dk_len - 2) - (block_index - 1) * 20;
            let verify_word = (offset / 4) as u32;
            let verifier_val = verifier[0] as u32 | ((verifier[1] as u32) << 8);
            (
                words,
                salt.len() as u32,
                block_index as u32,
                verify_word,
                verifier_val,
                0,
            )
        }
    };

    let mut processed: u64 = 0;
    for len in plan.min_len..=plan.max_len {
        let count_u128 = pow_sat(base, len);
        if count_u128 > u64::MAX as u128 {
            return Err("候选长度超出 GPU 索引范围".into());
        }
        let count = count_u128 as u64;
        let batch_size: u64 = if is_crypto {
            2048 * WG as u64
        } else {
            16384 * WG as u64
        };
        let mut offset: u64 = 0;
        while offset < count {
            if !wait_if_paused(shared) {
                return Ok(None);
            }
            let remaining = count - offset;
            let this_batch = remaining.min(batch_size);
            let groups = ((this_batch + WG as u64 - 1) / WG as u64) as u32;
            let params = BatchParams {
                start: offset,
                limit: this_batch as u32,
                len: len as u32,
                base: base as u32,
                charset_len: chars.len() as u32,
                check,
                salt_len,
                block_index,
                verify_word,
                verifier,
                header,
                charset: chars.clone(),
            };
            let bytes = build_params(&params);
            ctx.queue.write_buffer(&ctx.params_buf, 0, &bytes);
            ctx.queue.write_buffer(&ctx.output_buf, 0, &[0u8; 8]);

            let mut encoder = ctx
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("zip-gpu-encoder"),
                });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("zip-gpu-pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(if is_crypto {
                    &ctx.pipeline_crypto
                } else {
                    &ctx.pipeline_aes
                });
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups(groups, 1, 1);
            }
            encoder.copy_buffer_to_buffer(&ctx.output_buf, 0, &ctx.readback_buf, 0, OUT_SIZE);
            ctx.queue.submit(Some(encoder.finish()));

            let slice = ctx.readback_buf.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
            rx.recv()
                .map_err(|e| format!("GPU 回读通道关闭：{e}"))?
                .map_err(|e| format!("GPU 回读失败：{e}"))?;

            let mut hits: Vec<u64> = Vec::new();
            {
                let data = slice
                    .get_mapped_range()
                    .map_err(|e| format!("GPU 映射失败：{e}"))?;
                let count_hits =
                    u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
                let n = count_hits.min(MAX_HITS);
                for i in 0..n {
                    let off = 8 + i * 8;
                    let lo = u32::from_le_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]);
                    let hi = u32::from_le_bytes([
                        data[off + 4],
                        data[off + 5],
                        data[off + 6],
                        data[off + 7],
                    ]);
                    let idx = ((hi as u64) << 32) | lo as u64;
                    if idx < this_batch {
                        hits.push(offset + idx);
                    }
                }
            }
            ctx.readback_buf.unmap();

            for idx in hits {
                let pw = candidate_from_index(idx, len, chars);
                match plan.verifier.verify(&pw) {
                    VerifyOutcome::Correct => {
                        processed += this_batch;
                        let mut st = shared.state.lock().unwrap();
                        st.attempts = st.attempts.saturating_add(this_batch);
                        return Ok(Some(pw));
                    }
                    VerifyOutcome::Wrong => {}
                    VerifyOutcome::Fatal(msg) => return Err(msg),
                }
            }

            processed += this_batch;
            {
                let mut st = shared.state.lock().unwrap();
                st.attempts = st.attempts.saturating_add(this_batch);
            }
            offset += this_batch;
            if shared.stop.load(Ordering::Acquire) {
                return Ok(None);
            }
        }
    }
    let _ = processed;
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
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
        zw.write_all(b"hello fileunlock gpu test data 1234567890")
            .unwrap();
        zw.finish().unwrap();
    }

    fn run_task(plan: GpuZipPlan) -> Option<Outcome> {
        let handle = GpuZipTask::spawn(plan, None);
        loop {
            std::thread::sleep(Duration::from_millis(50));
            if let Some(o) = handle.poll() {
                return Some(o);
            }
        }
    }

    fn make_request() -> TaskRequest {
        TaskRequest {
            mode: super::super::task::Mode::Gpu,
            charset: "abc123".into(),
            min_len: 1,
            max_len: 6,
            mask: String::new(),
            wordlist_path: None,
            variants: false,
            threads: 0,
        }
    }

    #[test]
    fn gpu_zipcrypto_finds_password() {
        let dir = std::env::temp_dir().join("fileunlock_gpu_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crypto.zip");
        make_zip(&path, "abc123", false);
        let verifier = Arc::new(Verifier::new(&path, Format::Zip).unwrap());
        let plan = plan(&make_request(), &path, Format::Zip, verifier)
            .unwrap()
            .expect("gpu plan for zipcrypto");
        match run_task(plan) {
            Some(Outcome::Found { password, .. }) => assert_eq!(password, "abc123"),
            other => panic!("unexpected outcome: {:?}", other),
        }
    }

    #[test]
    fn gpu_aes256_finds_password() {
        let dir = std::env::temp_dir().join("fileunlock_gpu_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("aes.zip");
        make_zip(&path, "abc123", true);
        let verifier = Arc::new(Verifier::new(&path, Format::Zip).unwrap());
        let plan = plan(&make_request(), &path, Format::Zip, verifier)
            .unwrap()
            .expect("gpu plan for aes");
        match run_task(plan) {
            Some(Outcome::Found { password, .. }) => assert_eq!(password, "abc123"),
            other => panic!("unexpected outcome: {:?}", other),
        }
    }
}
