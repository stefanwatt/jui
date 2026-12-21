use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

struct LspClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl LspClient {
    fn spawn() -> Self {
        let bin = env!("CARGO_BIN_EXE_jui");
        let mut child = Command::new(bin)
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("failed to spawn `jui lsp`");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn send(&mut self, msg: &Value) {
        let body = serde_json::to_vec(msg).unwrap();
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
        self.stdin.write_all(&body).unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        loop {
            let msg = self.read_message();
            if msg.get("id").and_then(Value::as_i64) == Some(id) {
                return msg;
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }));
    }

    fn read_message(&mut self) -> Value {
        let mut content_length = None;
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.stdout.read_line(&mut line).unwrap();
            assert!(n > 0, "unexpected EOF from `jui lsp`");
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                if k.trim().eq_ignore_ascii_case("Content-Length") {
                    content_length = v.trim().parse::<usize>().ok();
                }
            }
        }
        let len = content_length.expect("missing Content-Length");
        let mut buf = vec![0u8; len];
        std::io::Read::read_exact(&mut self.stdout, &mut buf).unwrap();
        serde_json::from_slice(&buf).unwrap()
    }

    fn read_next_diagnostics(&mut self, uri: &str) -> Vec<Value> {
        loop {
            let msg = self.read_message();
            if msg.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics")
                && msg["params"]["uri"].as_str() == Some(uri)
            {
                return msg["params"]["diagnostics"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
            }
        }
    }

    fn shutdown(mut self) {
        let _ = self.request("shutdown", Value::Null);
        self.notify("exit", Value::Null);
        let _ = self.child.wait();
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn end_to_end_jui_lsp_hover_definition_completion_symbols_and_javac_diagnostics() {
    let root = repo_root();
    let app_path = root.join("examples/counter/App.jui");
    let app_uri = format!("file://{}", app_path.canonicalize().unwrap().display());
    let app_text = fs::read_to_string(&app_path).unwrap();

    let mut client = LspClient::spawn();

    // 1. Initialize
    let init = client.request("initialize", json!({ "capabilities": {} }));
    assert_eq!(init["result"]["serverInfo"]["name"], "jui-lsp");
    assert_eq!(init["result"]["capabilities"]["hoverProvider"], true);
    assert_eq!(init["result"]["capabilities"]["definitionProvider"], true);
    client.notify("initialized", json!({}));

    // 2. Open App.jui -> expect clean fast + javac diagnostics (0 errors)
    client.notify(
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": app_uri,
                "languageId": "jui",
                "version": 1,
                "text": app_text,
            }
        }),
    );
    let fast_diags = client.read_next_diagnostics(&app_uri);
    assert!(fast_diags.is_empty(), "fast diags: {fast_diags:?}");
    let javac_clean = client.read_next_diagnostics(&app_uri);
    assert!(javac_clean.is_empty(), "javac clean diags: {javac_clean:?}");

    // 3. Hover on `{count}` (line 54 -> 0-based line 53)
    let count_line = app_text.lines().position(|l| l.contains("Count: {count}")).unwrap() as u32;
    let count_col = app_text.lines().nth(count_line as usize).unwrap().find("{count}").unwrap() as u32 + 2;
    let hover_count = client.request(
        "textDocument/hover",
        json!({
            "textDocument": { "uri": app_uri },
            "position": { "line": count_line, "character": count_col }
        }),
    );
    let md = hover_count["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(md.contains("$state") && md.contains("State<Integer>"), "hover: {md}");

    // 4. Hover on `<TodoRow` (imported from counter.components.TodoRow!)
    let todo_line = app_text.lines().position(|l| l.contains("<TodoRow")).unwrap() as u32;
    let todo_col = app_text.lines().nth(todo_line as usize).unwrap().find("TodoRow").unwrap() as u32 + 2;
    let hover_comp = client.request(
        "textDocument/hover",
        json!({
            "textDocument": { "uri": app_uri },
            "position": { "line": todo_line, "character": todo_col }
        }),
    );
    let comp_md = hover_comp["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(comp_md.contains("TodoRow") && comp_md.contains("task"), "hover: {comp_md}");

    // 5. Go-to-definition from `{count}` -> `int count = $state(0);`
    let count_decl_line = app_text.lines().position(|l| l.contains("int count = $state(0)")).unwrap() as u64;
    let def_count = client.request(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": app_uri },
            "position": { "line": count_line, "character": count_col }
        }),
    );
    assert_eq!(def_count["result"]["uri"], app_uri);
    assert_eq!(def_count["result"]["range"]["start"]["line"], count_decl_line);

    // 6. Go-to-definition from `<TodoRow` -> `components/TodoRow.jui`
    let def_comp = client.request(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": app_uri },
            "position": { "line": todo_line, "character": todo_col }
        }),
    );
    assert!(
        def_comp["result"]["uri"]
            .as_str()
            .unwrap_or("")
            .ends_with("/components/TodoRow.jui"),
        "def: {def_comp}"
    );

    // 7. Go-to-definition from `card` in `class="... card"` -> `.card` in `<style>`
    let card_line = app_text.lines().position(|l| l.contains("p-5 card")).unwrap() as u32;
    let card_col = app_text.lines().nth(card_line as usize).unwrap().find("card").unwrap() as u32;
    let def_css = client.request(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": app_uri },
            "position": { "line": card_line, "character": card_col + 1 }
        }),
    );
    assert_eq!(def_css["result"]["uri"], app_uri);
    assert!(def_css["result"]["range"]["start"]["line"].as_u64().unwrap() >= 82);

    // 8. Completions inside `class="..."` include scoped `.card` and Tailwind `flex`
    let comp_cls = client.request(
        "textDocument/completion",
        json!({
            "textDocument": { "uri": app_uri },
            "position": { "line": card_line, "character": card_col }
        }),
    );
    let labels: Vec<&str> = comp_cls["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(labels.contains(&"card"), "missing scoped CSS class `card`: {labels:?}");
    assert!(labels.contains(&"flex"), "missing Tailwind `flex`: {labels:?}");

    // 9. Document symbols
    let syms = client.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": app_uri } }),
    );
    let sym_names: Vec<&str> = syms["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    assert!(sym_names.contains(&"count"), "symbols: {sym_names:?}");
    assert!(sym_names.contains(&"doubled"), "symbols: {sym_names:?}");
    assert!(sym_names.contains(&"addItem"), "symbols: {sym_names:?}");

    // 10. Real `javac` diagnostic on Java type error mapped back to `.jui` line!
    let broken = app_text.replace("count = 0", "missingSymbol = 0");
    client.notify(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": app_uri, "version": 2 },
            "contentChanges": [{ "text": broken }]
        }),
    );
    let _fast = client.read_next_diagnostics(&app_uri);
    let javac_diags = client.read_next_diagnostics(&app_uri);
    assert!(
        javac_diags
            .iter()
            .any(|d| d["source"] == "jui-javac"
                && d["message"].as_str().unwrap_or("").contains("cannot find symbol")),
        "expected javac diagnostic, got: {javac_diags:?}"
    );

    client.shutdown();
}

