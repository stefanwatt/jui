//! `jui-lsp`: Language Server Protocol server for `.jui` single-file Java GUI components.
//! Served via `jui lsp` (stdio JSON-RPC 2.0).

mod analysis;
mod diagnostics;
mod features;
mod jdtls;
pub mod manifest;
mod protocol;
mod shadow;

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufReader, Stdout};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use crate::analysis::{
    collect_project_files, find_project_root, load_sibling_components, DocumentState,
};
use crate::diagnostics::{compute_fast_diagnostics, compute_javac_diagnostics, detect_runtime_cp};
use crate::jdtls::JdtlsProxy;
use crate::protocol::{
    make_error_response, make_notification, make_response, read_message, uri_to_path, write_message,
};
use crate::shadow::{build_shadow_java, ShadowDoc};

struct JavaDocument {
    path: PathBuf,
    text: String,
    version: i64,
}

struct Server {
    docs: HashMap<String, DocumentState>,
    java_docs: HashMap<String, JavaDocument>,
    shadows: HashMap<String, ShadowDoc>,
    jdtls_proxies: HashMap<PathBuf, Arc<JdtlsProxy>>,
    doc_generations: HashMap<String, Arc<AtomicU64>>,
    writer: Arc<Mutex<Stdout>>,
    shutdown_requested: bool,
}

impl Server {
    fn new() -> Self {
        Self {
            docs: HashMap::new(),
            java_docs: HashMap::new(),
            shadows: HashMap::new(),
            jdtls_proxies: HashMap::new(),
            doc_generations: HashMap::new(),
            writer: Arc::new(Mutex::new(io::stdout())),
            shutdown_requested: false,
        }
    }

    fn ensure_jdtls_for_doc(&mut self, doc_path: Option<&Path>) -> Option<Arc<JdtlsProxy>> {
        let project_root = find_project_root(doc_path)?;
        if let Some(existing) = self.jdtls_proxies.get(&project_root) {
            return Some(existing.clone());
        }

        let runtime_cp = detect_runtime_cp(doc_path);
        let proxy = JdtlsProxy::start(project_root.clone(), runtime_cp)?;

        // Seed shadow workspace with all project plain `.java` files and sibling `.jui` shadows.
        let (jui_files, java_files) = collect_project_files(&project_root);
        proxy.sync_plain_java_files(&project_root, &java_files);
        for jf in jui_files {
            if let Some(stem) = jf.file_stem().and_then(|s| s.to_str()) {
                if let Ok(src) = fs::read_to_string(&jf) {
                    let sh = build_shadow_java(stem, &src);
                    proxy.sync_jui_doc(&jf, &sh);
                }
            }
        }

        self.jdtls_proxies.insert(project_root, proxy.clone());
        Some(proxy)
    }

    fn sync_shadow_doc(&mut self, uri: &str) {
        let Some(doc) = self.docs.get(uri).cloned() else {
            return;
        };
        let shadow = build_shadow_java(&doc.component_name, &doc.text);
        self.shadows.insert(uri.to_string(), shadow.clone());

        if let Some(path) = doc.path.as_deref() {
            if let Some(proxy) = self.ensure_jdtls_for_doc(Some(path)) {
                // Also re-sync plain `.java` files in case one was added/edited on disk.
                if let Some(root) = find_project_root(Some(path)) {
                    let (_, java_files) = collect_project_files(&root);
                    proxy.sync_plain_java_files(&root, &java_files);
                }
                proxy.sync_jui_doc(path, &shadow);
            }
        }
    }

    fn sync_java_doc(&mut self, uri: &str) {
        let Some(doc) = self.java_docs.get(uri) else {
            return;
        };
        let path = doc.path.clone();
        let text = doc.text.clone();
        if let Some(proxy) = self.ensure_jdtls_for_doc(Some(&path)) {
            if let Some(root) = find_project_root(Some(&path)) {
                proxy.sync_plain_java_doc(&root, &path, &text);
            }
        }
    }

    fn is_java_uri(uri: &str) -> bool {
        uri_to_path(uri)
            .and_then(|p| p.extension().and_then(|e| e.to_str()).map(|s| s == "java"))
            .unwrap_or(false)
    }

