//! R projects managed by renv, shown read-only.
//!
//! A folder is an renv project when it holds `renv.lock` or `renv/activate.R`.
//! Everything here reads files only: renv.lock (JSON), the DESCRIPTION file of
//! each package in the project library, and the project `.Rprofile`. R is
//! never started, so listing many projects stays fast.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::models::{EnvKind, PythonEnv, RenvInfo, RenvPackage};

pub fn is_project(dir: &Path) -> bool {
    dir.join("renv.lock").is_file() || dir.join("renv").join("activate.R").is_file()
}

/// The path as R wants it in a string: forward slashes on every OS.
pub fn r_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn read_lock(root: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(root.join("renv.lock")).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("renv.lock is not valid JSON: {e}"))
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(v, |v, k| v.get(k))?.as_str()
}

pub fn lock_r_version(root: &Path) -> Option<String> {
    read_lock(root).ok().and_then(|v| str_at(&v, &["R", "Version"]).map(String::from))
}

/// The sidebar entry for a project. `python` holds the lockfile path so every
/// project has a distinct key; it is never run.
pub fn project_env(root: &Path) -> PythonEnv {
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| r_path(root));
    PythonEnv::new(name, root.join("renv.lock"), root.to_path_buf(), EnvKind::Renv, "renv", lock_r_version(root))
}

fn source_label(entry: &Value) -> Option<String> {
    let source = str_at(entry, &["Source"])?;
    Some(match source {
        "Repository" => str_at(entry, &["Repository"]).unwrap_or("Repository").to_string(),
        "GitHub" | "GitLab" | "Bitbucket" => match (str_at(entry, &["RemoteUsername"]), str_at(entry, &["RemoteRepo"])) {
            (Some(user), Some(repo)) => format!("{source} {user}/{repo}"),
            _ => source.to_string(),
        },
        other => other.to_string(),
    })
}

/// Package name and version from an installed package's DESCRIPTION file.
fn read_description(dir: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(dir.join("DESCRIPTION")).ok()?;
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key).and_then(|rest| rest.strip_prefix(':')))
            .map(|v| v.trim().to_string())
    };
    Some((field("Package")?, field("Version")?))
}

fn holds_packages(dir: &Path) -> bool {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().join("DESCRIPTION").is_file())
}

/// Library folders below `renv/library` (one per R version and platform),
/// e.g. `renv/library/windows/R-4.6/x86_64-w64-mingw32`.
fn library_dirs(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![(root.join("renv").join("library"), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if !dir.is_dir() {
            continue;
        }
        if holds_packages(&dir) {
            found.push(dir);
            continue;
        }
        if depth < 4 {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                if entry.path().is_dir() {
                    stack.push((entry.path(), depth + 1));
                }
            }
        }
    }
    found.sort();
    found
}

/// The library for the lockfile's R version (R-4.6 for 4.6.2), else the first.
fn pick_library(libs: &[PathBuf], r_version: Option<&str>) -> Option<PathBuf> {
    let wanted = r_version.map(|v| format!("R-{}", v.split('.').take(2).collect::<Vec<_>>().join(".")));
    wanted
        .and_then(|w| libs.iter().find(|l| l.components().any(|c| c.as_os_str() == w.as_str())))
        .or_else(|| libs.first())
        .cloned()
}

fn autoload(root: &Path) -> bool {
    fs::read_to_string(root.join(".Rprofile")).is_ok_and(|t| {
        t.lines()
            .any(|l| !l.trim_start().starts_with('#') && l.contains("renv/activate.R"))
    })
}

