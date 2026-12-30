use std::sync::{Mutex, OnceLock};

use aes::Aes256;
use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use base64::Engine;
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

pub fn b64_encode(input: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(input.as_bytes())
}

pub fn b64_decode(input: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(input.trim())
        .map_err(|e| format!("Base64 解码失败：{e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("结果不是有效的 UTF-8：{e}"))
}

pub fn hash_hex(alg: &str, input: &str) -> Result<String, String> {
    let data = input.as_bytes();
    let bytes: Vec<u8> = match alg {
        "MD5" => Md5::digest(data).to_vec(),
        "SHA1" => Sha1::digest(data).to_vec(),
        "SHA256" => Sha256::digest(data).to_vec(),
        "SHA512" => Sha512::digest(data).to_vec(),
        _ => return Err("不支持的哈希算法".into()),
    };
    Ok(bytes.iter().map(|b| format!("{:02x}", b)).collect())
}

fn aes_key(passphrase: &str) -> [u8; 32] {
    Sha256::digest(passphrase.as_bytes()).into()
}

fn pkcs7_pad(data: &[u8]) -> Vec<u8> {
    let pad = 16 - (data.len() % 16);
    let mut out = data.to_vec();
    out.extend(std::iter::repeat_n(pad as u8, pad));
    out
}

/// AES-256-CBC with a SHA-256 derived key and a random IV.
/// Output is base64(IV || ciphertext).
pub fn aes_encrypt(passphrase: &str, plaintext: &str) -> Result<String, String> {
    let key = aes_key(passphrase);
    let cipher = Aes256::new(Array::from_slice(&key));
    let mut iv = [0u8; 16];
    rand::fill(&mut iv);
    let mut data = pkcs7_pad(plaintext.as_bytes());
    let mut prev = iv;
    for chunk in data.chunks_mut(16) {
        for i in 0..16 {
            chunk[i] ^= prev[i];
        }
        let mut block = Array::clone_from_slice(chunk);
        cipher.encrypt_block(&mut block);
        chunk.copy_from_slice(block.as_slice());
        prev.copy_from_slice(chunk);
    }
    let mut out = iv.to_vec();
    out.extend_from_slice(&data);
    Ok(base64::engine::general_purpose::STANDARD.encode(out))
}

pub fn aes_decrypt(passphrase: &str, ciphertext_b64: &str) -> Result<String, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(ciphertext_b64.trim())
        .map_err(|e| format!("Base64 解码失败：{e}"))?;
    if raw.len() < 32 || (raw.len() - 16) % 16 != 0 {
        return Err("密文长度无效".into());
    }
    let key = aes_key(passphrase);
    let cipher = Aes256::new(Array::from_slice(&key));
    let mut prev: [u8; 16] = raw[..16].try_into().unwrap();
    let mut data = raw[16..].to_vec();
    for chunk in data.chunks_mut(16) {
        let saved: [u8; 16] = chunk.try_into().unwrap();
        let mut block = Array::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        for i in 0..16 {
            chunk[i] = block.as_slice()[i] ^ prev[i];
        }
        prev = saved;
    }
    let pad = *data.last().ok_or("密文为空")? as usize;
    if pad == 0 || pad > 16 || pad > data.len() {
        return Err("密码错误或密文已损坏".into());
    }
    let tail_ok = data[data.len() - pad..].iter().all(|b| *b as usize == pad);
    if !tail_ok {
        return Err("密码错误或密文已损坏".into());
    }
    data.truncate(data.len() - pad);
    String::from_utf8(data).map_err(|e| format!("解密结果不是有效的 UTF-8：{e}"))
}

pub struct ProcRow {
    pub pid: u32,
    pub name: String,
    pub memory: u64,
}

pub struct DiskRow {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub free: u64,
}

pub fn system_info_text() -> String {
    let Ok(mut sys) = sysinfo::System::new_all() else {
        return "系统信息不可用".into();
    };
    sys.refresh_all();
    let os_name = sysinfo::System::name().unwrap_or_else(|_| "Windows".into());
    let os_ver = sysinfo::System::os_version().unwrap_or_default();
    let host = sysinfo::System::host_name().unwrap_or_else(|_| "未知".into());
    let cpu = sys
        .cpus()
        .first()
        .map(|c| c.brand().to_string())
        .unwrap_or_else(|| "未知".into());
    let cores = sys.cpus().len();
    let total_mem = sys.total_memory();
    let used_mem = sys.used_memory();
    let gpu = crate::engine::hashcat::gpu_name().unwrap_or_else(|| "未检测到 NVIDIA 显卡".into());
    format!(
        "操作系统：{} {}\n主机名：{}\n处理器：{}\n逻辑核心：{}\n内存：{} / {}\n显卡：{}",
        os_name,
        os_ver,
        host,
        cpu,
        cores,
        crate::engine::format_size(used_mem),
        crate::engine::format_size(total_mem),
        gpu
    )
}

pub fn process_list() -> Vec<ProcRow> {
    let Ok(mut sys) = sysinfo::System::new_all() else {
        return Vec::new();
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let mut rows: Vec<ProcRow> = sys
        .processes()
        .iter()
        .map(|(pid, p)| ProcRow {
            pid: pid.as_u32(),
            name: p.name().to_string_lossy().to_string(),
            memory: p.memory(),
        })
        .collect();
    rows.sort_by(|a, b| b.memory.cmp(&a.memory));
    rows.truncate(100);
    rows
}

pub fn kill_process(pid: u32) -> bool {
    let Ok(mut sys) = sysinfo::System::new_all() else {
        return false;
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
        p.kill()
    } else {
        false
    }
}

pub fn disk_list() -> Vec<DiskRow> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let Ok(disks) = disks else {
        return Vec::new();
    };
    disks
        .iter()
        .map(|d| DiskRow {
            name: d.name().to_string_lossy().to_string(),
            mount: d.mount_point().display().to_string(),
            total: d.total_space(),
            free: d.available_space(),
        })
        .collect()
}

static PERF_SYS: OnceLock<Mutex<Option<sysinfo::System>>> = OnceLock::new();

/// (cpu_usage_percent, used_memory_bytes, total_memory_bytes)
pub fn perf_snapshot() -> (f32, u64, u64) {
    let cell = PERF_SYS.get_or_init(|| Mutex::new(sysinfo::System::new().ok()));
    let mut guard = cell.lock().unwrap();
    let Some(sys) = guard.as_mut() else {
        return (0.0, 0, 0);
    };
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let cpu = sys.cpus().first().map(|c| c.usage()).unwrap_or(0.0);
    (cpu, sys.used_memory(), sys.total_memory())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        let enc = b64_encode("你好 FileunLock");
        assert_eq!(b64_decode(&enc).unwrap(), "你好 FileunLock");
        assert!(b64_decode("!!!not-base64!!!").is_err());
    }

    #[test]
    fn aes_roundtrip_and_wrong_password() {
        let enc = aes_encrypt("pass123", "hello 世界 FileunLock").unwrap();
        assert_eq!(aes_decrypt("pass123", &enc).unwrap(), "hello 世界 FileunLock");
        assert!(aes_decrypt("wrong", &enc).is_err());
    }

    #[test]
    fn hash_vectors() {
        assert_eq!(hash_hex("MD5", "abc").unwrap(), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash_hex("SHA1", "abc").unwrap(), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hash_hex("SHA256", "abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
