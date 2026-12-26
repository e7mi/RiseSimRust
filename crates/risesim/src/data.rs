// Finds the data folder and unpacks the embedded files there. Files the user has edited
// are recognized by their SHA-256 and kept.
use sha2::{Digest, Sha256};
use simmodel::csv_util::write_atomic;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const EMBEDDED: &[(&str, &[u8])] = &[
    (
        "MHR_SKILL.csv",
        include_bytes!("../../simmodel/data/MHR_SKILL.csv"),
    ),
    (
        "MHR_EQUIP_HEAD.csv",
        include_bytes!("../../simmodel/data/MHR_EQUIP_HEAD.csv"),
    ),
    (
        "MHR_EQUIP_BODY.csv",
        include_bytes!("../../simmodel/data/MHR_EQUIP_BODY.csv"),
    ),
    (
        "MHR_EQUIP_ARM.csv",
        include_bytes!("../../simmodel/data/MHR_EQUIP_ARM.csv"),
    ),
    (
        "MHR_EQUIP_WST.csv",
        include_bytes!("../../simmodel/data/MHR_EQUIP_WST.csv"),
    ),
    (
        "MHR_EQUIP_LEG.csv",
        include_bytes!("../../simmodel/data/MHR_EQUIP_LEG.csv"),
    ),
    (
        "MHR_DECO.csv",
        include_bytes!("../../simmodel/data/MHR_DECO.csv"),
    ),
    (
        "conf/LogicConfig.csv",
        include_bytes!("../../simmodel/data/conf/LogicConfig.csv"),
    ),
    (
        "conf/viewConfig.csv",
        include_bytes!("../../simmodel/data/conf/viewConfig.csv"),
    ),
    (
        "save/clude.csv",
        include_bytes!("../../simmodel/data/save/clude.csv"),
    ),
    (
        "save/charm.csv",
        include_bytes!("../../simmodel/data/save/charm.csv"),
    ),
    (
        "save/augmentation.csv",
        include_bytes!("../../simmodel/data/save/augmentation.csv"),
    ),
    (
        "save/ideal.csv",
        include_bytes!("../../simmodel/data/save/ideal.csv"),
    ),
    (
        "save/recentSkill.csv",
        include_bytes!("../../simmodel/data/save/recentSkill.csv"),
    ),
    (
        "save/condition.csv",
        include_bytes!("../../simmodel/data/save/condition.csv"),
    ),
    (
        "save/myset.csv",
        include_bytes!("../../simmodel/data/save/myset.csv"),
    ),
];

const MANIFEST_FILE: &str = ".manifest_hashes.json";

#[derive(Debug, Default)]
pub struct DeployReport {
    pub created: Vec<String>,
    pub updated: Vec<String>,
    pub kept_edited: Vec<String>,
}

impl DeployReport {
    pub fn has_changes(&self) -> bool {
        !self.created.is_empty() || !self.updated.is_empty()
    }
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.created.is_empty() {
            parts.push(format!("展開 {} 件", self.created.len()));
        }
        if !self.updated.is_empty() {
            parts.push(format!("更新 {} 件", self.updated.len()));
        }
        if !self.kept_edited.is_empty() {
            parts.push(format!(
                "編集済みのため温存 {} 件 (.new を作成)",
                self.kept_edited.len()
            ));
        }
        parts.join(" / ")
    }
}

fn is_writable_dir(dir: &Path) -> bool {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let probe = dir.join(format!(".risesim_write_test_{}_{}", std::process::id(), n));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

// Resolution order: RISESIM_DATA_DIR -> exe dir (writable or existing save/) -> LOCALAPPDATA\RiseSim -> TEMP\RiseSim.
pub fn resolve_data_dir() -> Result<PathBuf, String> {
    if let Ok(v) = std::env::var("RISESIM_DATA_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            let p = PathBuf::from(t);
            std::fs::create_dir_all(&p)
                .map_err(|e| format!("RISESIM_DATA_DIR を準備できません: {t}: {e}"))?;
            return Ok(p);
        }
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    if is_writable_dir(&exe_dir) {
        return Ok(exe_dir);
    }
    if exe_dir.join("save").is_dir() {
        return Err(format!(
            "データフォルダ {} に書き込めません。書き込み可能な場所へ移動するか RISESIM_DATA_DIR を指定してください。",
            exe_dir.display()
        ));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("RiseSim");
        if std::fs::create_dir_all(&p).is_ok() && is_writable_dir(&p) {
            return Ok(p);
        }
    }
    let temp = std::env::temp_dir().join("RiseSim");
    std::fs::create_dir_all(&temp)
        .map_err(|e| format!("データフォルダを作成できません: {}: {e}", temp.display()))?;
    if is_writable_dir(&temp) {
        Ok(temp)
    } else {
        Err(format!(
            "データフォルダ {} に書き込めません。",
            temp.display()
        ))
    }
}

// Best-effort data dir for the panic hook (does not create directories or fail).
pub fn data_dir_for_crash_log() -> PathBuf {
    if let Ok(v) = std::env::var("RISESIM_DATA_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if is_writable_dir(dir) {
                return dir.to_path_buf();
            }
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("RiseSim");
    }
    std::env::temp_dir().join("RiseSim")
}

