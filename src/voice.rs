use std::io::Write;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Speak text with the Windows SAPI speech synthesizer (non-blocking).
pub fn speak(text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let script = "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = 1; $s.Speak([Console]::In.ReadToEnd())";
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        script,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if let Ok(mut child) = cmd.spawn()
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(text.as_bytes());
    }
}

#[cfg(windows)]
fn mci(cmd: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn mciSendStringW(
            lpstrCommand: *const u16,
            lpstrReturnString: *mut u16,
            uReturnLength: u32,
            hwndCallback: *mut core::ffi::c_void,
        ) -> u32;
    }
    let wide: Vec<u16> = OsStr::new(cmd).encode_wide().chain(Some(0)).collect();
    unsafe {
        mciSendStringW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        );
    }
}

pub fn play_music(path: &str) {
    let path = path.trim();
    if path.is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        mci("stop fileunlock_bgm");
        mci("close fileunlock_bgm");
        let open = format!("open \"{}\" alias fileunlock_bgm", path);
        mci(&open);
        mci("play fileunlock_bgm");
    }
}

pub fn stop_music() {
    #[cfg(windows)]
    {
        mci("stop fileunlock_bgm");
        mci("close fileunlock_bgm");
    }
}
