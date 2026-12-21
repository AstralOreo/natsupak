//! What this machine offers a game: wrapper programs on `PATH` and GPUs
//! (for hybrid-graphics laptops and desktops with more than one card).

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::Serialize;

/// Where an executable named `name` would be found, like `which`. A name with
/// a `/` is checked as a path.
pub fn find_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') || (cfg!(windows) && name.contains('\\')) {
        let p = PathBuf::from(name);
        return executable(&p).then_some(p);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| candidates(&dir, name))
        .find(|p| executable(p))
}

#[cfg(unix)]
fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(p: &Path) -> bool {
    p.is_file()
}

/// `dir/name`, plus `dir/name.exe` and the other `PATHEXT` endings on Windows.
fn candidates(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = vec![dir.join(name)];
    if cfg!(windows) && Path::new(name).extension().is_none() {
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        out.extend(exts.split(';').filter(|e| !e.is_empty()).map(|e| dir.join(format!("{name}{}", e.to_ascii_lowercase()))));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gpu {
    /// PCI address, e.g. `0000:01:00.0`; what `instance.toml` stores.
    pub slot: String,
    pub vendor: String,
    /// Model from the PCI ID database, when it is installed.
    pub name: Option<String>,
    /// Kernel driver: `nvidia`, `amdgpu`, `i915`, `xe`, `nouveau`, …
    pub driver: Option<String>,
    /// The GPU the desktop runs on (`boot_vga`); games use it unless told otherwise.
    pub default: bool,
}

const PCI_IDS: [&str; 2] = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];

/// GPUs the kernel exposes as DRM cards, default first.
pub fn gpus() -> Vec<Gpu> {
    let ids = PCI_IDS.iter().find_map(|p| std::fs::read_to_string(p).ok());
    gpus_in(Path::new("/sys/class/drm"), ids.as_deref())
}

fn read_trim(p: &Path) -> Option<String> {
    Some(std::fs::read_to_string(p).ok()?.trim().to_owned())
}

fn gpus_in(drm: &Path, pci_ids: Option<&str>) -> Vec<Gpu> {
    let Ok(rd) = std::fs::read_dir(drm) else { return Vec::new() };
    let mut out: Vec<Gpu> = Vec::new();
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().into_owned();
        // `card0`, not `card0-HDMI-A-1` or `renderD128`.
        if !name.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let dev = e.path().join("device");
        let Ok(real) = std::fs::canonicalize(&dev) else { continue };
        let Some(slot) = real.file_name().map(|s| s.to_string_lossy().into_owned()) else { continue };
        if out.iter().any(|g| g.slot == slot) {
            continue;
        }
        let vendor_id = read_trim(&dev.join("vendor")).unwrap_or_default();
        let device_id = read_trim(&dev.join("device")).unwrap_or_default();
        let (vendor, model) = pci_ids
            .map(|ids| lookup(ids, &vendor_id, &device_id))
            .unwrap_or((None, None));
        out.push(Gpu {
            vendor: vendor.unwrap_or_else(|| vendor_name(&vendor_id).to_owned()),
            name: model,
            driver: std::fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())),
            default: read_trim(&dev.join("boot_vga")).as_deref() == Some("1"),
            slot,
        });
    }
    out.sort_by(|a, b| (!a.default, &a.slot).cmp(&(!b.default, &b.slot)));
    out
}

fn vendor_name(id: &str) -> &'static str {
    match id {
        "0x8086" => "Intel",
        "0x10de" => "NVIDIA",
        "0x1002" => "AMD",
        _ => "Unknown vendor",
    }
}

/// Vendor and device names from a `pci.ids` file (`0x10de`, `0x2560`).
fn lookup(ids: &str, vendor: &str, device: &str) -> (Option<String>, Option<String>) {
    let v = vendor.trim_start_matches("0x").to_ascii_lowercase();
    let d = device.trim_start_matches("0x").to_ascii_lowercase();
    // Non-PCI devices have no ids: an empty one would match the first entry.
    if v.len() != 4 {
        return (None, None);
    }
    let mut lines = ids.lines();
    let Some(vendor_line) = lines.by_ref().find(|l| l.len() > 6 && l.starts_with(&v) && l.as_bytes()[4] == b' ') else {
        return (None, None);
    };
    let vendor_name = vendor_line[4..].trim().to_owned();
    let model = lines
        .take_while(|l| l.starts_with('\t') || l.starts_with('#') || l.is_empty())
        .filter(|l| !l.starts_with("\t\t"))
        .filter(|_| d.len() == 4)
        .find_map(|l| l.strip_prefix('\t')?.strip_prefix(&d)?.strip_prefix("  ").map(|n| n.trim().to_owned()));
    (Some(vendor_name), model)
}

