//! Optional `jui.toml` project manifest parsing, classpath glob expansion, and asset root resolution.

use std::collections::HashSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST_FILE: &str = "jui.toml";

/// Parsed contents of an optional `jui.toml` project manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectManifest {
    pub app: AppConfig,
    pub java: JavaConfig,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppConfig {
    pub name: Option<String>,
    pub entry: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub assets: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JavaConfig {
    pub classpath: Vec<String>,
}

/// Loads `jui.toml` from `project_dir`, returning `Ok(None)` when no manifest exists.
pub fn load_manifest(project_dir: &Path) -> Result<Option<ProjectManifest>, String> {
    let path = project_dir.join(MANIFEST_FILE);
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    parse_manifest(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Parses `jui.toml` text into a [`ProjectManifest`].
pub fn parse_manifest(text: &str) -> Result<ProjectManifest, String> {
    let value: toml::Value = toml::from_str(text)
        .map_err(|e| format!("invalid {MANIFEST_FILE}: {e}"))?;
    let root = value
        .as_table()
        .ok_or_else(|| format!("{MANIFEST_FILE} root must be a table"))?;

    let mut manifest = ProjectManifest::default();

    if let Some(app_val) = root.get("app") {
        let app = app_val
            .as_table()
            .ok_or_else(|| "`[app]` must be a table".to_string())?;
        if let Some(v) = app.get("name") {
            manifest.app.name = Some(expect_string(v, "app.name")?);
        }
        if let Some(v) = app.get("entry") {
            let entry = expect_string(v, "app.entry")?;
            if entry.trim().is_empty() {
                return Err("`app.entry` must not be empty".to_string());
            }
            manifest.app.entry = Some(entry);
        }
        if let Some(v) = app.get("width") {
            manifest.app.width = Some(expect_u32(v, "app.width")?);
        }
        if let Some(v) = app.get("height") {
            manifest.app.height = Some(expect_u32(v, "app.height")?);
        }
        if let Some(v) = app.get("assets") {
            let assets = expect_string(v, "app.assets")?;
            if assets.trim().is_empty() {
                return Err("`app.assets` must not be empty".to_string());
            }
            manifest.app.assets = Some(assets);
        }
    }

    if let Some(java_val) = root.get("java") {
        let java = java_val
            .as_table()
            .ok_or_else(|| "`[java]` must be a table".to_string())?;
        if let Some(v) = java.get("classpath") {
            let arr = v
                .as_array()
                .ok_or_else(|| "`java.classpath` must be an array of strings".to_string())?;
            for (i, item) in arr.iter().enumerate() {
                let entry = expect_string(item, &format!("java.classpath[{i}]"))?;
                if !entry.trim().is_empty() {
                    manifest.java.classpath.push(entry);
                }
            }
        }
    }

    Ok(manifest)
}

fn expect_string(value: &toml::Value, key: &str) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("`{key}` must be a string"))
}

fn expect_u32(value: &toml::Value, key: &str) -> Result<u32, String> {
    let n = value
        .as_integer()
        .ok_or_else(|| format!("`{key}` must be an integer"))?;
    if n < 0 || n > u32::MAX as i64 {
        return Err(format!("`{key}` must be a positive 32-bit integer"));
    }
    Ok(n as u32)
}

/// Expands manifest `[java].classpath` entries followed by extra CLI patterns.
///
/// Relative entries/globs are resolved against `project_dir`; globs (`*`, `?`) in path
/// components (e.g. `libs/*.jar`) are expanded deterministically. Duplicate entries are removed.
pub fn resolve_classpath(
    project_dir: &Path,
    manifest: Option<&ProjectManifest>,
    extra_patterns: &[String],
) -> Result<Vec<PathBuf>, String> {
    let base = absolutize(project_dir);
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(manifest) = manifest {
        for raw in &manifest.java.classpath {
            append_expanded_pattern(&base, raw, &mut out, &mut seen);
        }
    }
    for raw in extra_patterns {
        append_expanded_pattern(&base, raw, &mut out, &mut seen);
    }

    Ok(out)
}

/// Resolves the static assets root: `--assets` overrides `[app].assets`, then an existing
/// `assets/` folder, falling back to the project directory itself.
pub fn resolve_assets_dir(
    project_dir: &Path,
    manifest: Option<&ProjectManifest>,
    cli_assets: Option<&Path>,
) -> PathBuf {
    let base = absolutize(project_dir);
    if let Some(cli) = cli_assets {
        return resolve_against(&base, cli);
    }
    if let Some(assets) = manifest.and_then(|m| m.app.assets.as_deref()) {
        return resolve_against(&base, Path::new(assets));
    }
    let default_assets = base.join("assets");
    if default_assets.is_dir() {
        default_assets
    } else {
        base
    }
}

/// Joins classpath entries using the platform path separator.
pub fn join_classpath(entries: &[PathBuf]) -> Result<OsString, String> {
    let refs: Vec<&std::ffi::OsStr> = entries.iter().map(|p| p.as_os_str()).collect();
    env::join_paths(refs).map_err(|e| format!("Failed to build classpath: {e}"))
}

/// Joins the runtime classpath followed by resolved project classpath entries.
pub fn join_classpath_with_runtime(
    runtime_cp: &Path,
    project_cp: &[PathBuf],
) -> Result<OsString, String> {
    let mut refs: Vec<&std::ffi::OsStr> = Vec::with_capacity(project_cp.len() + 1);
    refs.push(runtime_cp.as_os_str());
    refs.extend(project_cp.iter().map(|p| p.as_os_str()));
    env::join_paths(refs).map_err(|e| format!("Failed to build classpath: {e}"))
}

fn append_expanded_pattern(
    base: &Path,
    raw: &str,
    out: &mut Vec<PathBuf>,
    seen: &mut HashSet<PathBuf>,
) {
    for part in env::split_paths(raw) {
        if part.as_os_str().is_empty() {
            continue;
        }
        for path in expand_entry(base, &part) {
            if seen.insert(path.clone()) {
                out.push(path);
            }
        }
    }
}

fn expand_entry(base: &Path, raw: &Path) -> Vec<PathBuf> {
    let resolved = resolve_against(base, raw);
    if has_glob(&resolved) {
        expand_glob(&resolved)
    } else {
        vec![resolved]
    }
}

fn resolve_against(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn has_glob(path: &Path) -> bool {
    path.components().any(|comp| match comp {
        Component::Normal(seg) => seg
            .to_string_lossy()
            .chars()
            .any(|c| c == '*' || c == '?'),
        _ => false,
    })
}

fn expand_glob(pattern: &Path) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for comp in pattern.components() {
        match comp {
            Component::Prefix(prefix) => {
                candidates = vec![PathBuf::from(prefix.as_os_str())];
            }
            Component::RootDir => {
                if candidates.is_empty() {
                    candidates.push(PathBuf::from(std::path::MAIN_SEPARATOR.to_string()));
                } else {
                    for candidate in &mut candidates {
                        candidate.push(std::path::MAIN_SEPARATOR.to_string());
                    }
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if candidates.is_empty() {
                    candidates.push(PathBuf::from(".."));
                } else {
                    for candidate in &mut candidates {
                        candidate.push("..");
                    }
                }
            }
            Component::Normal(seg) => {
                let seg_str = seg.to_string_lossy();
                if seg_str.contains('*') || seg_str.contains('?') {
                    let mut next = Vec::new();
                    for candidate in &candidates {
                        let dir = if candidate.as_os_str().is_empty() {
                            Path::new(".")
                        } else {
                            candidate.as_path()
                        };
                        if let Ok(entries) = fs::read_dir(dir) {
                            for entry in entries.flatten() {
                                let name = entry.file_name();
                                if glob_match(&seg_str, &name.to_string_lossy()) {
                                    next.push(candidate.join(name));
                                }
                            }
                        }
                    }
                    next.sort();
                    candidates = next;
                } else if candidates.is_empty() {
                    candidates.push(PathBuf::from(seg));
                } else {
                    for candidate in &mut candidates {
                        candidate.push(seg);
                    }
                }
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    candidates
}

/// Matches a file name against a simple glob pattern supporting `*` and `?`.
pub fn glob_match(pattern: &str, name: &str) -> bool {
    fn rec(p: &[char], n: &[char]) -> bool {
        if p.is_empty() {
            return n.is_empty();
        }
        match p[0] {
            '*' => rec(&p[1..], n) || (!n.is_empty() && rec(p, &n[1..])),
            '?' => !n.is_empty() && rec(&p[1..], &n[1..]),
            c => !n.is_empty() && n[0] == c && rec(&p[1..], &n[1..]),
        }
    }
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let name_chars: Vec<char> = name.chars().collect();
    rec(&pattern_chars, &name_chars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!(
            "jui-manifest-{}-{tag}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_full_manifest() {
        let manifest = parse_manifest(
            r#"
[app]
name = "My App"
entry = "App.jui"
width = 1024
height = 720
assets = "assets"

[java]
classpath = ["libs/*.jar", "vendor/extra.jar"]
"#,
        )
        .unwrap();

        assert_eq!(manifest.app.name.as_deref(), Some("My App"));
        assert_eq!(manifest.app.entry.as_deref(), Some("App.jui"));
        assert_eq!(manifest.app.width, Some(1024));
        assert_eq!(manifest.app.height, Some(720));
        assert_eq!(manifest.app.assets.as_deref(), Some("assets"));
        assert_eq!(
            manifest.java.classpath,
            vec!["libs/*.jar".to_string(), "vendor/extra.jar".to_string()]
        );
    }

    #[test]
    fn rejects_invalid_manifest_values() {
        assert!(parse_manifest("[app]\nwidth = -1\n").is_err());
        assert!(parse_manifest("[app]\nwidth = \"wide\"\n").is_err());
        assert!(parse_manifest("[java]\nclasspath = \"libs/a.jar\"\n").is_err());
        assert!(parse_manifest("not = [valid\n").is_err());
    }

    #[test]
    fn expands_classpath_globs_and_cli_overrides() {
        let dir = temp_dir("classpath");
        fs::create_dir_all(dir.join("libs")).unwrap();
        fs::write(dir.join("libs/b.jar"), "b").unwrap();
        fs::write(dir.join("libs/a.jar"), "a").unwrap();
        fs::write(dir.join("libs/readme.txt"), "txt").unwrap();
        fs::write(dir.join("extra.jar"), "x").unwrap();

        let manifest = parse_manifest(
            r#"
[app]
assets = "static"
[java]
classpath = ["libs/*.jar"]
"#,
        )
        .unwrap();

        let resolved =
            resolve_classpath(&dir, Some(&manifest), &["extra.jar".to_string()]).unwrap();
        assert_eq!(
            resolved,
            vec![
                dir.join("libs/a.jar"),
                dir.join("libs/b.jar"),
                dir.join("extra.jar"),
            ]
        );
        assert_eq!(
            resolve_assets_dir(&dir, Some(&manifest), None),
            dir.join("static")
        );
        assert_eq!(
            resolve_assets_dir(&dir, Some(&manifest), Some(Path::new("public"))),
            dir.join("public")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn glob_match_handles_stars_and_question_marks() {
        assert!(glob_match("*.jar", "foo.jar"));
        assert!(glob_match("lib?-*.jar", "lib1-a.jar"));
        assert!(!glob_match("*.jar", "foo.zip"));
    }
}