fn load_manifest(root: &Path) -> BTreeMap<String, String> {
    let path = root.join(MANIFEST_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => BTreeMap::new(),
    }
}

fn save_manifest(root: &Path, manifest: &BTreeMap<String, String>) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?;
    write_atomic(&root.join(MANIFEST_FILE), &bytes)
        .map_err(|e| format!("マニフェストを書き込めません: {e}"))
}

pub fn deploy_embedded(root: &Path) -> Result<DeployReport, String> {
    deploy_with(root, EMBEDDED)
}

fn deploy_with(root: &Path, files: &[(&str, &[u8])]) -> Result<DeployReport, String> {
    std::fs::create_dir_all(root).map_err(|e| format!("データフォルダを作成できません: {e}"))?;
    let mut manifest = load_manifest(root);
    let mut report = DeployReport::default();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for (rel, bytes) in files {
        let target = root.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("フォルダを作成できません {}: {e}", parent.display()))?;
        }
        let embedded_hash = sha256_hex(bytes);
        // Save data is user data: only deploy the template when missing, never auto-update,
        // back up, or place .new (the simulator rewrites these files on load).
        if rel.starts_with("save/") {
            manifest.remove(*rel);
            if !target.exists() {
                write_atomic(&target, bytes).map_err(|e| format!("{rel} を書き込めません: {e}"))?;
                report.created.push((*rel).to_string());
            }
            continue;
        }
        let prev = manifest.get(*rel).cloned();
        if !target.exists() {
            write_atomic(&target, bytes).map_err(|e| format!("{rel} を書き込めません: {e}"))?;
            manifest.insert((*rel).to_string(), embedded_hash);
            report.created.push((*rel).to_string());
            continue;
        }
        let current = std::fs::read(&target).map_err(|e| format!("{rel} を読めません: {e}"))?;
        let current_hash = sha256_hex(&current);
        if current_hash == embedded_hash {
            manifest.insert((*rel).to_string(), embedded_hash);
            continue;
        }
        if prev.as_deref() == Some(current_hash.as_str()) {
            // Unedited previous deployment -> back up and auto update.
            let backup = root.join("backup").join(stamp.to_string()).join(rel);
            if let Some(parent) = backup.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("バックアップを作成できません: {e}"))?;
            }
            std::fs::copy(&target, &backup)
                .map_err(|e| format!("バックアップを作成できません {}: {e}", backup.display()))?;
            write_atomic(&target, bytes).map_err(|e| format!("{rel} を更新できません: {e}"))?;
            manifest.insert((*rel).to_string(), embedded_hash);
            report.updated.push((*rel).to_string());
        } else {
            // User-edited (or unknown origin): keep the file and place <name>.new beside it.
            let new_name = target
                .file_name()
                .map(|s| format!("{}.new", s.to_string_lossy()))
                .unwrap_or_else(|| "file.new".to_string());
            let new_path = target.with_file_name(new_name);
            let already_current = std::fs::read(&new_path)
                .map(|b| sha256_hex(&b) == embedded_hash)
                .unwrap_or(false);
            let mut should_notify = false;
            if !already_current {
                let new_is_unedited_old = match (std::fs::read(&new_path), prev.as_deref()) {
                    (Ok(b), Some(p)) => sha256_hex(&b) == p,
                    (Err(_), _) => true, // no .new yet
                    _ => false,          // user modified .new: never overwrite it
                };
                if new_is_unedited_old {
                    write_atomic(&new_path, bytes)
                        .map_err(|e| format!("{} を書き込めません: {e}", new_path.display()))?;
                    should_notify = true;
                }
            }
            manifest.insert((*rel).to_string(), embedded_hash);
            if should_notify {
                report.kept_edited.push((*rel).to_string());
            }
        }
    }
    save_manifest(root, &manifest)?;
    Ok(report)
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct TempDir(pub PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn temp_dir() -> TempDir {
        let name = format!("risesim-test-{}", simmodel::Uuid::new_v4());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    // Folders from earlier versions hold hashes in this form.
    #[test]
    fn hashes_are_lowercase_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn deploy_creates_files_and_manifest() {
        let temp = temp_dir();
        let dir = &temp.0;
        let report = deploy_embedded(dir).unwrap();
        assert_eq!(report.created.len(), EMBEDDED.len());
        assert!(report.updated.is_empty());
        for (rel, bytes) in EMBEDDED {
            let got = std::fs::read(dir.join(rel)).unwrap();
            assert_eq!(&got, bytes);
        }
        let manifest = load_manifest(dir);
        let managed = EMBEDDED
            .iter()
            .filter(|(r, _)| !r.starts_with("save/"))
            .count();
        assert_eq!(manifest.len(), managed);
        assert_eq!(manifest["MHR_SKILL.csv"], sha256_hex(EMBEDDED[0].1));
        assert!(!manifest.contains_key("save/charm.csv"));
        // Second run is a no-op.
        let report2 = deploy_embedded(dir).unwrap();
        assert!(!report2.has_changes());
        assert!(report2.kept_edited.is_empty());
        // Save files rewritten by the simulator are left alone on redeploy (no .new).
        std::fs::write(dir.join("save/charm.csv"), b"rewritten by simulator").unwrap();
        let report3 = deploy_embedded(dir).unwrap();
        assert!(!report3.has_changes());
        assert!(report3.kept_edited.is_empty());
        assert_eq!(
            std::fs::read(dir.join("save/charm.csv")).unwrap(),
            b"rewritten by simulator"
        );
        assert!(!dir.join("save/charm.csv.new").exists());
    }

    #[test]
    fn unedited_file_is_backed_up_and_updated() {
        let temp = temp_dir();
        let dir = &temp.0;
        let files = &[("a.txt", b"new content".as_slice())];
        let mut manifest = BTreeMap::new();
        manifest.insert("a.txt".to_string(), sha256_hex(b"old content"));
        save_manifest(dir, &manifest).unwrap();
        std::fs::write(dir.join("a.txt"), b"old content").unwrap();

        let report = deploy_with(dir, files).unwrap();
        assert_eq!(report.updated, vec!["a.txt".to_string()]);
        assert_eq!(std::fs::read(dir.join("a.txt")).unwrap(), b"new content");
        assert!(!dir.join("a.txt.new").exists());
        // Backup exists somewhere under backup/<timestamp>/a.txt with old bytes.
        let mut found = false;
        if let Ok(entries) = std::fs::read_dir(dir.join("backup")) {
            for e in entries.flatten() {
                let p = e.path().join("a.txt");
                if p.exists() {
                    assert_eq!(std::fs::read(&p).unwrap(), b"old content");
                    found = true;
                }
            }
        }
        assert!(found, "backup file missing");
        assert_eq!(load_manifest(dir)["a.txt"], sha256_hex(b"new content"));
    }

    #[test]
    fn user_edited_file_is_kept_and_new_written() {
        let temp = temp_dir();
        let dir = &temp.0;
        let files = &[("a.txt", b"new content".as_slice())];
        let mut manifest = BTreeMap::new();
        manifest.insert("a.txt".to_string(), sha256_hex(b"old content"));
        save_manifest(dir, &manifest).unwrap();
        std::fs::write(dir.join("a.txt"), b"user edited").unwrap();

        let report = deploy_with(dir, files).unwrap();
        assert_eq!(report.kept_edited, vec!["a.txt".to_string()]);
        assert_eq!(std::fs::read(dir.join("a.txt")).unwrap(), b"user edited");
        assert_eq!(
            std::fs::read(dir.join("a.txt.new")).unwrap(),
            b"new content"
        );
        assert!(!dir.join("backup").exists());

        // Same embedded version: no repeated notification or rewrite.
        let report2 = deploy_with(dir, files).unwrap();
        assert!(report2.kept_edited.is_empty());

        // A user-modified .new is never overwritten, even by a newer embedded version.
        std::fs::write(dir.join("a.txt.new"), b"my own .new").unwrap();
        let files2 = &[("a.txt", b"newer content".as_slice())];
        let report3 = deploy_with(dir, files2).unwrap();
        assert!(report3.kept_edited.is_empty());
        assert_eq!(
            std::fs::read(dir.join("a.txt.new")).unwrap(),
            b"my own .new"
        );
    }
}
