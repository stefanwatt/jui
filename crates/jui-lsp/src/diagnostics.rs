//! Two-tier diagnostics for `.jui` files:
//! 1. Instant in-process `jui-compiler` + sibling component prop validation (<2ms).
//! 2. Background OpenJDK 25 `javac` type-checking mapped back via `// @src <Name>.jui:<line>`.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use jui_compiler::ast::{ElementNode, MarkupNode};
use serde_json::{json, Value};

use crate::analysis::{
    collect_project_files, find_project_root, DocumentState, SiblingComponent,
};
use crate::manifest::{join_classpath_with_runtime, load_manifest, resolve_classpath};

/// Computes instant compiler + sibling component prop diagnostics.
pub fn compute_fast_diagnostics(
    doc: &DocumentState,
    siblings: &[SiblingComponent],
) -> Vec<Value> {
    let mut diagnostics = Vec::new();

    if let Err(err) = jui_compiler::compile_component(&doc.component_name, &doc.text) {
        let line_0 = err.line.unwrap_or(1).saturating_sub(1) as u32;
        let col_0 = err.column.unwrap_or(1).saturating_sub(1) as u32;
        diagnostics.push(make_diagnostic(
            line_0,
            col_0,
            line_0,
            col_0.saturating_add(1),
            1, // Error
            "jui-compiler",
            &err.message,
        ));
        return diagnostics;
    }

    // Validate sibling component props (unknown props & missing required props)
    if let Some(parsed) = &doc.parsed {
        let sib_map: HashMap<&str, &SiblingComponent> =
            siblings.iter().map(|s| (s.name.as_str(), s)).collect();
        validate_component_props(&parsed.markup, &sib_map, &mut diagnostics);
    }

    diagnostics
}

fn validate_component_props(
    nodes: &[MarkupNode],
    siblings: &HashMap<&str, &SiblingComponent>,
    out: &mut Vec<Value>,
) {
    for node in nodes {
        match node {
            MarkupNode::Element(ElementNode {
                tag_name,
                attributes,
                children,
                line,
            }) => {
                if tag_name == "jui:boundary" {
                    // Built-in error boundary element: `onerror` is a framework attribute and the
                    // `failed` snippet is a framework contract, not a sibling component prop.
                    validate_component_props(children, siblings, out);
                    continue;
                }
                if tag_name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase())
                {
                    if let Some(sib) = siblings.get(tag_name.as_str()) {
                        let declared: HashSet<&str> =
                            sib.props.iter().map(|p| p.name.as_str()).collect();
                        let mut passed: HashSet<&str> = HashSet::new();

                        for child in children {
                            if let MarkupNode::SnippetBlock(snippet) = child {
                                passed.insert(snippet.name.as_str());
                                if snippet.name != "children"
                                    && !declared.contains(snippet.name.as_str())
                                {
                                    let l0 = snippet.line.saturating_sub(1) as u32;
                                    out.push(make_diagnostic(
                                        l0,
                                        0,
                                        l0,
                                        120,
                                        2, // Warning
                                        "jui-lsp",
                                        &format!(
                                            "Unknown snippet prop `{}` on component `<{}>`",
                                            snippet.name, tag_name
                                        ),
                                    ));
                                }
                            }
                        }

                        for attr in attributes {
                            let is_bind = attr.name.starts_with("bind:");
                            let prop_name = attr
                                .name
                                .strip_prefix("bind:")
                                .unwrap_or(attr.name.as_str());
                            passed.insert(prop_name);
                            if !declared.contains(prop_name) {
                                let l0 = attr.line.saturating_sub(1) as u32;
                                out.push(make_diagnostic(
                                    l0,
                                    0,
                                    l0,
                                    120,
                                    2, // Warning
                                    "jui-lsp",
                                    &format!(
                                        "Unknown prop `{}` on component `<{}>`",
                                        prop_name, tag_name
                                    ),
                                ));
                            } else if is_bind {
                                if let Some(prop) = sib.props.iter().find(|p| p.name == prop_name) {
                                    if !prop.bindable {
                                        let l0 = attr.line.saturating_sub(1) as u32;
                                        out.push(make_diagnostic(
                                            l0,
                                            0,
                                            l0,
                                            120,
                                            1, // Error
                                            "jui-lsp",
                                            &format!(
                                                "Prop `{}` on `<{}>` is not declared with `$bindable()` and cannot be used with `bind:{}`",
                                                prop_name, tag_name, prop_name
                                            ),
                                        ));
                                    }
                                }
                            }
                        }

                        for prop in &sib.props {
                            if prop.default_expr.is_none()
                                && !prop.bindable
                                && !passed.contains(prop.name.as_str())
                            {
                                let l0 = line.saturating_sub(1) as u32;
                                out.push(make_diagnostic(
                                    l0,
                                    0,
                                    l0,
                                    120,
                                    1, // Error
                                    "jui-lsp",
                                    &format!(
                                        "Missing required prop `{}` ({}) on `<{}>`",
                                        prop.name, prop.java_type, tag_name
                                    ),
                                ));
                            }
                        }
                    }
                }
                validate_component_props(children, siblings, out);
            }
            MarkupNode::IfBlock(ifb) => {
                validate_component_props(&ifb.then_body, siblings, out);
                for elif in &ifb.else_ifs {
                    validate_component_props(&elif.body, siblings, out);
                }
                if let Some(else_body) = &ifb.else_body {
                    validate_component_props(else_body, siblings, out);
                }
            }
            MarkupNode::EachBlock(each) => {
                validate_component_props(&each.body, siblings, out);
                if let Some(else_body) = &each.else_body {
                    validate_component_props(else_body, siblings, out);
                }
            }
            MarkupNode::KeyBlock(key_block) => {
                validate_component_props(&key_block.body, siblings, out);
            }
            MarkupNode::AwaitBlock(await_block) => {
                if let Some(body) = &await_block.pending_body {
                    validate_component_props(body, siblings, out);
                }
                if let Some(body) = &await_block.then_body {
                    validate_component_props(body, siblings, out);
                }
                if let Some(body) = &await_block.catch_body {
                    validate_component_props(body, siblings, out);
                }
            }
            MarkupNode::SnippetBlock(snippet) => {
                validate_component_props(&snippet.body, siblings, out);
            }
            _ => {}
        }
    }
}

