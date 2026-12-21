//! Non-blocking Eclipse JDTLS (`jdtls`) proxy for real Java hover, completions,
//! and go-to-definition inside `.jui` files via position-preserving shadow `.java` files.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use crate::manifest::{load_manifest, resolve_classpath};
use crate::protocol::{
    make_notification, make_response, path_to_uri, read_message, uri_to_path, write_message,
};
use crate::shadow::ShadowDoc;

const REQUEST_TIMEOUT: Duration = Duration::from_millis(2500);
const REFERENCES_TIMEOUT: Duration = Duration::from_secs(10);
const INIT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
enum OriginalKind {
    Jui {
        jui_path: PathBuf,
        shadow: ShadowDoc,
    },
    PlainJava(PathBuf),
}

#[derive(Debug, Clone)]
struct SyncedJuiDoc {
    shadow_path: PathBuf,
    shadow_uri: String,
    version: i64,
    last_shadow: ShadowDoc,
    opened_in_jdtls: bool,
}

#[derive(Debug, Clone)]
struct SyncedPlainJava {
    shadow_path: PathBuf,
    shadow_uri: String,
    version: i64,
    last_content: String,
    opened_in_jdtls: bool,
}

/// Manages a single background `jdtls` child process for a project workspace.
pub struct JdtlsProxy {
    workspace_dir: PathBuf,
    project_dir: PathBuf,
    src_dir: PathBuf,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    child: Mutex<Option<Child>>,
    next_id: AtomicI64,
    pending: Arc<Mutex<HashMap<i64, mpsc::Sender<Value>>>>,
    ready: Arc<AtomicBool>,
    shutdown_flag: Arc<AtomicBool>,
    jui_docs: Mutex<HashMap<PathBuf, SyncedJuiDoc>>,
    plain_java_docs: Mutex<HashMap<PathBuf, SyncedPlainJava>>,
    uri_map: Mutex<HashMap<String, OriginalKind>>,
}

impl JdtlsProxy {
    /// Starts `jdtls` asynchronously in the background for `project_root` + `runtime_cp`.
    /// Returns `None` if `jdtls` binary cannot be found or failed to spawn.
    pub fn start(project_root: PathBuf, runtime_cp: Option<PathBuf>) -> Option<Arc<Self>> {
        let jdtls_bin = find_jdtls()?;
        let java_bin = find_java_21_plus();

        let workspace_dir = make_workspace_dir(&project_root);
        let project_dir = workspace_dir.join("project");
        let src_dir = project_dir.join("src");
        let bin_dir = project_dir.join("bin");
        let data_dir = workspace_dir.join("data");

        fs::create_dir_all(&src_dir).ok()?;
        fs::create_dir_all(&bin_dir).ok()?;
        fs::create_dir_all(&data_dir).ok()?;

        let project_classpath = load_manifest(&project_root)
            .ok()
            .flatten()
            .and_then(|manifest| {
                resolve_classpath(&project_root, Some(&manifest), &[]).ok()
            })
            .unwrap_or_default();
        write_eclipse_project_files(
            &project_dir,
            runtime_cp.as_deref(),
            &project_classpath,
        )
        .ok()?;

        let mut cmd = Command::new(&jdtls_bin);
        if let Some(java) = &java_bin {
            cmd.arg("--java-executable").arg(java);
        }
        cmd.arg("-data")
            .arg(&data_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd.spawn().ok()?;
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;

        let proxy = Arc::new(Self {
            workspace_dir,
            project_dir,
            src_dir,
            stdin: Arc::new(Mutex::new(Some(stdin))),
            child: Mutex::new(Some(child)),
            next_id: AtomicI64::new(1),
            pending: Arc::new(Mutex::new(HashMap::new())),
            ready: Arc::new(AtomicBool::new(false)),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            jui_docs: Mutex::new(HashMap::new()),
            plain_java_docs: Mutex::new(HashMap::new()),
            uri_map: Mutex::new(HashMap::new()),
        });

        // Dedicated stdout reader thread: dispatches responses and replies to server-to-client requests.
        {
            let pending = Arc::clone(&proxy.pending);
            let stdin_for_reader = Arc::clone(&proxy.stdin);
            thread::Builder::new()
                .name("jui-jdtls-reader".to_string())
                .spawn(move || {
                    let mut reader = BufReader::new(stdout);
                    loop {
                        match read_message(&mut reader) {
                            Ok(Some(msg)) => {
                                let has_id = msg.get("id").is_some();
                                let method = msg.get("method").and_then(Value::as_str);

                                if has_id && method.is_none() {
                                    // Response to our request
                                    if let Some(id) = msg.get("id").and_then(Value::as_i64) {
                                        let tx = pending
                                            .lock()
                                            .ok()
                                            .and_then(|mut map| map.remove(&id));
                                        if let Some(tx) = tx {
                                            let _ = tx.send(msg);
                                        }
                                    }
                                } else if has_id && method.is_some() {
                                    // Server-to-client request (e.g. client/registerCapability,
                                    // window/workDoneProgress/create, workspace/configuration)
                                    let id = msg["id"].clone();
                                    let reply_result = if method == Some("workspace/configuration")
                                    {
                                        let count = msg
                                            .get("params")
                                            .and_then(|p| p.get("items"))
                                            .and_then(Value::as_array)
                                            .map(|a| a.len())
                                            .unwrap_or(0);
                                        Value::Array(vec![Value::Null; count])
                                    } else {
                                        Value::Null
                                    };
                                    let resp = make_response(id, reply_result);
                                    if let Ok(mut guard) = stdin_for_reader.lock() {
                                        if let Some(writer) = guard.as_mut() {
                                            let _ = write_message(writer, &resp);
                                        }
                                    }
                                }
                            }
                            Ok(None) | Err(_) => break,
                        }
                    }
                    // Wake any pending requests on EOF
                    if let Ok(mut map) = pending.lock() {
                        map.clear();
                    }
                })
                .ok()?;
        }

        // Background initialization thread so `JdtlsProxy::start()` returns immediately.
        {
            let proxy_init = Arc::clone(&proxy);
            thread::Builder::new()
                .name("jui-jdtls-init".to_string())
                .spawn(move || {
                    proxy_init.initialize_handshake();
                })
                .ok()?;
        }

        Some(proxy)
    }

    /// Returns true once `jdtls` has completed its `initialize` handshake.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst) && !self.shutdown_flag.load(Ordering::SeqCst)
    }

