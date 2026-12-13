//! LibreHardwareMonitorLib (MPL-2.0) embarquée dans l'exécutable et extraite au premier lancement
//! dans %LOCALAPPDATA%\RGA Tools\lhm : un seul fichier .exe à distribuer (clé USB).

use std::path::PathBuf;

macro_rules! f {
    ($n:literal) => {
        ($n, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/lhm/", $n)) as &[u8])
    };
}

const FILES: &[(&str, &[u8])] = &[
    f!("BlackSharp.Core.dll"),
    f!("DiskInfoToolkit.dll"),
    f!("HidSharp.dll"),
    f!("LICENSE.txt"),
    f!("LibreHardwareMonitorLib.dll"),
    f!("Microsoft.Bcl.AsyncInterfaces.dll"),
    f!("Microsoft.Bcl.HashCode.dll"),
    f!("RAMSPDToolkit-NDD.dll"),
    f!("README.txt"),
    f!("System.Buffers.dll"),
    f!("System.CodeDom.dll"),
    f!("System.Collections.Immutable.dll"),
    f!("System.Formats.Nrbf.dll"),
    f!("System.IO.Pipelines.dll"),
    f!("System.Memory.dll"),
    f!("System.Numerics.Vectors.dll"),
    f!("System.Reflection.Metadata.dll"),
    f!("System.Resources.Extensions.dll"),
    f!("System.Runtime.CompilerServices.Unsafe.dll"),
    f!("System.Security.AccessControl.dll"),
    f!("System.Security.Principal.Windows.dll"),
    f!("System.Text.Encodings.Web.dll"),
    f!("System.Text.Json.dll"),
    f!("System.Threading.AccessControl.dll"),
    f!("System.Threading.Tasks.Extensions.dll"),
];

pub fn dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("RGA Tools").join("lhm")
}

/// Extrait les fichiers manquants ou modifiés (taille différente).
pub fn extract() {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    for (name, bytes) in FILES {
        let p = d.join(name);
        let same = std::fs::metadata(&p).map(|m| m.len() == bytes.len() as u64).unwrap_or(false);
        if !same {
            let _ = std::fs::write(&p, bytes);
        }
    }
}