/// Runs OpenJDK 25 `javac` on the active `.jui` buffer + sibling `.jui` files and maps
/// Java type/symbol errors back to `.jui` lines via `// @src <Component>.jui:<line>`.
pub fn compute_javac_diagnostics(
    doc: &DocumentState,
    open_docs: &HashMap<String, DocumentState>,
    generation: u64,
) -> Vec<Value> {
    let Ok(compiled_self) = jui_compiler::compile_component(&doc.component_name, &doc.text) else {
        // Fast diagnostics already reported compiler syntax error.
        return Vec::new();
    };

    let Some(runtime_cp) = detect_runtime_cp(doc.path.as_deref()) else {
        return Vec::new();
    };

    let javac = find_javac_25();

    // Unique scratch dir per (pid, document, generation) so concurrent runs never race.
    let hash_seed = doc
        .path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| doc.uri.clone());
    let scratch_root = env::temp_dir().join(format!(
        "jui-lsp-{}-{:016x}-g{}",
        std::process::id(),
        fnv1a_64(hash_seed.as_bytes()),
        generation
    ));
    let src_dir = scratch_root.join("src");
    let classes_dir = scratch_root.join("classes");
    let _ = fs::remove_dir_all(&scratch_root);
    if fs::create_dir_all(&src_dir).is_err() || fs::create_dir_all(&classes_dir).is_err() {
        return Vec::new();
    }

    let mut java_files: Vec<PathBuf> = Vec::new();
    let mut generated_lines: HashMap<String, Vec<String>> = HashMap::new();

    // Write current document
    let self_java = write_compiled_java(&src_dir, &compiled_self);
    let self_java_str = self_java
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    if let Some(p) = self_java {
        generated_lines.insert(
            p.to_string_lossy().into_owned(),
            compiled_self.java_source.lines().map(String::from).collect(),
        );
        java_files.push(p);
    }

    // Write all other project .jui components (respecting package subdirectories) and include
    // all plain .java files in the project so cross-package types and Props type-check.
    let project_root = find_project_root(doc.path.as_deref())
        .or_else(|| doc.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)));
    let project_classpath = project_root
        .as_deref()
        .and_then(|root| load_manifest(root).ok().flatten().map(|m| (root, m)))
        .and_then(|(root, manifest)| {
            resolve_classpath(root, Some(&manifest), &[]).ok()
        })
        .unwrap_or_default();
    if let Some(root) = project_root {
        let (jui_files, plain_java_files) = collect_project_files(&root);
        for p in jui_files {
            let uri = crate::protocol::path_to_uri(&p);
            if uri == doc.uri || doc.path.as_deref() == Some(p.as_path()) {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let src = open_docs
                .get(&uri)
                .map(|d| d.text.clone())
                .or_else(|| fs::read_to_string(&p).ok());
            if let Some(src_text) = src {
                if let Ok(out) = jui_compiler::compile_component(stem, &src_text) {
                    if out.package_name == compiled_self.package_name
                        && out.component_name == compiled_self.component_name
                    {
                        continue;
                    }
                    if let Some(jp) = write_compiled_java(&src_dir, &out) {
                        generated_lines.insert(
                            jp.to_string_lossy().into_owned(),
                            out.java_source.lines().map(String::from).collect(),
                        );
                        java_files.push(jp);
                    }
                }
            }
        }
        java_files.extend(plain_java_files);
    }

    let javac_cp = join_classpath_with_runtime(&runtime_cp, &project_classpath)
        .unwrap_or_else(|_| runtime_cp.as_os_str().to_os_string());
    let mut cmd = Command::new(&javac);
    cmd.arg("-proc:none")
        .arg("-cp")
        .arg(&javac_cp)
        .arg("-d")
        .arg(&classes_dir);
    for f in &java_files {
        cmd.arg(f);
    }

    let Ok(output) = cmd.output() else {
        let _ = fs::remove_dir_all(&scratch_root);
        return Vec::new();
    };

    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let _ = fs::remove_dir_all(&scratch_root);

    if output.status.success() {
        return Vec::new();
    }

    let target_jui_filename = format!("{}.jui", doc.component_name);
    parse_javac_stderr(
        &stderr,
        &generated_lines,
        self_java_str.as_deref(),
        &target_jui_filename,
        &doc.text,
    )
}

