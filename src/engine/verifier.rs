use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Zip,
    SevenZ,
    Rar,
    Pdf,
    Office,
}

impl Format {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "zip" | "zipx" => Some(Self::Zip),
            "7z" => Some(Self::SevenZ),
            "rar" => Some(Self::Rar),
            "pdf" => Some(Self::Pdf),
            "docx" | "xlsx" | "pptx" | "doc" | "xls" | "ppt" => Some(Self::Office),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Zip => "ZIP",
            Self::SevenZ => "7Z",
            Self::Rar => "RAR",
            Self::Pdf => "PDF",
            Self::Office => "Office",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyOutcome {
    Correct,
    Wrong,
    Fatal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeResult {
    Encrypted,
    Unencrypted,
    Invalid(String),
}

pub struct Verifier {
    path: PathBuf,
    format: Format,
    bytes: Arc<Vec<u8>>,
}

impl Verifier {
    pub fn new(path: &Path, format: Format) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("无法读取文件：{e}"))?;
        if bytes.is_empty() {
            return Err("文件为空".into());
        }
        check_magic(format, &bytes)?;
        Ok(Self {
            path: path.to_path_buf(),
            format,
            bytes: Arc::new(bytes),
        })
    }

    pub fn format(&self) -> Format {
        self.format
    }

    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    pub fn probe(&self) -> ProbeResult {
        match self.verify("") {
            VerifyOutcome::Correct => ProbeResult::Unencrypted,
            VerifyOutcome::Wrong => ProbeResult::Encrypted,
            VerifyOutcome::Fatal(msg) => ProbeResult::Invalid(msg),
        }
    }

    pub fn verify(&self, password: &str) -> VerifyOutcome {
        match self.format {
            Format::Zip => self.verify_zip(password),
            Format::SevenZ => self.verify_7z(password),
            Format::Rar => self.verify_rar(password),
            Format::Pdf => self.verify_pdf(password),
            Format::Office => self.verify_office(password),
        }
    }

    fn verify_zip(&self, password: &str) -> VerifyOutcome {
        let reader = Cursor::new(self.bytes.as_slice());
        let mut archive = match zip::ZipArchive::new(reader) {
            Ok(a) => a,
            Err(e) => return VerifyOutcome::Fatal(format!("无法解析 ZIP 文件：{e}")),
        };
        for i in 0..archive.len() {
            let mut file = match archive.by_index_decrypt(i, password.as_bytes()) {
                Ok(f) => f,
                Err(zip::result::ZipError::InvalidPassword) => return VerifyOutcome::Wrong,
                Err(zip::result::ZipError::UnsupportedArchive(msg)) => {
                    return VerifyOutcome::Fatal(format!("不支持的 ZIP 特性：{msg}"));
                }
                Err(e) => return VerifyOutcome::Fatal(format!("ZIP 读取失败：{e}")),
            };
            if !file.encrypted() {
                continue;
            }
            let mut sink = std::io::sink();
            match std::io::copy(&mut file, &mut sink) {
                Ok(_) => return VerifyOutcome::Correct,
                Err(_) => return VerifyOutcome::Wrong,
            }
        }
        VerifyOutcome::Correct
    }

    fn verify_7z(&self, password: &str) -> VerifyOutcome {
        use sevenz_rust2::{ArchiveReader, Password};
        let reader = Cursor::new(self.bytes.as_slice());
        let mut archive = match ArchiveReader::new(reader, Password::from(password)) {
            Ok(a) => a,
            Err(_) => return VerifyOutcome::Wrong,
        };
        let res = archive.for_each_entries(|entry, r| {
            if entry.is_directory {
                return Ok(true);
            }
            let mut sink = std::io::sink();
            std::io::copy(r, &mut sink)?;
            Ok(false)
        });
        match res {
            Ok(()) => VerifyOutcome::Correct,
            Err(_) => VerifyOutcome::Wrong,
        }
    }

    fn verify_rar(&self, password: &str) -> VerifyOutcome {
        use unrar_rs::RarArchive;
        let file = match std::fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) => return VerifyOutcome::Fatal(format!("无法读取 RAR 文件：{e}")),
        };
        let mut archive = match RarArchive::open_with_password(file, password) {
            Ok(a) => a,
            Err(_) => return VerifyOutcome::Wrong,
        };
        let len = archive.len();
        for i in 0..len {
            let entry = match archive.by_index(i) {
                Ok(e) => e,
                Err(_) => return VerifyOutcome::Wrong,
            };
            if entry.is_dir() {
                continue;
            }
            let mut sink = std::io::sink();
            match entry.copy_to(&mut sink) {
                Ok(_) => return VerifyOutcome::Correct,
                Err(_) => return VerifyOutcome::Wrong,
            }
        }
        VerifyOutcome::Correct
    }

    fn verify_pdf(&self, password: &str) -> VerifyOutcome {
        let options = lopdf::LoadOptions::with_password(password);
        match lopdf::Document::load_mem_with_options(self.bytes.as_slice(), options) {
            Ok(_) => VerifyOutcome::Correct,
            Err(_) => VerifyOutcome::Wrong,
        }
    }

    fn verify_office(&self, password: &str) -> VerifyOutcome {
        match office_crypto::decrypt_from_file(&self.path, password) {
            Ok(_) => VerifyOutcome::Correct,
            Err(office_crypto::DecryptError::Unimplemented(msg)) => {
                VerifyOutcome::Fatal(format!("不支持的 Office 加密方式：{msg}"))
            }
            Err(_) => VerifyOutcome::Wrong,
        }
    }
}

fn check_magic(format: Format, bytes: &[u8]) -> Result<(), String> {
    let ok = match format {
        Format::Zip => {
            bytes.starts_with(b"PK\x03\x04")
                || bytes.starts_with(b"PK\x05\x06")
                || bytes.starts_with(b"PK\x07\x08")
        }
        Format::SevenZ => bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]),
        Format::Rar => bytes.starts_with(b"Rar!\x1A\x07"),
        Format::Pdf => bytes.starts_with(b"%PDF-"),
        Format::Office => bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]),
    };
    if ok {
        return Ok(());
    }
    let msg = match format {
        Format::Office => "该文件不是受密码保护的 Office 文档（仅支持加密的 docx / xlsx / pptx / doc / ppt）".to_string(),
        _ => format!("文件内容不是有效的 {} 格式", format.label()),
    };
    Err(msg)
}