    /// Writes the shadow `.java` file for a `.jui` document into the shadow workspace `src/`
    /// and notifies `jdtls` via `didOpen` / `didChange`.
    pub fn sync_jui_doc(&self, jui_path: &Path, shadow: &ShadowDoc) {
        if self.shutdown_flag.load(Ordering::SeqCst) {
            return;
        }

        let key = normalize_path(jui_path);
        let shadow_path = self.shadow_path_for(&shadow.component_name, shadow.package_name.as_deref());
        if let Some(parent) = shadow_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::write(&shadow_path, &shadow.java_source).is_err() {
            return;
        }
        let shadow_uri = path_to_uri(&shadow_path);

        let mut notification_to_send: Option<Value> = None;
        let mut close_old_uri: Option<String> = None;

        if let Ok(mut docs) = self.jui_docs.lock() {
            let is_ready = self.is_ready();
            if let Some(existing) = docs.get_mut(&key) {
                let path_changed = existing.shadow_path != shadow_path;
                if path_changed {
                    if existing.opened_in_jdtls {
                        close_old_uri = Some(existing.shadow_uri.clone());
                    }
                    let _ = fs::remove_file(&existing.shadow_path);
                    existing.shadow_path = shadow_path.clone();
                    existing.shadow_uri = shadow_uri.clone();
                    existing.version = 1;
                    existing.opened_in_jdtls = false;
                } else {
                    existing.version += 1;
                }
                existing.last_shadow = shadow.clone();

                if is_ready {
                    if !existing.opened_in_jdtls {
                        existing.opened_in_jdtls = true;
                        notification_to_send = Some(make_did_open(
                            &existing.shadow_uri,
                            existing.version,
                            &shadow.java_source,
                        ));
                    } else {
                        notification_to_send = Some(make_did_change(
                            &existing.shadow_uri,
                            existing.version,
                            &shadow.java_source,
                        ));
                    }
                }
            } else {
                let opened = is_ready;
                if opened {
                    notification_to_send = Some(make_did_open(&shadow_uri, 1, &shadow.java_source));
                }
                docs.insert(
                    key.clone(),
                    SyncedJuiDoc {
                        shadow_path: shadow_path.clone(),
                        shadow_uri: shadow_uri.clone(),
                        version: 1,
                        last_shadow: shadow.clone(),
                        opened_in_jdtls: opened,
                    },
                );
            }
        }

        if let Ok(mut uri_map) = self.uri_map.lock() {
            if let Some(old_uri) = &close_old_uri {
                uri_map.remove(old_uri);
            }
            uri_map.insert(
                shadow_uri,
                OriginalKind::Jui {
                    jui_path: key,
                    shadow: shadow.clone(),
                },
            );
        }

        if let Some(old_uri) = close_old_uri {
            self.send_notification(&make_did_close(&old_uri));
        }
        if let Some(notif) = notification_to_send {
            self.send_notification(&notif);
        }
    }