    fn shutdown_proxies(&mut self) {
        for (_, proxy) in self.jdtls_proxies.drain() {
            proxy.shutdown();
        }
    }

    fn send(&self, msg: &Value) {
        if let Ok(mut out) = self.writer.lock() {
            let _ = write_message(&mut *out, msg);
        }
    }

    fn publish_diagnostics(&self, uri: &str, diagnostics: Vec<Value>) {
        let notif = make_notification(
            "textDocument/publishDiagnostics",
            json!({
                "uri": uri,
                "diagnostics": diagnostics,
            }),
        );
        self.send(&notif);
    }

    fn schedule_diagnostics(&mut self, uri: &str, debounce_ms: u64) {
        let Some(doc) = self.docs.get(uri).cloned() else {
            return;
        };
        let siblings = load_sibling_components(&doc, &self.docs);
        let fast = compute_fast_diagnostics(&doc, &siblings);

        // Publish fast diagnostics immediately (<2ms)
        self.publish_diagnostics(uri, fast.clone());

        // Bump generation counter so any stale background javac check discards its output
        let gen_counter = self
            .doc_generations
            .entry(uri.to_string())
            .or_insert_with(|| Arc::new(AtomicU64::new(0)))
            .clone();
        let my_gen = gen_counter.fetch_add(1, Ordering::SeqCst) + 1;

        // Only run background `javac` when fast compile succeeded (no syntax error)
        let has_compile_err = fast.iter().any(|d| d["source"] == "jui-compiler");
        if has_compile_err {
            return;
        }

        let open_snapshot = self.docs.clone();
        let writer = self.writer.clone();
        let uri_owned = uri.to_string();

        thread::spawn(move || {
            if debounce_ms > 0 {
                thread::sleep(Duration::from_millis(debounce_ms));
            }
            if gen_counter.load(Ordering::SeqCst) != my_gen {
                return;
            }

            let javac_diags = compute_javac_diagnostics(&doc, &open_snapshot, my_gen);

            if gen_counter.load(Ordering::SeqCst) != my_gen {
                return;
            }

            let mut combined = fast;
            combined.extend(javac_diags);
            let notif = make_notification(
                "textDocument/publishDiagnostics",
                json!({
                    "uri": uri_owned,
                    "diagnostics": combined,
                }),
            );
            if let Ok(mut out) = writer.lock() {
                let _ = write_message(&mut *out, &notif);
            }
        });
    }

