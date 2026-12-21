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