    /// Syncs plain `.java` files from `project_root` into the shadow workspace `src/`.
    pub fn sync_plain_java_files(&self, project_root: &Path, java_files: &[PathBuf]) {
        if self.shutdown_flag.load(Ordering::SeqCst) {
            return;
        }

        let is_ready = self.is_ready();

        for java_file in java_files {
            let Ok(content) = fs::read_to_string(java_file) else {
                continue;
            };
            self.sync_plain_java_content(project_root, java_file, &content, is_ready);
        }
    }

    /// Syncs an open plain `.java` buffer (including unsaved changes) into the shadow workspace.
    pub fn sync_plain_java_doc(&self, project_root: &Path, java_file: &Path, content: &str) {
        if self.shutdown_flag.load(Ordering::SeqCst) {
            return;
        }
        let is_ready = self.is_ready();
        self.sync_plain_java_content(project_root, java_file, content, is_ready);
    }

    fn sync_plain_java_content(
        &self,
        project_root: &Path,
        java_file: &Path,
        content: &str,
        is_ready: bool,
    ) {
        let real_path = normalize_path(java_file);
        let pkg = extract_java_package(content);
        let file_name = java_file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown.java");

        let shadow_path = if let Some(pkg_name) = pkg.as_deref() {
            let mut p = self.src_dir.clone();
            for seg in pkg_name.split('.') {
                if !seg.is_empty() {
                    p.push(seg);
                }
            }
            p.push(file_name);
            p
        } else if let Ok(rel) = java_file.strip_prefix(project_root) {
            self.src_dir.join(rel)
        } else {
            self.src_dir.join(file_name)
        };

        if let Some(parent) = shadow_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let mut notif: Option<Value> = None;
        let mut should_write = true;

        if let Ok(mut map) = self.plain_java_docs.lock() {
            if let Some(existing) = map.get_mut(&real_path) {
                if existing.last_content == content && existing.shadow_path == shadow_path {
                    should_write = false;
                    if is_ready && !existing.opened_in_jdtls {
                        existing.opened_in_jdtls = true;
                        notif = Some(make_did_open(
                            &existing.shadow_uri,
                            existing.version,
                            &existing.last_content,
                        ));
                    }
                } else {
                    existing.version += 1;
                    existing.last_content = content.to_string();
                    existing.shadow_path = shadow_path.clone();
                }
            }
        }

        if should_write && fs::write(&shadow_path, content).is_err() {
            return;
        }

        let shadow_uri = path_to_uri(&shadow_path);

        if let Ok(mut map) = self.plain_java_docs.lock() {
            if let Some(existing) = map.get_mut(&real_path) {
                existing.shadow_uri = shadow_uri.clone();
                if should_write && is_ready {
                    if !existing.opened_in_jdtls {
                        existing.opened_in_jdtls = true;
                        notif = Some(make_did_open(
                            &shadow_uri,
                            existing.version,
                            content,
                        ));
                    } else {
                        notif = Some(make_did_change(
                            &shadow_uri,
                            existing.version,
                            content,
                        ));
                    }
                }
            } else {
                let opened = is_ready;
                if opened {
                    notif = Some(make_did_open(&shadow_uri, 1, content));
                }
                map.insert(
                    real_path.clone(),
                    SyncedPlainJava {
                        shadow_path: shadow_path.clone(),
                        shadow_uri: shadow_uri.clone(),
                        version: 1,
                        last_content: content.to_string(),
                        opened_in_jdtls: opened,
                    },
                );
            }
        }

        if let Ok(mut uri_map) = self.uri_map.lock() {
            uri_map.insert(shadow_uri, OriginalKind::PlainJava(real_path));
        }

        if let Some(n) = notif {
            self.send_notification(&n);
        }
    }