/// Environment that makes OpenGL/Vulkan render on `gpu` instead of the
/// default one. NVIDIA's proprietary driver uses PRIME render offload; Mesa
/// drivers (AMD, Intel, nouveau) pick the card by PCI address.
pub fn gpu_env(gpu: &Gpu) -> BTreeMap<String, String> {
    let pairs: Vec<(&str, String)> = if gpu.driver.as_deref() == Some("nvidia") {
        vec![
            ("__NV_PRIME_RENDER_OFFLOAD", "1".into()),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia".into()),
            ("__VK_LAYER_NV_optimus", "NVIDIA_only".into()),
        ]
    } else {
        vec![("DRI_PRIME", format!("pci-{}", gpu.slot.replace([':', '.'], "_")))]
    };
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// Installed memory in MB (`MemTotal` in `/proc/meminfo`), if readable.
#[cfg(not(windows))]
pub fn total_memory_mb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    parse_mem_total(&text)
}

/// Installed memory in MB (`GlobalMemoryStatusEx`).
#[cfg(windows)]
pub fn total_memory_mb() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a zeroed MEMORYSTATUSEX with dwLength set is what the call expects.
    let mut s: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut s) } != 0;
    ok.then_some(s.ullTotalPhys / (1024 * 1024))
}

#[cfg_attr(windows, allow(dead_code))]
fn parse_mem_total(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mem_total() {
        assert_eq!(parse_mem_total("MemTotal:       32000000 kB\nMemFree: 1 kB\n"), Some(31250));
        assert_eq!(parse_mem_total("nothing"), None);
    }

    const IDS: &str = "# comment\n8086  Intel Corporation\n\ta721  Raptor Lake-P [UHD Graphics]\n\t\t1043 1234  Some subsystem\n10de  NVIDIA Corporation\n\t2560  GA106M [GeForce RTX 3060 Mobile / Max-Q]\n";

    #[test]
    fn looks_up_pci_names() {
        assert_eq!(
            lookup(IDS, "0x10de", "0x2560"),
            (Some("NVIDIA Corporation".into()), Some("GA106M [GeForce RTX 3060 Mobile / Max-Q]".into()))
        );
        assert_eq!(lookup(IDS, "0x8086", "0xffff"), (Some("Intel Corporation".into()), None));
        assert_eq!(lookup(IDS, "0x1234", "0x0001"), (None, None));
    }

    #[cfg(unix)]
    #[test]
    fn reads_hybrid_setup_from_sysfs() {
        let root = std::env::temp_dir().join(format!("natsu-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let card = |n: &str, slot: &str, vendor: &str, device: &str, boot: &str, driver: &str| {
            let dev = root.join("devices").join(slot);
            std::fs::create_dir_all(&dev).unwrap();
            std::fs::write(dev.join("vendor"), vendor).unwrap();
            std::fs::write(dev.join("device"), device).unwrap();
            std::fs::write(dev.join("boot_vga"), boot).unwrap();
            let drv = root.join("drivers").join(driver);
            std::fs::create_dir_all(&drv).unwrap();
            std::os::unix::fs::symlink(&drv, dev.join("driver")).unwrap();
            let c = root.join("drm").join(n);
            std::fs::create_dir_all(&c).unwrap();
            std::os::unix::fs::symlink(&dev, c.join("device")).unwrap();
        };
        card("card1", "0000:01:00.0", "0x10de\n", "0x2560\n", "0\n", "nvidia");
        card("card0", "0000:00:02.0", "0x8086\n", "0xa721\n", "1\n", "i915");
        std::fs::create_dir_all(root.join("drm/card0-eDP-1")).unwrap();

        let gpus = gpus_in(&root.join("drm"), Some(IDS));
        assert_eq!(gpus.len(), 2);
        assert!(gpus[0].default && gpus[0].driver.as_deref() == Some("i915"));
        assert_eq!(gpus[1].slot, "0000:01:00.0");
        assert_eq!(gpus[1].name.as_deref(), Some("GA106M [GeForce RTX 3060 Mobile / Max-Q]"));
        assert_eq!(gpu_env(&gpus[1])["__NV_PRIME_RENDER_OFFLOAD"], "1");
        assert_eq!(gpu_env(&gpus[0])["DRI_PRIME"], "pci-0000_00_02_0");
        std::fs::remove_dir_all(root).ok();
    }

    #[cfg(unix)]
    #[test]
    fn finds_programs() {
        assert!(find_program("sh").is_some());
        assert!(find_program("/bin/sh").is_some());
        assert!(find_program("natsu-definitely-not-installed").is_none());
    }
}