    fn handle_message(&mut self, msg: Value) -> bool {
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                if let Some(id) = id {
                    let result = json!({
                        "capabilities": {
                            "textDocumentSync": {
                                "openClose": true,
                                "change": 1, // Full document sync
                                "save": { "includeText": true }
                            },
                            "completionProvider": {
                                "triggerCharacters": ["<", "{", "#", ":", ".", "\"", " ", "$"]
                            },
                            "hoverProvider": true,
                            "definitionProvider": true,
                            "referencesProvider": true,
                            "documentSymbolProvider": true,
                        },
                        "serverInfo": {
                            "name": "jui-lsp",
                            "version": env!("CARGO_PKG_VERSION"),
                        }
                    });
                    self.send(&make_response(id, result));
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                self.shutdown_proxies();
                if let Some(id) = id {
                    self.send(&make_response(id, Value::Null));
                }
            }
            "exit" => {
                self.shutdown_proxies();
                return false;
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.get("textDocument") {
                    let uri = td["uri"].as_str().unwrap_or("").to_string();
                    let text = td["text"].as_str().unwrap_or("").to_string();
                    let version = td["version"].as_i64().unwrap_or(0);
                    let language_id = td["languageId"].as_str().unwrap_or("");
                    let path = uri_to_path(&uri);
                    if language_id == "java" || Self::is_java_uri(&uri) {
                        if let Some(path) = path {
                            self.java_docs.insert(
                                uri.clone(),
                                JavaDocument {
                                    path,
                                    text,
                                    version,
                                },
                            );
                            self.sync_java_doc(&uri);
                        }
                        self.publish_diagnostics(&uri, Vec::new());
                    } else {
                        let doc = DocumentState::new(uri.clone(), path, text, version);
                        self.docs.insert(uri.clone(), doc);
                        self.sync_shadow_doc(&uri);
                        self.schedule_diagnostics(&uri, 0);
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some(uri) = params["textDocument"]["uri"].as_str() {
                    let version = params["textDocument"]["version"].as_i64().unwrap_or(0);
                    if let Some(changes) = params["contentChanges"].as_array() {
                        if let Some(last) = changes.last() {
                            if let Some(text) = last["text"].as_str() {
                                if let Some(doc) = self.java_docs.get_mut(uri) {
                                    doc.text = text.to_string();
                                    doc.version = version;
                                    self.sync_java_doc(uri);
                                } else if let Some(doc) = self.docs.get_mut(uri) {
                                    doc.update(text.to_string(), version);
                                    self.sync_shadow_doc(uri);
                                    self.schedule_diagnostics(uri, 250);
                                } else {
                                    let path = uri_to_path(uri);
                                    if Self::is_java_uri(uri) {
                                        if let Some(path) = path {
                                            self.java_docs.insert(
                                                uri.to_string(),
                                                JavaDocument {
                                                    path,
                                                    text: text.to_string(),
                                                    version,
                                                },
                                            );
                                            self.sync_java_doc(uri);
                                        }
                                    } else {
                                        self.docs.insert(
                                            uri.to_string(),
                                            DocumentState::new(
                                                uri.to_string(),
                                                path,
                                                text.to_string(),
                                                version,
                                            ),
                                        );
                                        self.sync_shadow_doc(uri);
                                        self.schedule_diagnostics(uri, 250);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = params["textDocument"]["uri"].as_str() {
                    if let Some(text) = params.get("text").and_then(Value::as_str) {
                        if let Some(doc) = self.java_docs.get_mut(uri) {
                            doc.text = text.to_string();
                        } else if let Some(doc) = self.docs.get_mut(uri) {
                            let ver = doc.version;
                            doc.update(text.to_string(), ver);
                        }
                    }
                    if self.java_docs.contains_key(uri) {
                        self.sync_java_doc(uri);
                    } else {
                        self.sync_shadow_doc(uri);
                        self.schedule_diagnostics(uri, 0);
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params["textDocument"]["uri"].as_str() {
                    self.docs.remove(uri);
                    self.java_docs.remove(uri);
                    self.shadows.remove(uri);
                    self.doc_generations.remove(uri);
                    self.publish_diagnostics(uri, Vec::new());
                }
            }
            "textDocument/completion" => {
                if let Some(id) = id {
                    let result = self
                        .with_java_doc_pos(&params, |path, proxy, line, col| {
                            Value::Array(proxy.completion_java(path, line, col))
                        })
                        .or_else(|| {
                            self.with_doc_pos(&params, |doc, siblings, shadow, proxy, line, col| {
                                features::completions(doc, siblings, shadow, proxy, line, col)
                            })
                        })
                        .unwrap_or_else(|| json!({ "isIncomplete": false, "items": [] }));
                    self.send(&make_response(id, result));
                }
            }
            "textDocument/hover" => {
                if let Some(id) = id {
                    let result = self
                        .with_java_doc_pos(&params, |path, proxy, line, col| {
                            proxy.hover_java(path, line, col).unwrap_or(Value::Null)
                        })
                        .or_else(|| {
                            self.with_doc_pos(&params, |doc, siblings, shadow, proxy, line, col| {
                                features::hover(doc, siblings, shadow, proxy, line, col)
                            })
                        })
                        .unwrap_or(Value::Null);
                    self.send(&make_response(id, result));
                }
            }
            "textDocument/definition" => {
                if let Some(id) = id {
                    let result = self
                        .with_java_doc_pos(&params, |path, proxy, line, col| {
                            proxy.definition_java(path, line, col).unwrap_or(Value::Null)
                        })
                        .or_else(|| {
                            self.with_doc_pos(&params, |doc, siblings, shadow, proxy, line, col| {
                                features::goto_definition(doc, siblings, shadow, proxy, line, col)
                            })
                        })
                        .unwrap_or(Value::Null);
                    self.send(&make_response(id, result));
                }
            }
            "textDocument/references" => {
                if let Some(id) = id {
                    let result = self
                        .handle_references(&params)
                        .unwrap_or_else(|| Value::Array(Vec::new()));
                    self.send(&make_response(id, result));
                }
            }
            "textDocument/documentSymbol" => {
                if let Some(id) = id {
                    let result = params["textDocument"]["uri"]
                        .as_str()
                        .and_then(|uri| self.docs.get(uri))
                        .map(features::document_symbols)
                        .unwrap_or_else(|| Value::Array(Vec::new()));
                    self.send(&make_response(id, result));
                }
            }
            _ => {
                if let Some(id) = id {
                    self.send(&make_error_response(
                        id,
                        -32601,
                        format!("Method not supported: {method}"),
                    ));
                }
            }
        }
        true
    }

    fn with_java_doc_pos<F>(&self, params: &Value, f: F) -> Option<Value>
    where
        F: FnOnce(&Path, &JdtlsProxy, u32, u32) -> Value,
    {
        let uri = params["textDocument"]["uri"].as_str()?;
        let line = params["position"]["line"].as_u64()? as u32;
        let col = params["position"]["character"].as_u64()? as u32;
        let doc = self.java_docs.get(uri)?;
        let root = find_project_root(Some(&doc.path))?;
        let proxy = self.jdtls_proxies.get(&root)?;
        Some(f(&doc.path, Arc::as_ref(proxy), line, col))
    }

    fn handle_references(&self, params: &Value) -> Option<Value> {
        let uri = params["textDocument"]["uri"].as_str()?;
        let line = params["position"]["line"].as_u64()? as u32;
        let col = params["position"]["character"].as_u64()? as u32;
        let include_declaration = params["context"]["includeDeclaration"]
            .as_bool()
            .unwrap_or(true);

        if let Some(java_doc) = self.java_docs.get(uri) {
            let root = find_project_root(Some(&java_doc.path))?;
            let proxy = self.jdtls_proxies.get(&root)?;
            let locs = proxy.references_java(
                &java_doc.path,
                line,
                col,
                include_declaration,
            );
            return Some(Value::Array(locs));
        }

        let doc = self.docs.get(uri)?;
        let shadow = self.shadows.get(uri)?;
        let path = doc.path.as_deref()?;
        let root = find_project_root(Some(path))?;
        let proxy = self.jdtls_proxies.get(&root)?;
        let locs = proxy.references_jui(path, shadow, line, col, include_declaration);
        Some(Value::Array(locs))
    }

    fn with_doc_pos<F>(&self, params: &Value, f: F) -> Option<Value>
    where
        F: FnOnce(
            &DocumentState,
            &[analysis::SiblingComponent],
            Option<&ShadowDoc>,
            Option<&JdtlsProxy>,
            u32,
            u32,
        ) -> Value,
    {
        let uri = params["textDocument"]["uri"].as_str()?;
        let line = params["position"]["line"].as_u64()? as u32;
        let col = params["position"]["character"].as_u64()? as u32;
        let doc = self.docs.get(uri)?;
        let siblings = load_sibling_components(doc, &self.docs);
        let shadow = self.shadows.get(uri);
        let proxy = find_project_root(doc.path.as_deref())
            .and_then(|root| self.jdtls_proxies.get(&root))
            .map(Arc::as_ref);
        Some(f(doc, &siblings, shadow, proxy, line, col))
    }
}

/// Runs the JUI Language Server Protocol server over standard input/output (`jui lsp`).
pub fn run_stdio() {
    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut server = Server::new();

    loop {
        match read_message(&mut reader) {
            Ok(Some(msg)) => {
                if !server.handle_message(msg) {
                    break;
                }
            }
            Ok(None) => break,
            Err(err) => {
                eprintln!("[jui lsp] protocol read error: {err}");
                break;
            }
        }
    }
}