    /// Requests hover from `jdtls` at a `.jui` position, returning an LSP Hover JSON value if found.
    pub fn hover(
        &self,
        jui_path: &Path,
        shadow: &ShadowDoc,
        jui_line: u32,
        jui_col: u32,
    ) -> Option<Value> {
        if !self.is_ready() {
            return None;
        }
        let (shadow_line, shadow_col) = shadow.jui_to_shadow(jui_line, jui_col)?;
        let shadow_uri = self.ensure_jui_synced(jui_path, shadow)?;

        let result = self.send_request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": shadow_line, "character": shadow_col }
            }),
            REQUEST_TIMEOUT,
        )?;

        if result.is_null() {
            return None;
        }
        // Ignore empty hover contents
        if let Some(contents) = result.get("contents") {
            let is_empty = match contents {
                Value::Null => true,
                Value::String(s) => s.trim().is_empty(),
                Value::Array(arr) => arr.is_empty(),
                Value::Object(obj) => obj
                    .get("value")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(false),
                _ => false,
            };
            if is_empty {
                return None;
            }
        }

        let mut hover_val = result;
        if let Some(obj) = hover_val.as_object_mut() {
            if let Some(range) = obj.get("range").cloned() {
                if let Some(mapped) = remap_range_to_jui(&range, shadow) {
                    obj.insert("range".to_string(), mapped);
                } else {
                    obj.remove("range");
                }
            }
        }
        Some(hover_val)
    }

    /// Requests completions from `jdtls` at a `.jui` position, returning filtered LSP CompletionItems
    /// with any `textEdit` ranges mapped back to `.jui` coordinates (and internal `__jui_` / `$state`
    /// stubs filtered out).
    pub fn completion(
        &self,
        jui_path: &Path,
        shadow: &ShadowDoc,
        jui_line: u32,
        jui_col: u32,
    ) -> Vec<Value> {
        if !self.is_ready() {
            return Vec::new();
        }
        let Some((shadow_line, shadow_col)) = shadow.jui_to_shadow(jui_line, jui_col) else {
            return Vec::new();
        };
        let Some(shadow_uri) = self.ensure_jui_synced(jui_path, shadow) else {
            return Vec::new();
        };

        let Some(result) = self.send_request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": shadow_line, "character": shadow_col }
            }),
            REQUEST_TIMEOUT,
        ) else {
            return Vec::new();
        };

        let raw_items = if let Some(items) = result.get("items").and_then(Value::as_array) {
            items.clone()
        } else if let Some(items) = result.as_array() {
            items.clone()
        } else {
            return Vec::new();
        };

        let mut out = Vec::with_capacity(raw_items.len());
        for mut item in raw_items {
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("");
            if is_internal_synthetic_symbol(label) {
                continue;
            }

            if let Some(obj) = item.as_object_mut() {
                if let Some(edit) = obj.get("textEdit").cloned() {
                    if let Some(mapped) = remap_text_edit_to_jui(&edit, shadow) {
                        obj.insert("textEdit".to_string(), mapped);
                    } else {
                        obj.remove("textEdit");
                    }
                }
                if let Some(add_edits) = obj
                    .get("additionalTextEdits")
                    .and_then(Value::as_array)
                    .cloned()
                {
                    let mapped_edits: Vec<Value> = add_edits
                        .iter()
                        .filter_map(|e| remap_text_edit_to_jui(e, shadow))
                        .collect();
                    if mapped_edits.is_empty() {
                        obj.remove("additionalTextEdits");
                    } else {
                        obj.insert(
                            "additionalTextEdits".to_string(),
                            Value::Array(mapped_edits),
                        );
                    }
                }
            }

            out.push(item);
        }

        out
    }

    /// Requests go-to-definition from `jdtls`, mapping shadow `.java` URIs back to real
    /// `.jui` or `.java` project files.
    pub fn definition(
        &self,
        jui_path: &Path,
        shadow: &ShadowDoc,
        jui_line: u32,
        jui_col: u32,
    ) -> Option<Value> {
        if !self.is_ready() {
            return None;
        }
        let (shadow_line, shadow_col) = shadow.jui_to_shadow(jui_line, jui_col)?;
        let shadow_uri = self.ensure_jui_synced(jui_path, shadow)?;

        let result = self.send_request(
            "textDocument/definition",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": shadow_line, "character": shadow_col }
            }),
            REQUEST_TIMEOUT,
        )?;

        if result.is_null() {
            return None;
        }

        let uri_map = self.uri_map.lock().ok()?;
        if let Some(arr) = result.as_array() {
            let mapped: Vec<Value> = arr
                .iter()
                .filter_map(|loc| remap_location(loc, &uri_map))
                .collect();
            if mapped.is_empty() {
                None
            } else if mapped.len() == 1 {
                Some(mapped.into_iter().next().unwrap())
            } else {
                Some(Value::Array(mapped))
            }
        } else {
            remap_location(&result, &uri_map)
        }
    }

    /// Requests references from `jdtls` at a `.jui` position, mapping shadow locations back
    /// to real `.jui` / `.java` project files.
    pub fn references_jui(
        &self,
        jui_path: &Path,
        shadow: &ShadowDoc,
        jui_line: u32,
        jui_col: u32,
        include_declaration: bool,
    ) -> Vec<Value> {
        if !self.is_ready() {
            return Vec::new();
        }
        let Some((shadow_line, shadow_col)) = shadow.jui_to_shadow(jui_line, jui_col) else {
            return Vec::new();
        };
        let Some(shadow_uri) = self.ensure_jui_synced(jui_path, shadow) else {
            return Vec::new();
        };
        self.references_on_shadow_uri(&shadow_uri, shadow_line, shadow_col, include_declaration)
    }

    /// Requests references from `jdtls` at a plain `.java` position.
    pub fn references_java(
        &self,
        java_path: &Path,
        line: u32,
        character: u32,
        include_declaration: bool,
    ) -> Vec<Value> {
        let Some(shadow_uri) = self.plain_java_shadow_uri(java_path) else {
            return Vec::new();
        };
        self.references_on_shadow_uri(&shadow_uri, line, character, include_declaration)
    }

    fn references_on_shadow_uri(
        &self,
        shadow_uri: &str,
        line: u32,
        character: u32,
        include_declaration: bool,
    ) -> Vec<Value> {
        if !self.is_ready() {
            return Vec::new();
        }
        let Some(result) = self.send_request(
            "textDocument/references",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": line, "character": character },
                "context": { "includeDeclaration": include_declaration }
            }),
            REFERENCES_TIMEOUT,
        ) else {
            return Vec::new();
        };
        let Some(arr) = result.as_array() else {
            return Vec::new();
        };
        let Ok(uri_map) = self.uri_map.lock() else {
            return Vec::new();
        };
        arr.iter()
            .filter_map(|loc| remap_location(loc, &uri_map))
            .collect()
    }

    fn plain_java_shadow_uri(&self, java_path: &Path) -> Option<String> {
        if !self.is_ready() {
            return None;
        }
        let key = normalize_path(java_path);
        self.plain_java_docs
            .lock()
            .ok()
            .and_then(|map| map.get(&key).map(|d| d.shadow_uri.clone()))
    }

    /// Requests hover from `jdtls` at a plain `.java` position.
    pub fn hover_java(&self, java_path: &Path, line: u32, character: u32) -> Option<Value> {
        let shadow_uri = self.plain_java_shadow_uri(java_path)?;
        let result = self.send_request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": line, "character": character }
            }),
            REQUEST_TIMEOUT,
        )?;
        if result.is_null() {
            None
        } else {
            Some(result)
        }
    }

    /// Requests go-to-definition from `jdtls` at a plain `.java` position, mapping shadow
    /// URIs back to real project files.
    pub fn definition_java(&self, java_path: &Path, line: u32, character: u32) -> Option<Value> {
        let shadow_uri = self.plain_java_shadow_uri(java_path)?;
        let result = self.send_request(
            "textDocument/definition",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": line, "character": character }
            }),
            REQUEST_TIMEOUT,
        )?;
        if result.is_null() {
            return None;
        }
        let uri_map = self.uri_map.lock().ok()?;
        if let Some(arr) = result.as_array() {
            let mapped: Vec<Value> = arr
                .iter()
                .filter_map(|loc| remap_location(loc, &uri_map))
                .collect();
            if mapped.is_empty() {
                None
            } else if mapped.len() == 1 {
                Some(mapped.into_iter().next().unwrap())
            } else {
                Some(Value::Array(mapped))
            }
        } else {
            remap_location(&result, &uri_map)
        }
    }

    /// Requests completions from `jdtls` at a plain `.java` position.
    pub fn completion_java(
        &self,
        java_path: &Path,
        line: u32,
        character: u32,
    ) -> Vec<Value> {
        let Some(shadow_uri) = self.plain_java_shadow_uri(java_path) else {
            return Vec::new();
        };
        let Some(result) = self.send_request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": shadow_uri },
                "position": { "line": line, "character": character }
            }),
            REQUEST_TIMEOUT,
        ) else {
            return Vec::new();
        };
        if let Some(items) = result.get("items").and_then(Value::as_array) {
            items.clone()
        } else if let Some(items) = result.as_array() {
            items.clone()
        } else {
            Vec::new()
        }
    }

    /// Cleanly shuts down the `jdtls` child process and removes its temporary workspace.
    pub fn shutdown(&self) {
        if self.shutdown_flag.swap(true, Ordering::SeqCst) {
            return;
        }
        let was_ready = self.ready.swap(false, Ordering::SeqCst);

        if was_ready {
            let _ = self.send_request("shutdown", Value::Null, Duration::from_millis(500));
            self.send_notification(&make_notification("exit", Value::Null));
        }

        if let Ok(mut stdin) = self.stdin.lock() {
            *stdin = None;
        }
        if let Ok(mut pending) = self.pending.lock() {
            pending.clear();
        }
        if let Ok(mut child_guard) = self.child.lock() {
            if let Some(mut child) = child_guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }

        let _ = fs::remove_dir_all(&self.workspace_dir);
    }

    fn initialize_handshake(&self) {
        let root_uri = path_to_uri(&self.project_dir);
        let init_params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "workspaceFolders": [{
                "uri": root_uri,
                "name": "jui-shadow"
            }],
            "capabilities": {
                "textDocument": {
                    "synchronization": {
                        "didSave": true,
                        "dynamicRegistration": false
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false,
                            "documentationFormat": ["markdown", "plaintext"]
                        }
                    },
                    "hover": {
                        "contentFormat": ["markdown", "plaintext"]
                    },
                    "definition": {
                        "linkSupport": false
                    }
                }
            }
        });

        let Some(_) = self.send_request("initialize", init_params, INIT_TIMEOUT) else {
            return;
        };

        if self.shutdown_flag.load(Ordering::SeqCst) {
            return;
        }

        self.send_notification(&make_notification("initialized", json!({})));
        self.ready.store(true, Ordering::SeqCst);

        // Flush any documents that were synced while `jdtls` was still booting.
        let mut pending_opens = Vec::new();
        if let Ok(mut docs) = self.jui_docs.lock() {
            for doc in docs.values_mut() {
                if !doc.opened_in_jdtls {
                    doc.opened_in_jdtls = true;
                    pending_opens.push(make_did_open(
                        &doc.shadow_uri,
                        doc.version,
                        &doc.last_shadow.java_source,
                    ));
                }
            }
        }
        if let Ok(mut plain) = self.plain_java_docs.lock() {
            for doc in plain.values_mut() {
                if !doc.opened_in_jdtls {
                    doc.opened_in_jdtls = true;
                    pending_opens.push(make_did_open(
                        &doc.shadow_uri,
                        doc.version,
                        &doc.last_content,
                    ));
                }
            }
        }
        for notif in pending_opens {
            self.send_notification(&notif);
        }
    }

    fn ensure_jui_synced(&self, jui_path: &Path, shadow: &ShadowDoc) -> Option<String> {
        let key = normalize_path(jui_path);
        let existing_matches = self
            .jui_docs
            .lock()
            .ok()
            .and_then(|docs| {
                docs.get(&key).map(|d| {
                    (
                        d.last_shadow.java_source == shadow.java_source && d.opened_in_jdtls,
                        d.shadow_uri.clone(),
                    )
                })
            });

        if let Some((true, uri)) = existing_matches {
            return Some(uri);
        }

        self.sync_jui_doc(jui_path, shadow);
        self.jui_docs
            .lock()
            .ok()
            .and_then(|docs| docs.get(&key).map(|d| d.shadow_uri.clone()))
    }

    fn shadow_path_for(&self, component_name: &str, package_name: Option<&str>) -> PathBuf {
        let mut p = self.src_dir.clone();
        if let Some(pkg) = package_name {
            for seg in pkg.split('.') {
                if !seg.is_empty() {
                    p.push(seg);
                }
            }
        }
        p.push(format!("{component_name}.java"));
        p
    }

    fn send_notification(&self, msg: &Value) {
        if let Ok(mut guard) = self.stdin.lock() {
            if let Some(writer) = guard.as_mut() {
                let _ = write_message(writer, msg);
            }
        }
    }

    fn send_request(&self, method: &str, params: Value, timeout: Duration) -> Option<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();

        {
            let mut pending = self.pending.lock().ok()?;
            pending.insert(id, tx);
        }

        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });

        let write_ok = self
            .stdin
            .lock()
            .ok()
            .and_then(|mut guard| guard.as_mut().map(|w| write_message(w, &req).is_ok()))
            .unwrap_or(false);

        if !write_ok {
            if let Ok(mut pending) = self.pending.lock() {
                pending.remove(&id);
            }
            return None;
        }

        match rx.recv_timeout(timeout) {
            Ok(resp) => {
                if resp.get("error").is_some() {
                    None
                } else {
                    resp.get("result").cloned()
                }
            }
            Err(_) => {
                if let Ok(mut pending) = self.pending.lock() {
                    pending.remove(&id);
                }
                None
            }
        }
    }
}