fn write_compiled_java(
    src_dir: &Path,
    out: &jui_compiler::CompileOutput,
) -> Option<PathBuf> {
    let mut dest_dir = src_dir.to_path_buf();
    if let Some(pkg) = &out.package_name {
        for seg in pkg.split('.') {
            dest_dir.push(seg);
        }
        fs::create_dir_all(&dest_dir).ok()?;
    }
    let path = dest_dir.join(format!("{}.java", out.component_name));
    fs::write(&path, &out.java_source).ok()?;
    Some(path)
}

fn parse_javac_stderr(
    stderr: &str,
    generated_lines: &HashMap<String, Vec<String>>,
    self_java_path: Option<&str>,
    target_jui_filename: &str,
    doc_text: &str,
) -> Vec<Value> {
    let mut diagnostics = Vec::new();
    let lines: Vec<&str> = stderr.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        if let Some((file_path, java_line, severity, headline)) = parse_javac_header(line) {
            // Collect optional detail lines (`symbol:`, `location:`, `required:`, `found:`)
            let mut msg = headline.to_string();
            let mut j = i + 1;
            while j < lines.len() {
                let next = lines[j];
                if parse_javac_header(next).is_some()
                    || next.ends_with(" error")
                    || next.ends_with(" errors")
                    || next.ends_with(" warning")
                    || next.ends_with(" warnings")
                {
                    break;
                }
                let trimmed = next.trim();
                if trimmed.starts_with("symbol:")
                    || trimmed.starts_with("location:")
                    || trimmed.starts_with("required:")
                    || trimmed.starts_with("found:")
                    || trimmed.starts_with("reason:")
                {
                    msg.push_str(" (");
                    msg.push_str(trimmed);
                    msg.push(')');
                }
                j += 1;
            }
            i = j;

            if self_java_path.is_none_or(|sp| sp == file_path) {
                if let Some(src_lines) = generated_lines.get(file_path) {
                    if let Some((src_file, jui_line_1based)) =
                        find_nearest_src_location(src_lines, java_line)
                    {
                        if src_file == target_jui_filename {
                            let l0 = jui_line_1based.saturating_sub(1) as u32;
                            let line_len = doc_text
                                .lines()
                                .nth(l0 as usize)
                                .map(|l| l.len() as u32)
                                .unwrap_or(1)
                                .max(1);
                            let start_col = doc_text
                                .lines()
                                .nth(l0 as usize)
                                .map(|l| {
                                    l.bytes().take_while(|b| b.is_ascii_whitespace()).count() as u32
                                })
                                .unwrap_or(0);
                            diagnostics.push(make_diagnostic(
                                l0,
                                start_col,
                                l0,
                                line_len,
                                severity,
                                "jui-javac",
                                &msg,
                            ));
                        }
                    }
                }
            }
            continue;
        }
        i += 1;
    }

    diagnostics
}

