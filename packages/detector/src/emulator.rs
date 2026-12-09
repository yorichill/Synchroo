//! Emulators: found in their usual Windows folders, or at a path the user gave.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EmulatorKind {
    BizHawk,
    RetroArch,
    Cemu,
    Ryujinx,
    Dolphin,
    Project64,
    Pcsx2,
    ShadPs4,
}

pub struct EmulatorInfo {
    pub kind: EmulatorKind,
    pub name: &'static str,
    /// What it runs, shown to the user.
    pub systems: &'static str,
    pub exe: &'static str,
    /// Usual install folders, relative to %ProgramFiles%, %LOCALAPPDATA% or %APPDATA%.
    pub folders: &'static [&'static str],
}

pub const EMULATORS: &[EmulatorInfo] = &[
    EmulatorInfo {
        kind: EmulatorKind::BizHawk,
        name: "BizHawk",
        systems: "N64, SNES, NES, GB/GBA…",
        exe: "EmuHawk.exe",
        folders: &["BizHawk"],
    },
    EmulatorInfo {
        kind: EmulatorKind::RetroArch,
        name: "RetroArch",
        systems: "Multi-systèmes",
        exe: "retroarch.exe",
        folders: &["RetroArch", "RetroArch-Win64"],
    },
    EmulatorInfo {
        kind: EmulatorKind::Cemu,
        name: "Cemu",
        systems: "Wii U",
        exe: "Cemu.exe",
        folders: &["Cemu"],
    },
    EmulatorInfo {
        kind: EmulatorKind::Ryujinx,
        name: "Ryujinx",
        systems: "Switch",
        exe: "Ryujinx.exe",
        folders: &["Ryujinx", "ryujinx"],
    },
    EmulatorInfo {
        kind: EmulatorKind::Dolphin,
        name: "Dolphin",
        systems: "GameCube, Wii",
        exe: "Dolphin.exe",
        folders: &["Dolphin", "Dolphin-x64"],
    },
    EmulatorInfo {
        kind: EmulatorKind::Project64,
        name: "Project64",
        systems: "N64",
        exe: "Project64.exe",
        folders: &["Project64 3.0", "Project64"],
    },
    EmulatorInfo {
        kind: EmulatorKind::Pcsx2,
        name: "PCSX2",
        systems: "PS2",
        exe: "pcsx2-qt.exe",
        folders: &["PCSX2"],
    },
    EmulatorInfo {
        kind: EmulatorKind::ShadPs4,
        name: "shadPS4",
        systems: "PS4",
        exe: "shadPS4.exe",
        folders: &["shadPS4", "shadps4"],
    },
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FoundEmulator {
    pub kind: EmulatorKind,
    pub name: String,
    pub systems: String,
    /// Folder holding the executable, when found.
    pub path: Option<String>,
    /// True when the path is the one the user gave.
    pub manual: bool,
}

pub fn info(kind: EmulatorKind) -> &'static EmulatorInfo {
    EMULATORS
        .iter()
        .find(|e| e.kind == kind)
        .expect("every kind is listed")
}

/// The executable inside `path` (a folder, or the .exe itself), if there.
pub fn executable_in(kind: EmulatorKind, path: &Path) -> Option<PathBuf> {
    let exe = info(kind).exe;
    if path.is_file() {
        return path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(exe))
            .then(|| path.to_path_buf());
    }
    let candidate = path.join(exe);
    candidate.is_file().then_some(candidate)
}

fn usual_roots() -> Vec<PathBuf> {
    [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "LOCALAPPDATA",
        "APPDATA",
    ]
    .iter()
    .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
    .collect()
}

/// Every known emulator, with where it is. `manual` paths win over the usual folders.
pub fn find_all(manual: &[(EmulatorKind, String)]) -> Vec<FoundEmulator> {
    find_in(manual, &usual_roots())
}

fn find_in(manual: &[(EmulatorKind, String)], roots: &[PathBuf]) -> Vec<FoundEmulator> {
    EMULATORS
        .iter()
        .map(|e| {
            let given = manual.iter().find(|(k, _)| *k == e.kind).map(|(_, p)| p);
            let (path, is_manual) = match given {
                Some(p) => (executable_in(e.kind, Path::new(p)).map(|_| p.clone()), true),
                None => (
                    roots
                        .iter()
                        .flat_map(|r| e.folders.iter().map(move |f| r.join(f)))
                        .find(|dir| executable_in(e.kind, dir).is_some())
                        .map(|d| d.display().to_string()),
                    false,
                ),
            };
            FoundEmulator {
                kind: e.kind,
                name: e.name.into(),
                systems: e.systems.into(),
                path,
                manual: is_manual,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_usual_and_manual_folders() {
        let root = std::env::temp_dir().join(format!("synchro-emu-{}", std::process::id()));
        std::fs::create_dir_all(root.join("BizHawk")).unwrap();
        std::fs::write(root.join("BizHawk").join("EmuHawk.exe"), b"").unwrap();
        let cemu = root.join("elsewhere");
        std::fs::create_dir_all(&cemu).unwrap();
        std::fs::write(cemu.join("Cemu.exe"), b"").unwrap();

        let found = find_in(
            &[
                (EmulatorKind::Cemu, cemu.display().to_string()),
                (
                    EmulatorKind::Dolphin,
                    root.join("nope").display().to_string(),
                ),
            ],
            std::slice::from_ref(&root),
        );
        let get = |k| found.iter().find(|f| f.kind == k).unwrap();
        assert_eq!(
            get(EmulatorKind::BizHawk).path,
            Some(root.join("BizHawk").display().to_string())
        );
        assert!(!get(EmulatorKind::BizHawk).manual);
        assert_eq!(
            get(EmulatorKind::Cemu).path,
            Some(cemu.display().to_string())
        );
        assert!(get(EmulatorKind::Cemu).manual);
        assert_eq!(get(EmulatorKind::Dolphin).path, None);
        assert_eq!(get(EmulatorKind::Ryujinx).path, None);
        std::fs::remove_dir_all(&root).ok();
    }
}