impl Drop for JdtlsProxy {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn make_did_open(uri: &str, version: i64, text: &str) -> Value {
    make_notification(
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": uri,
                "languageId": "java",
                "version": version,
                "text": text
            }
        }),
    )
}

fn make_did_change(uri: &str, version: i64, text: &str) -> Value {
    make_notification(
        "textDocument/didChange",
        json!({
            "textDocument": {
                "uri": uri,
                "version": version
            },
            "contentChanges": [{
                "text": text
            }]
        }),
    )
}

fn make_did_close(uri: &str) -> Value {
    make_notification(
        "textDocument/didClose",
        json!({
            "textDocument": {
                "uri": uri
            }
        }),
    )
}

fn is_internal_synthetic_symbol(label: &str) -> bool {
    let base = label.split('(').next().unwrap_or(label).trim();
    if base.starts_with("__jui_") {
        return true;
    }
    if matches!(base, "$state" | "$derived" | "$prop" | "$effect") {
        return true;
    }
    for prefix in ["__v", "__h", "__k", "__item"] {
        if let Some(rest) = base.strip_prefix(prefix) {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

fn remap_range_to_jui(range: &Value, shadow: &ShadowDoc) -> Option<Value> {
    let s_line = range["start"]["line"].as_u64()? as u32;
    let s_col = range["start"]["character"].as_u64()? as u32;
    let e_line = range["end"]["line"].as_u64()? as u32;
    let e_col = range["end"]["character"].as_u64()? as u32;

    let (js_line, js_col) = shadow.shadow_to_jui(s_line, s_col)?;
    let (je_line, je_col) = shadow.shadow_to_jui(e_line, e_col)?;

    Some(json!({
        "start": { "line": js_line, "character": js_col },
        "end": { "line": je_line, "character": je_col }
    }))
}

fn remap_text_edit_to_jui(edit: &Value, shadow: &ShadowDoc) -> Option<Value> {
    let mut mapped = edit.clone();
    let obj = mapped.as_object_mut()?;

    if let Some(range) = obj.get("range").cloned() {
        let jui_range = remap_range_to_jui(&range, shadow)?;
        obj.insert("range".to_string(), jui_range);
        return Some(mapped);
    }

    if let (Some(ins), Some(rep)) = (obj.get("insert").cloned(), obj.get("replace").cloned()) {
        let jui_ins = remap_range_to_jui(&ins, shadow)?;
        let jui_rep = remap_range_to_jui(&rep, shadow)?;
        obj.insert("insert".to_string(), jui_ins);
        obj.insert("replace".to_string(), jui_rep);
        return Some(mapped);
    }

    None
}

fn remap_location(loc: &Value, uri_map: &HashMap<String, OriginalKind>) -> Option<Value> {
    let is_link = loc.get("targetUri").is_some();
    let uri = if is_link {
        loc.get("targetUri").and_then(Value::as_str)?
    } else {
        loc.get("uri").and_then(Value::as_str)?
    };

    let original = uri_map.get(uri).or_else(|| {
        let p = uri_to_path(uri)?;
        let canon_uri = path_to_uri(&p);
        uri_map.get(&canon_uri)
    });

    match original {
        Some(OriginalKind::Jui { jui_path, shadow }) => {
            let range_val = if is_link {
                loc.get("targetSelectionRange")
                    .or_else(|| loc.get("targetRange"))?
            } else {
                loc.get("range")?
            };
            let s_line = range_val["start"]["line"].as_u64()? as u32;
            let s_col = range_val["start"]["character"].as_u64()? as u32;
            let e_line = range_val["end"]["line"].as_u64().unwrap_or(s_line as u64) as u32;
            let e_col = range_val["end"]["character"].as_u64().unwrap_or(s_col as u64) as u32;

            let (js_line, js_col) = shadow.shadow_to_jui(s_line, s_col)?;
            let (je_line, je_col) = shadow
                .shadow_to_jui(e_line, e_col)
                .unwrap_or((js_line, js_col));

            Some(json!({
                "uri": path_to_uri(jui_path),
                "range": {
                    "start": { "line": js_line, "character": js_col },
                    "end": { "line": je_line, "character": je_col }
                }
            }))
        }
        Some(OriginalKind::PlainJava(real_java_path)) => {
            let range_val = if is_link {
                loc.get("targetSelectionRange")
                    .or_else(|| loc.get("targetRange"))?
                    .clone()
            } else {
                loc.get("range")?.clone()
            };
            Some(json!({
                "uri": path_to_uri(real_java_path),
                "range": range_val
            }))
        }
        None => Some(loc.clone()),
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn make_workspace_dir(project_root: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    normalize_path(project_root).hash(&mut hasher);
    let hash = hasher.finish();
    std::env::temp_dir().join(format!("jui-jdtls-{}-{hash:016x}", std::process::id()))
}

fn write_eclipse_project_files(
    project_dir: &Path,
    runtime_cp: Option<&Path>,
    project_classpath: &[PathBuf],
) -> std::io::Result<()> {
    let project_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<projectDescription>
    <name>jui-shadow</name>
    <comment></comment>
    <projects></projects>
    <buildSpec>
        <buildCommand>
            <name>org.eclipse.jdt.core.javabuilder</name>
            <arguments></arguments>
        </buildCommand>
    </buildSpec>
    <natures>
        <nature>org.eclipse.jdt.core.javanature</nature>
    </natures>
</projectDescription>
"#;
    fs::write(project_dir.join(".project"), project_xml)?;

    let classpath = eclipse_classpath_xml(runtime_cp, project_classpath);
    fs::write(project_dir.join(".classpath"), classpath)?;
    Ok(())
}

fn eclipse_classpath_xml(runtime_cp: Option<&Path>, project_classpath: &[PathBuf]) -> String {
    let mut classpath = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<classpath>
    <classpathentry kind="src" path="src"/>
    <classpathentry kind="con" path="org.eclipse.jdt.launching.JRE_CONTAINER"/>
"#,
    );
    if let Some(cp) = runtime_cp {
        classpath.push_str(&eclipse_lib_entry(cp));
    }
    for cp in project_classpath {
        classpath.push_str(&eclipse_lib_entry(cp));
    }
    classpath.push_str(
        r#"    <classpathentry kind="output" path="bin"/>
</classpath>
"#,
    );
    classpath
}

fn eclipse_lib_entry(path: &Path) -> String {
    let escaped = xml_escape(&path.to_string_lossy());
    format!("    <classpathentry kind=\"lib\" path=\"{escaped}\"/>\n")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn extract_java_package(java_source: &str) -> Option<String> {
    for line in java_source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("package ") {
            if let Some(pkg) = rest.trim().strip_suffix(';') {
                let pkg = pkg.trim();
                if !pkg.is_empty() {
                    return Some(pkg.to_string());
                }
            }
        }
        break;
    }
    None
}

fn find_jdtls() -> Option<PathBuf> {
    if let Some(env_path) = std::env::var_os("JUI_JDTLS") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let mason = PathBuf::from(home).join(".local/share/nvim/mason/bin/jdtls");
        if mason.is_file() {
            return Some(mason);
        }
    }
    find_on_path("jdtls")
}

fn find_java_21_plus() -> Option<PathBuf> {
    if let Some(env_path) = std::env::var_os("JUI_JAVA") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(java_home) = std::env::var_os("JAVA_HOME") {
        let candidate = PathBuf::from(java_home).join("bin/java");
        if candidate.is_file() && java_major_version(&candidate).unwrap_or(0) >= 21 {
            return Some(candidate);
        }
    }
    // Search `/nix/store/*openjdk-25*/bin/java` (and fallback 24..21)
    if let Ok(entries) = fs::read_dir("/nix/store") {
        let mut candidates: Vec<(u32, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let priority = if name_str.contains("openjdk-25") {
                25
            } else if name_str.contains("openjdk-24") {
                24
            } else if name_str.contains("openjdk-23") {
                23
            } else if name_str.contains("openjdk-22") {
                22
            } else if name_str.contains("openjdk-21") {
                21
            } else {
                continue;
            };
            let java_bin = entry.path().join("bin/java");
            if java_bin.is_file() {
                candidates.push((priority, java_bin));
            }
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, best)) = candidates.into_iter().next() {
            return Some(best);
        }
    }
    find_on_path("java")
}

fn find_on_path(bin_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn java_major_version(java_bin: &Path) -> Option<u32> {
    let out = Command::new(java_bin)
        .arg("-version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let quote_start = text.find('"')? + 1;
    let rest = &text[quote_start..];
    let quote_end = rest.find('"')?;
    let ver = &rest[..quote_end];
    let major_str = ver.split('.').next()?;
    major_str.parse::<u32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eclipse_classpath_includes_runtime_and_project_jars() {
        let xml = eclipse_classpath_xml(
            Some(Path::new("/rt/classes")),
            &[
                PathBuf::from("/proj/libs/a&b.jar"),
                PathBuf::from("/proj/libs/other.jar"),
            ],
        );
        assert!(xml.contains(r#"<classpathentry kind="lib" path="/rt/classes"/>"#));
        assert!(xml.contains(r#"<classpathentry kind="lib" path="/proj/libs/a&amp;b.jar"/>"#));
        assert!(xml.contains(r#"<classpathentry kind="lib" path="/proj/libs/other.jar"/>"#));
    }
}