fn parse_javac_header(line: &str) -> Option<(&str, usize, u8, &str)> {
    let java_idx = line.find(".java:")?;
    let file_path = &line[..java_idx + ".java".len()];
    let after_file = &line[java_idx + ".java:".len()..];
    let colon = after_file.find(':')?;
    let line_num = after_file[..colon].trim().parse::<usize>().ok()?;
    let rest = after_file[colon + 1..].trim();
    if let Some(msg) = rest.strip_prefix("error:") {
        Some((file_path, line_num, 1, msg.trim()))
    } else if let Some(msg) = rest.strip_prefix("warning:") {
        Some((file_path, line_num, 2, msg.trim()))
    } else {
        None
    }
}

fn find_nearest_src_location(lines: &[String], java_line_1based: usize) -> Option<(String, usize)> {
    if lines.is_empty() || java_line_1based == 0 {
        return None;
    }
    let idx = (java_line_1based - 1).min(lines.len() - 1);
    for i in (0..=idx).rev() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("// @src ") {
            if let Some((file, num_str)) = rest.trim().rsplit_once(':') {
                if let Ok(n) = num_str.parse::<usize>() {
                    return Some((file.to_string(), n));
                }
            }
        }
    }
    None
}

pub(crate) fn detect_runtime_cp(doc_path: Option<&Path>) -> Option<PathBuf> {
    if let Ok(cp) = env::var("JUI_RUNTIME_CP") {
        let p = PathBuf::from(cp);
        if p.is_dir() {
            return Some(p);
        }
    }
    let mut roots = Vec::new();
    if let Some(p) = doc_path {
        if let Ok(abs) = p.canonicalize() {
            roots.push(abs);
        } else {
            roots.push(p.to_path_buf());
        }
    }
    if let Ok(cwd) = env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Ok(real) = exe.canonicalize() {
            if let Some(parent) = real.parent() {
                roots.push(parent.to_path_buf());
            }
        }
    }

    for start in roots {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cur {
            let candidate = dir.join("java/jui-runtime/build/classes");
            if candidate.is_dir() {
                return Some(candidate);
            }
            cur = dir.parent();
        }
    }
    None
}

/// Finds an OpenJDK 25+ `javac` binary once per process (checks `JUI_JAVAC`, `JAVA_HOME`, PATH, and Nix store fallback).
fn find_javac_25() -> &'static Path {
    static CACHED: OnceLock<PathBuf> = OnceLock::new();
    CACHED.get_or_init(|| {
        if let Ok(explicit) = env::var("JUI_JAVAC") {
            let p = PathBuf::from(explicit);
            if p.is_file() {
                return p;
            }
        }
        if let Ok(java_home) = env::var("JAVA_HOME") {
            let candidate = PathBuf::from(java_home).join("bin/javac");
            if candidate.is_file() && javac_major_version(&candidate).is_some_and(|v| v >= 22) {
                return candidate;
            }
        }
        let path_javac = PathBuf::from("javac");
        if javac_major_version(&path_javac).is_some_and(|v| v >= 22) {
            return path_javac;
        }
        // NixOS convenience: look for an installed openjdk-25 in /nix/store when Neovim runs outside `nix develop`
        if let Ok(entries) = fs::read_dir("/nix/store") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                if s.contains("openjdk-25") && !s.ends_with(".drv") {
                    let candidate = entry.path().join("bin/javac");
                    if candidate.is_file() {
                        return candidate;
                    }
                }
            }
        }
        path_javac
    })
}

fn javac_major_version(javac: &Path) -> Option<u32> {
    let out = Command::new(javac).arg("-version").output().ok()?;
    let text = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // e.g. "javac 25.0.5.1"
    for tok in text.split_whitespace() {
        if let Some(first) = tok.split('.').next() {
            if let Ok(n) = first.parse::<u32>() {
                return Some(n);
            }
        }
    }
    None
}

