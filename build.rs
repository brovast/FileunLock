fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("FileDescription", "FileunLock - 压缩包密码恢复工具");
        res.set("ProductName", "FileunLock");
        res.set("FileVersion", "1.0.0");
        res.set("ProductVersion", "1.0.0");
        res.set("OriginalFilename", "FileunLock_v1.0.0.exe");
        res.set("LegalCopyright", "Copyright (C) 2026 brovast");
        res.set_language(0x0804);
        res.compile().expect("failed to compile Windows resources");
    }
}
