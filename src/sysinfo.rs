//! Inventaire matériel / logiciel et contrôles de santé (100 % local, via CIM/WMI).

use serde_json::Value;

use crate::util::ps_json;

pub fn get_inventory() -> Value {
    ps_json(include_str!("ps/inventory.ps1"), 180, "inventaire").unwrap_or(Value::Null)
}

pub fn get_health() -> Value {
    ps_json(include_str!("ps/health.ps1"), 180, "sante").unwrap_or(Value::Null)
}

/// Informations immédiates sur le poste (barre de titre, accueil).
#[derive(Clone, Debug)]
pub struct SysInfo {
    pub admin: bool,
    pub is64: bool,
    pub host: String,
    pub ram_gb: u64,
    pub cpu: String,
    pub threads: usize,
}

pub fn sys_info() -> SysInfo {
    let cpu = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|k| k.get_value::<String, _>("ProcessorNameString"))
        .unwrap_or_default()
        .trim()
        .to_string();
    SysInfo {
        admin: crate::util::is_admin(),
        is64: crate::util::is_64bit_os(),
        host: crate::util::hostname(),
        ram_gb: (total_ram() as f64 / 1_073_741_824.0).round() as u64,
        cpu,
        threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    }
}

/// (total, libre) en octets.
pub fn mem_status() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        if GlobalMemoryStatusEx(&mut m).is_ok() {
            return (m.ullTotalPhys, m.ullAvailPhys);
        }
    }
    (0, 0)
}

pub fn total_ram() -> u64 {
    mem_status().0
}

/// Fréquence nominale du processeur (MHz).
pub fn base_mhz() -> f64 {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|k| k.get_value::<u32, _>("~MHz"))
        .map(|v| v as f64)
        .unwrap_or(0.0)
}