fn jdtls_available() -> bool {
    if let Some(p) = std::env::var_os("JUI_JDTLS") {
        if PathBuf::from(p).is_file() {
            return true;
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if PathBuf::from(home)
            .join(".local/share/nvim/mason/bin/jdtls")
            .is_file()
        {
            return true;
        }
    }
    Command::new("sh")
        .arg("-c")
        .arg("command -v jdtls >/dev/null 2>&1")
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[test]
fn lsp_infers_await_then_value_type_for_dot_completions() {
    if !jdtls_available() {
        eprintln!("skipping jdtls await inference test: jdtls not available");
        return;
    }
    let root = repo_root();
    let runtime_classes = root.join("java/jui-runtime/build/classes");
    if !runtime_classes.is_dir() {
        eprintln!("skipping jdtls await inference test: runtime classes not built");
        return;
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let proj = std::env::temp_dir().join(format!(
        "jui-lsp-await-infer-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&proj);
    fs::create_dir_all(proj.join(".git")).unwrap();
    fs::write(
        proj.join("Task.java"),
        "package demo;\npublic record Task(String title) {}\n",
    )
    .unwrap();
    let app_path = proj.join("App.jui");
    let app_src = r#"<script>
    package demo;
    import java.util.concurrent.CompletableFuture;

    CompletableFuture<Task> future = $state(CompletableFuture.completedFuture(new Task("x")));
</script>
{#await future}
    <p>pending</p>
{:then value}
    <span>{value.}</span>
{:catch err}
    <span>{err.getMessage()}</span>
{/await}
"#;
    fs::write(&app_path, app_src).unwrap();
    let app_uri = format!("file://{}", app_path.canonicalize().unwrap().display());

    let mut client = LspClient::spawn();
    let init = client.request("initialize", json!({ "capabilities": {} }));
    assert_eq!(init["result"]["serverInfo"]["name"], "jui-lsp");
    client.notify("initialized", json!({}));
    client.notify(
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": app_uri,
                "languageId": "jui",
                "version": 1,
                "text": app_src,
            }
        }),
    );
    let _fast = client.read_next_diagnostics(&app_uri);

    let line = app_src
        .lines()
        .position(|l| l.contains("value.}"))
        .unwrap() as u32;
    let col = app_src
        .lines()
        .nth(line as usize)
        .unwrap()
        .find("value.")
        .unwrap() as u32
        + "value.".len() as u32;

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
    let mut found = false;
    let mut last_labels: Vec<String> = Vec::new();
    while std::time::Instant::now() < deadline {
        let resp = client.request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": app_uri },
                "position": { "line": line, "character": col }
            }),
        );
        let labels: Vec<String> = resp["result"]["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i["label"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if labels.iter().any(|l| l.contains("title")) {
            found = true;
            break;
        }
        last_labels = labels;
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    assert!(
        found,
        "expected Task.title completion on `value.`; last labels: {last_labels:?}"
    );
    client.shutdown();
    let _ = fs::remove_dir_all(&proj);
}

fn collect_jui_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));
    let mut paths: Vec<PathBuf> = entries
        .map(|e| e.expect("dir entry").path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == ".jui-build" || n == "target")
            {
                continue;
            }
            collect_jui_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jui") {
            out.push(path);
        }
    }
}

#[test]
fn lsp_reports_zero_false_diagnostics_for_every_workbench_component() {
    let root = repo_root();
    let workbench = root.join("examples/workbench");
    let mut files = Vec::new();
    collect_jui_files(&workbench, &mut files);
    assert!(
        files.len() >= 5,
        "expected App + DataList/Dialog/Tabs/StatusBar, found: {files:?}"
    );

    let mut client = LspClient::spawn();
    let init = client.request("initialize", json!({ "capabilities": {} }));
    assert_eq!(init["result"]["serverInfo"]["name"], "jui-lsp");
    client.notify("initialized", json!({}));

    for path in &files {
        let uri = format!("file://{}", path.canonicalize().unwrap().display());
        let text = fs::read_to_string(path).unwrap();
        client.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "jui",
                    "version": 1,
                    "text": text,
                }
            }),
        );
        let fast = client.read_next_diagnostics(&uri);
        assert!(
            fast.is_empty(),
            "fast diagnostics for {}: {fast:?}",
            path.display()
        );
        let javac = client.read_next_diagnostics(&uri);
        assert!(
            javac.is_empty(),
            "javac diagnostics for {}: {javac:?}",
            path.display()
        );
    }

    client.shutdown();
}