pub fn info(root: &Path) -> RenvInfo {
    let mut out = RenvInfo { autoload: autoload(root), ..Default::default() };
    let mut packages: BTreeMap<String, RenvPackage> = BTreeMap::new();

    let lock_path = root.join("renv.lock");
    if lock_path.is_file() {
        out.lockfile = Some(lock_path.to_string_lossy().into_owned());
        out.lock_modified = fs::metadata(&lock_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        match read_lock(root) {
            Ok(lock) => {
                out.r_version = str_at(&lock, &["R", "Version"]).map(String::from);
                out.bioconductor = str_at(&lock, &["Bioconductor", "Version"]).map(String::from);
                if let Some(repos) = lock.pointer("/R/Repositories").and_then(Value::as_array) {
                    out.repositories = repos
                        .iter()
                        .filter_map(|r| Some(format!("{}: {}", str_at(r, &["Name"])?, str_at(r, &["URL"])?)))
                        .collect();
                }
                if let Some(map) = lock.get("Packages").and_then(Value::as_object) {
                    for (key, entry) in map {
                        let name = str_at(entry, &["Package"]).unwrap_or(key).to_string();
                        packages.insert(
                            name.to_lowercase(),
                            RenvPackage {
                                name,
                                locked: str_at(entry, &["Version"]).map(String::from),
                                installed: None,
                                source: source_label(entry),
                                priority: str_at(entry, &["Priority"]).map(String::from),
                            },
                        );
                    }
                }
            }
            Err(e) => out.warnings.push(e),
        }
    } else {
        out.warnings.push("No renv.lock yet: run renv::snapshot() to record the packages.".into());
    }

    let libs = library_dirs(root);
    if let Some(lib) = pick_library(&libs, out.r_version.as_deref()) {
        for entry in fs::read_dir(&lib).into_iter().flatten().flatten() {
            if let Some((name, version)) = read_description(&entry.path()) {
                packages
                    .entry(name.to_lowercase())
                    .or_insert_with(|| RenvPackage { name: name.clone(), locked: None, installed: None, source: None, priority: None })
                    .installed = Some(version);
            }
        }
        out.library = Some(lib.to_string_lossy().into_owned());
    } else if lock_path.is_file() {
        out.warnings.push("No project library yet: run renv::restore() to install the recorded packages.".into());
    }

    out.packages = packages.into_values().collect();
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const LOCK: &str = r#"{
      "R": {"Version": "4.6.2", "Repositories": [{"Name": "CRAN", "URL": "https://cloud.r-project.org"}]},
      "Bioconductor": {"Version": "3.22"},
      "Packages": {
        "Seurat": {"Package": "Seurat", "Version": "5.4.0", "Source": "Repository", "Repository": "CRAN"},
        "SingleCellExperiment": {"Package": "SingleCellExperiment", "Version": "1.32.0", "Source": "Bioconductor"},
        "MANDALA": {"Package": "MANDALA", "Version": "0.1.0", "Source": "GitHub",
                    "RemoteUsername": "merlab", "RemoteRepo": "MANDALA"},
        "renv": {"Package": "renv", "Version": "1.1.7", "Source": "Repository", "Repository": "CRAN"},
        "MASS": {"Package": "MASS", "Version": "7.3-65", "Source": "Repository", "Repository": "CRAN", "Priority": "recommended"}
      }
    }"#;

    fn fake_package(lib: &Path, name: &str, version: &str) {
        let dir = lib.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("DESCRIPTION"), format!("Package: {name}\nType: Package\nVersion: {version}\nTitle: x\n")).unwrap();
    }

    pub fn fake_project(root: &Path) {
        fs::create_dir_all(root.join("renv")).unwrap();
        fs::write(root.join("renv.lock"), LOCK).unwrap();
        fs::write(root.join("renv").join("activate.R"), "# renv\n").unwrap();
        fs::write(root.join(".Rprofile"), "source(\"renv/activate.R\")\n").unwrap();
        let lib = root.join("renv/library/windows/R-4.6/x86_64-w64-mingw32");
        fake_package(&lib, "Seurat", "5.4.0");
        fake_package(&lib, "MANDALA", "0.1.1");
        fake_package(&lib, "renv", "1.1.7");
        fake_package(&lib, "jsonlite", "2.0.0");
        // a library for another R version must be ignored
        fake_package(&root.join("renv/library/windows/R-4.5/x86_64-w64-mingw32"), "Seurat", "5.3.0");
    }

    #[test]
    fn reads_lockfile_and_library() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("MANDALA App");
        fake_project(&root);
        let info = info(&root);
        assert_eq!(info.r_version.as_deref(), Some("4.6.2"));
        assert_eq!(info.bioconductor.as_deref(), Some("3.22"));
        assert_eq!(info.repositories, vec!["CRAN: https://cloud.r-project.org"]);
        assert!(info.autoload);
        assert!(info.library.as_deref().unwrap().contains("R-4.6"));
        let by: BTreeMap<_, _> = info.packages.iter().map(|p| (p.name.as_str(), p)).collect();
        assert_eq!(by["Seurat"].locked.as_deref(), Some("5.4.0"));
        assert_eq!(by["Seurat"].installed.as_deref(), Some("5.4.0"));
        assert_eq!(by["Seurat"].source.as_deref(), Some("CRAN"));
        assert_eq!(by["MANDALA"].installed.as_deref(), Some("0.1.1"));
        assert_eq!(by["MANDALA"].source.as_deref(), Some("GitHub merlab/MANDALA"));
        assert_eq!(by["SingleCellExperiment"].installed, None);
        assert_eq!(by["jsonlite"].locked, None);
        assert_eq!(by["MASS"].priority.as_deref(), Some("recommended"));
        assert_eq!(by["MASS"].installed, None);
        assert!(info.warnings.is_empty());
    }

    #[test]
    fn project_entry_is_read_only() {
        let dir = tempfile::tempdir().unwrap();
        fake_project(dir.path());
        let env = project_env(dir.path());
        assert_eq!(env.kind, EnvKind::Renv);
        assert_eq!(env.version.as_deref(), Some("4.6.2"));
        assert!(!env.deletable && !env.is_venv);
    }

    #[test]
    fn autoload_ignores_comments_and_missing_lockfile_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("renv")).unwrap();
        fs::write(dir.path().join("renv/activate.R"), "").unwrap();
        fs::write(dir.path().join(".Rprofile"), "# source(\"renv/activate.R\")\n").unwrap();
        assert!(is_project(dir.path()));
        let info = info(dir.path());
        assert!(!info.autoload);
        assert!(info.lockfile.is_none());
        assert_eq!(info.warnings.len(), 1);
    }

    #[test]
    fn r_paths_use_forward_slashes() {
        assert_eq!(r_path(Path::new(r"D:\uOttawa\MANDALA App")), "D:/uOttawa/MANDALA App");
    }
}
