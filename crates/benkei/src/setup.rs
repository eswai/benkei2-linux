//! `benkei doctor` and `benkei omarchy-setup`.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config;
use crate::devices;
use crate::ime::Ime;

pub const PLUGIN_ID: &str = "eswai.benkei";
const SYSTEM_PLUGIN_DIR: &str = "/usr/share/benkei/omarchy-plugin";

fn check(ok: bool, what: &str, hint: &str) -> bool {
    if ok {
        println!("  ok   {what}");
    } else {
        println!("  NG   {what}\n       {hint}");
    }
    ok
}

pub fn doctor() -> Result<(), String> {
    println!("benkei doctor");
    let mut all = true;

    let uinput = OpenOptions::new().write(true).open("/dev/uinput").is_ok();
    all &= check(
        uinput,
        "/dev/uinput is writable",
        "install the package's udev rule, then: sudo modprobe uinput && sudo udevadm trigger (or reboot)",
    );

    let keyboards = devices::scan(&Default::default(), &|_| true);
    let readable: Vec<_> = keyboards.iter().filter(|(p, _)| std::fs::File::open(p).is_ok()).collect();
    all &= check(
        !readable.is_empty(),
        &format!(
            "keyboards are readable ({})",
            if readable.is_empty() {
                "none".to_string()
            } else {
                readable.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ")
            }
        ),
        "add yourself to the input group and log in again: sudo gpasswd -a $USER input",
    );

    all &= check(Ime::new().reachable(), "fcitx5 answers on D-Bus", "start fcitx5 (Omarchy: omarchy-fcitx5.service)");

    all &= check(
        which("wtype"),
        "wtype is installed (for symbols typed directly)",
        "sudo pacman -S wtype",
    );

    let active = Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "benkei.service"])
        .status()
        .is_ok_and(|s| s.success());
    all &= check(active, "benkei.service is running", "systemctl --user enable --now benkei.service");

    if all {
        println!("all good");
        Ok(())
    } else {
        Err("some checks failed".into())
    }
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|p| p.join(cmd).is_file()))
}

/// Where the bar widget's files are: an explicit path, the packaged copy,
/// or the source tree when run from a checkout.
fn plugin_source(arg: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = arg {
        return Ok(PathBuf::from(p));
    }
    if Path::new(SYSTEM_PLUGIN_DIR).join("manifest.json").exists() {
        return Ok(SYSTEM_PLUGIN_DIR.into());
    }
    let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../omarchy-plugin");
    if dev.join("manifest.json").exists() {
        return dev.canonicalize().map_err(|e| e.to_string());
    }
    Err(format!("bar widget not found in {SYSTEM_PLUGIN_DIR}; pass its directory: benkei omarchy-setup DIR"))
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    println!("$ {program} {}", args.join(" "));
    let status = Command::new(program).args(args).status().map_err(|e| format!("{program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program} failed ({status})")) }
}

pub fn omarchy_setup(plugin_dir: Option<&str>) -> Result<(), String> {
    let source = plugin_source(plugin_dir)?;
    let plugins = config::xdg_config_home().join("omarchy/plugins");
    let target = plugins.join(PLUGIN_ID);
    std::fs::create_dir_all(&plugins).map_err(|e| e.to_string())?;

    // A symlink keeps the widget updated with the package.
    match std::fs::symlink_metadata(&target) {
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(&target).map_err(|e| e.to_string())?,
        Ok(_) => return Err(format!("{} exists and is not a symlink; remove it first", target.display())),
        Err(_) => {}
    }
    std::os::unix::fs::symlink(&source, &target).map_err(|e| e.to_string())?;
    println!("linked {} -> {}", target.display(), source.display());

    // Let the running shell see the new plugin, then place it on the bar.
    let _ = run("omarchy-shell", &["shell", "rescanPlugins"]);
    run("omarchy", &["plugin", "enable", PLUGIN_ID, "right"])?;

    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "--now", "benkei.service"])?;

    println!("\ndone. Run `benkei doctor` if the bar shows benkei as stopped.");
    Ok(())
}