pub fn make_diagnostic(
    start_line: u32,
    start_col: u32,
    end_line: u32,
    end_col: u32,
    severity: u8,
    source: &str,
    message: &str,
) -> Value {
    json!({
        "range": {
            "start": { "line": start_line, "character": start_col },
            "end": { "line": end_line, "character": end_col },
        },
        "severity": severity,
        "source": source,
        "message": message,
    })
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::path_to_uri;

    #[test]
    fn fast_diagnostics_walk_key_blocks_and_each_else_branches() {
        let proj = env::temp_dir().join(format!("jui-lsp-directive-diag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();

        let child_path = proj.join("Child.jui");
        let child_src = "<script>\npackage demo;\nString label = $prop();\n</script>\n<span>{label}</span>\n";
        fs::write(&child_path, child_src).unwrap();

        let app_path = proj.join("App.jui");
        let app_src = r#"<script>
package demo;
import java.util.List;
List<String> items = $state(List.of());
int id = $state(0);
boolean active = $state(false);
String color = $state(null);
</script>
<div class:active={active} style:color={color}>
    {#key id}
        <Child label="key" />
    {/key}
    {#each items as item}
        <Child label={item} />
    {:else}
        <Child label="empty" />
    {/each}
</div>
"#;
        fs::write(&app_path, app_src).unwrap();

        let doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path.clone()),
            app_src.to_string(),
            1,
        );
        let open_docs = HashMap::new();
        let siblings = crate::analysis::load_sibling_components(&doc, &open_docs);
        let diags = compute_fast_diagnostics(&doc, &siblings);
        assert!(diags.is_empty(), "expected zero false diagnostics, got: {diags:?}");

        let bad_src = app_src.replace("<Child label=\"empty\" />", "<Child />");
        let bad_doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path),
            bad_src,
            2,
        );
        let bad_diags = compute_fast_diagnostics(&bad_doc, &siblings);
        assert!(
            bad_diags.iter().any(|d| d["message"]
                .as_str()
                .unwrap_or("")
                .contains("Missing required prop `label`")),
            "expected missing prop diagnostic inside each else, got: {bad_diags:?}"
        );

        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn fast_diagnostics_accept_implicit_child_snippet_props() {
        let proj = env::temp_dir().join(format!("jui-lsp-snippet-diag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();

        let child_path = proj.join("Card.jui");
        let child_src = r#"<script>
package demo;
Snippet0 header = $prop();
</script>
<div>{@render header()}</div>
"#;
        fs::write(&child_path, child_src).unwrap();

        let app_path = proj.join("App.jui");
        let app_ok = r#"<script>
package demo;
</script>
<Card>
    {#snippet header()}
        <h2>Header</h2>
    {/snippet}
    <p>Body</p>
</Card>
"#;
        fs::write(&app_path, app_ok).unwrap();

        let doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path.clone()),
            app_ok.to_string(),
            1,
        );
        let open_docs = HashMap::new();
        let siblings = crate::analysis::load_sibling_components(&doc, &open_docs);
        let diags = compute_fast_diagnostics(&doc, &siblings);
        assert!(
            diags.is_empty(),
            "implicit child snippet should satisfy required prop, got: {diags:?}"
        );

        // Without the implicit snippet, the required prop is still reported as missing.
        let app_bad = r#"<script>
package demo;
</script>
<Card>
    <p>Body only</p>
</Card>
"#;
        fs::write(&app_path, app_bad).unwrap();
        let bad_doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path),
            app_bad.to_string(),
            2,
        );
        let bad_diags = compute_fast_diagnostics(&bad_doc, &siblings);
        assert!(
            bad_diags
                .iter()
                .any(|d| d["message"].as_str().unwrap_or("").contains("Missing required prop `header`")),
            "expected missing header prop diagnostic, got: {bad_diags:?}"
        );

        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn javac_diagnostics_resolve_plain_java_and_subpackage_jui() {
        let runtime_cp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../java/jui-runtime/build/classes");
        if !runtime_cp.is_dir() {
            // Skip if runtime classes haven't been built in this environment.
            return;
        }

        let proj = env::temp_dir().join(format!("jui-lsp-diag-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();
        fs::create_dir_all(proj.join("components")).unwrap();
        fs::create_dir_all(proj.join("model")).unwrap();

        let task_java = proj.join("model/Task.java");
        fs::write(
            &task_java,
            "package counter.model;\npublic record Task(String title) {}\n",
        )
        .unwrap();

        let row_jui = proj.join("components/TodoRow.jui");
        fs::write(
            &row_jui,
            "<script>\npackage counter.components;\nimport counter.model.Task;\nTask task = $prop();\n</script>\n<div>{task.title()}</div>\n",
        )
        .unwrap();

        let app_jui = proj.join("App.jui");
        let app_ok = "<script>\npackage counter;\nimport counter.components.TodoRow;\nimport counter.model.Task;\nTask item = $state(new Task(\"hi\"));\n</script>\n<TodoRow task={item} />\n";
        fs::write(&app_jui, app_ok).unwrap();

        let doc_ok = DocumentState::new(path_to_uri(&app_jui), Some(app_jui.clone()), app_ok.to_string(), 1);
        let open_docs = HashMap::new();
        let diags_ok = compute_javac_diagnostics(&doc_ok, &open_docs, 1);
        assert!(diags_ok.is_empty(), "expected no javac errors, got: {diags_ok:?}");

        let app_bad = "<script>\npackage counter;\nimport counter.components.TodoRow;\nimport counter.model.Task;\nTask item = $state(new Task(123));\n</script>\n<TodoRow task={item} />\n";
        let doc_bad = DocumentState::new(path_to_uri(&app_jui), Some(app_jui), app_bad.to_string(), 2);
        let diags_bad = compute_javac_diagnostics(&doc_bad, &open_docs, 2);
        assert!(!diags_bad.is_empty(), "expected javac type error for Task(123)");

        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn javac_diagnostics_resolve_jars_from_manifest_classpath_glob() {
        let runtime_cp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../java/jui-runtime/build/classes");
        if !runtime_cp.is_dir() {
            // Skip if runtime classes haven't been built in this environment.
            return;
        }

        let proj = env::temp_dir().join(format!("jui-lsp-jar-diag-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();
        fs::create_dir_all(proj.join("libs")).unwrap();
        fs::create_dir_all(proj.join("ext-src/extlib")).unwrap();
        fs::create_dir_all(proj.join("ext-classes")).unwrap();

        let ext_src = proj.join("ext-src/extlib/Greeter.java");
        fs::write(
            &ext_src,
            "package extlib;\npublic final class Greeter {\n    public static String greet() { return \"hi\"; }\n}\n",
        )
        .unwrap();
        let javac = find_javac_25();
        let compiled = Command::new(javac)
            .arg("-d")
            .arg(proj.join("ext-classes"))
            .arg(&ext_src)
            .output();
        let jar_bin = javac.parent().map(|p| p.join("jar"));
        let mut have_jar = false;
        if compiled.as_ref().is_ok_and(|o| o.status.success()) {
            if let Some(jar_bin) = jar_bin.filter(|p| p.is_file()) {
                let out = Command::new(jar_bin)
                    .arg("--create")
                    .arg("--file")
                    .arg(proj.join("libs/greeter.jar"))
                    .arg("-C")
                    .arg(proj.join("ext-classes"))
                    .arg(".")
                    .output();
                have_jar = out.is_ok_and(|o| o.status.success());
            }
        }
        if !have_jar {
            let _ = fs::remove_dir_all(&proj);
            return;
        }

        fs::write(
            proj.join("jui.toml"),
            "[java]\nclasspath = [\"libs/*.jar\"]\n",
        )
        .unwrap();

        let app_jui = proj.join("App.jui");
        let app_src = "<script>\npackage extapp;\nimport extlib.Greeter;\nString msg = $state(Greeter.greet());\n</script>\n<div>{msg}</div>\n";
        fs::write(&app_jui, app_src).unwrap();

        let doc = DocumentState::new(
            path_to_uri(&app_jui),
            Some(app_jui.clone()),
            app_src.to_string(),
            1,
        );
        let open_docs = HashMap::new();
        let diags = compute_javac_diagnostics(&doc, &open_docs, 1);
        assert!(
            diags.is_empty(),
            "expected jar import to resolve cleanly, got: {diags:?}"
        );

        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn javac_diagnostics_accept_top_level_lifecycle_and_context_statements() {
        let runtime_cp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../java/jui-runtime/build/classes");
        if !runtime_cp.is_dir() {
            return;
        }

        let proj = env::temp_dir().join(format!("jui-lsp-lifecycle-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();

        let app_jui = proj.join("App.jui");
        let app_ok = r#"<script>
package demo;
ContextKey<String> theme = Context.create("theme");
ReactiveList<String> items = $state(new ReactiveList<>());
int count = $state(0);
Context.set(theme, "dark");
onMount(() -> {
    count++;
    return () -> System.out.println(Context.get(theme));
});
onDestroy(() -> System.out.println("bye " + count));
</script>
<div>{Context.get(theme)} {items.size()} {count}</div>
"#;
        fs::write(&app_jui, app_ok).unwrap();

        let doc = DocumentState::new(path_to_uri(&app_jui), Some(app_jui.clone()), app_ok.to_string(), 1);
        let open_docs = HashMap::new();
        let diags = compute_javac_diagnostics(&doc, &open_docs, 1);
        assert!(diags.is_empty(), "expected no javac errors, got: {diags:?}");

        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn fast_and_javac_diagnostics_are_clean_for_bindable_and_bind_directives() {
        let proj = env::temp_dir().join(format!("jui-lsp-bind-diag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();

        let child_path = proj.join("CounterInput.jui");
        let child_src = r#"<script>
package demo;
int value = $bindable(0);
</script>
<p>{value}</p>
"#;
        fs::write(&child_path, child_src).unwrap();

        let app_path = proj.join("App.jui");
        let app_src = r#"<script>
package demo;
int count = $state(0);
String draft = $state("");
boolean checked = $state(false);
Element el = $state(null);
</script>
<CounterInput bind:value={count} />
<CounterInput />
<input bind:value={draft} />
<input type="checkbox" bind:checked={checked} />
<div bind:this={el}></div>
"#;
        fs::write(&app_path, app_src).unwrap();

        let doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path.clone()),
            app_src.to_string(),
            1,
        );
        let open_docs = HashMap::new();
        let siblings = crate::analysis::load_sibling_components(&doc, &open_docs);
        let fast = compute_fast_diagnostics(&doc, &siblings);
        assert!(
            fast.is_empty(),
            "expected zero false fast diagnostics for $bindable/bind:*, got: {fast:?}"
        );

        let runtime_cp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../java/jui-runtime/build/classes");
        if runtime_cp.is_dir() {
            let javac = compute_javac_diagnostics(&doc, &open_docs, 1);
            assert!(
                javac.is_empty(),
                "expected zero javac diagnostics for $bindable/bind:*, got: {javac:?}"
            );
        }

        // bind: prefix is stripped for prop validation: unknown bound props still warn
        // against the underlying prop name.
        let unknown_src = app_src.replace(
            "<CounterInput />",
            "<CounterInput bind:missing={count} />",
        );
        let unknown_doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path),
            unknown_src,
            2,
        );
        let unknown = compute_fast_diagnostics(&unknown_doc, &siblings);
        assert!(
            unknown.iter().any(|d| d["message"]
                .as_str()
                .unwrap_or("")
                .contains("Unknown prop `missing`")),
            "expected unknown prop warning without bind: prefix, got: {unknown:?}"
        );

        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn fast_diagnostics_do_not_flag_jui_boundary_as_unknown_component() {
        let proj = env::temp_dir().join(format!("jui-lsp-boundary-diag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(proj.join(".git")).unwrap();

        let child_path = proj.join("RiskyView.jui");
        let child_src = "<script>\npackage demo;\n</script>\n<div>risky</div>\n";
        fs::write(&child_path, child_src).unwrap();

        let app_path = proj.join("App.jui");
        let app_src = r#"<script>
package demo;
int errors = $state(0);
</script>
<jui:boundary onerror={(err, reset) -> errors++}>
    <RiskyView />
    {#snippet failed(Throwable err, Runnable reset)}
        <p>{err.getMessage()}</p>
        <button onclick={reset}>Retry</button>
    {/snippet}
</jui:boundary>
"#;
        fs::write(&app_path, app_src).unwrap();

        let doc = DocumentState::new(
            path_to_uri(&app_path),
            Some(app_path.clone()),
            app_src.to_string(),
            1,
        );
        let open_docs = HashMap::new();
        let siblings = crate::analysis::load_sibling_components(&doc, &open_docs);
        let diags = compute_fast_diagnostics(&doc, &siblings);
        assert!(diags.is_empty(), "expected zero diagnostics for <jui:boundary>, got: {diags:?}");

        let _ = fs::remove_dir_all(&proj);
    }

}
