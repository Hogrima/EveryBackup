//! Stand-in for the NSIS installer and for the installed app in the update tests.
//! Named EveryBackup.exe it records that it was started; otherwise it behaves like a
//! silent setup: `/S /D=<folder>` replaces EveryBackup.exe in that folder.
//! It only ever writes to the folder it is given or lives in.
use std::{env, fs, io::Write};
fn main() {
    let exe = env::current_exe().unwrap();
    let here = exe.parent().unwrap().to_path_buf();
    let args: Vec<String> = env::args().skip(1).collect();
    if exe.file_name().unwrap() == "EveryBackup.exe" {
        fs::write(here.join("launched.txt"), args.join("|")).unwrap();
        return;
    }
    // Like NSIS: everything after /D= belongs to the folder, spaces included.
    let Some(at) = args.iter().position(|a| a.starts_with("/D=")) else {
        return;
    };
    let target = std::path::PathBuf::from(args[at..].join(" ")[3..].to_string());
    fs::write(here.join("setup-args.txt"), args.join("|")).unwrap();
    if here.join("fail").exists() {
        std::process::exit(2);
    }
    if here.join("noop").exists() {
        return;
    }
    let app = target.join("EveryBackup.exe");
    fs::copy(&exe, &app).unwrap();
    let mut f = fs::OpenOptions::new().append(true).open(&app).unwrap();
    f.write_all(b"new version").unwrap();
}
