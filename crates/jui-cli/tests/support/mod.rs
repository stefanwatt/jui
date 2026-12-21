//! Shared end-to-end test harness:
//! `.jui` → `jui-compiler` → `javac --release 25` → headless Java driver →
//! binary command buffers → `jui_gpui::protocol::decode_commands` → `DomArena`.

#![allow(dead_code)]

use std::collections::HashMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use jui_compiler::{compile_component, compile_file, CompileOutput};
use jui_gpui::dom::{DomArena, ElementData, NodeKind, ROOT_NODE_ID};
use jui_gpui::protocol::{decode_commands, Command as DomCommand, EVENT_CLICK};

/// Repository root (workspace containing `java/jui-runtime` and `examples`).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct WorkDir {
    path: Option<PathBuf>,
}

impl WorkDir {
    fn new(prefix: &str) -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = env::temp_dir().join(format!(
            "jui-e2e-{prefix}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path)
            .map_err(|e| format!("failed to create temp dir {}: {e}", path.display()))?;
        Ok(Self { path: Some(path) })
    }

    fn path(&self) -> &Path {
        self.path.as_deref().expect("work dir path already taken")
    }

    fn into_path(mut self) -> PathBuf {
        self.path.take().expect("work dir path already taken")
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn find_jdk_tool(tool: &str) -> PathBuf {
    let exe_name = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_string()
    };
    if let Ok(java_home) = env::var("JAVA_HOME") {
        let candidate = PathBuf::from(java_home).join("bin").join(&exe_name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe_name)
}

fn compile_java_sources(
    classes_dir: &Path,
    sources: &[PathBuf],
    classpath: Option<&OsStr>,
) -> Result<(), String> {
    fs::create_dir_all(classes_dir)
        .map_err(|e| format!("failed to create {}: {e}", classes_dir.display()))?;
    let javac = find_jdk_tool("javac");
    let mut cmd = Command::new(&javac);
    cmd.arg("--release").arg("25");
    if let Some(cp) = classpath {
        cmd.arg("-cp").arg(cp);
    }
    cmd.arg("-d").arg(classes_dir);
    cmd.args(sources);
    let output = cmd.output().map_err(|e| {
        format!(
            "failed to invoke `{}`: {e}\n\
             The E2E harness requires OpenJDK 25 (`javac` and `java`). \
             Run inside `nix develop` or install JDK 25 and set JAVA_HOME.",
            javac.display()
        )
    })?;
    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut msg = format!(
            "javac --release 25 failed with exit code {}",
            output.status.code().unwrap_or(1)
        );
        if !stdout.trim().is_empty() {
            msg.push_str("\n--- javac stdout ---\n");
            msg.push_str(stdout.trim_end());
        }
        if !stderr.trim().is_empty() {
            msg.push_str("\n--- javac stderr ---\n");
            msg.push_str(stderr.trim_end());
        }
        return Err(msg);
    }
    Ok(())
}

fn collect_files_rec(
    dir: &Path,
    extensions: &[&str],
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to read dir entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, ".jui-build" | "target" | ".git" | "node_modules") {
                continue;
            }
            collect_files_rec(&path, extensions, out)?;
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn collect_files(dir: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>, String> {
    if !dir.is_dir() {
        return Err(format!("input directory `{}` does not exist", dir.display()));
    }
    let mut files = Vec::new();
    collect_files_rec(dir, extensions, &mut files)?;
    files.sort();
    Ok(files)
}

/// Compiles the runtime + headless driver once per test process so `cargo test`
/// works from a fresh checkout without a prebuilt `java/jui-runtime/build/classes`.
fn runtime_classes() -> Result<PathBuf, String> {
    static RUNTIME: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    RUNTIME.get_or_init(build_runtime_classes).clone()
}

fn build_runtime_classes() -> Result<PathBuf, String> {
    let root = repo_root();
    let main_java = root.join("java/jui-runtime/src/main/java");
    let mut sources = collect_files(&main_java, &["java"])?;
    let driver = root.join("java/jui-runtime/src/test/java/dev/jui/HeadlessDriver.java");
    if !driver.is_file() {
        return Err(format!("missing headless driver source: {}", driver.display()));
    }
    sources.push(driver);

    let work = WorkDir::new("runtime")?;
    let classes_dir = work.path().join("classes");
    compile_java_sources(&classes_dir, &sources, None)?;
    let _kept_path = work.into_path();
    Ok(classes_dir)
}

struct ComponentInfo {
    scope_class: Option<String>,
}

/// Builder describing a `.jui` E2E fixture project (either multi-file directory or inline sources).
pub struct E2eProject {
    project_dir: Option<PathBuf>,
    inline_jui: Vec<(String, String)>,
    inline_java: Vec<(String, String)>,
    entry: Option<String>,
}

impl E2eProject {
    /// Compiles every `.jui` and plain `.java` file under `dir` (like `jui-cli`).
    pub fn from_dir(dir: impl AsRef<Path>) -> Self {
        Self {
            project_dir: Some(dir.as_ref().to_path_buf()),
            inline_jui: Vec::new(),
            inline_java: Vec::new(),
            entry: None,
        }
    }

    /// Compiles a single inline `.jui` component source.
    pub fn inline(component_name: &str, source: &str) -> Self {
        Self {
            project_dir: None,
            inline_jui: vec![(component_name.to_string(), source.to_string())],
            inline_java: Vec::new(),
            entry: None,
        }
    }

    pub fn with_inline_component(mut self, component_name: &str, source: &str) -> Self {
        self.inline_jui
            .push((component_name.to_string(), source.to_string()));
        self
    }

    /// Adds a plain Java source (path relative to the fixture source root).
    pub fn with_java(mut self, relative_path: &str, source: &str) -> Self {
        self.inline_java
            .push((relative_path.to_string(), source.to_string()));
        self
    }

    /// Explicit entry component name (e.g. `App`) or fully-qualified class name.
    pub fn entry(mut self, entry: &str) -> Self {
        self.entry = Some(entry.to_string());
        self
    }

    pub fn mount(self) -> Result<E2eSession, String> {
        self.compile()?.mount()
    }

    pub fn compile(self) -> Result<CompiledProject, String> {
        let work = WorkDir::new("fixture")?;
        let generated_root = work.path().join("generated");
        let java_root = work.path().join("java-src");
        let classes_dir = work.path().join("classes");
        fs::create_dir_all(&generated_root)
            .map_err(|e| format!("failed to create {}: {e}", generated_root.display()))?;

        let mut compiled: Vec<CompileOutput> = Vec::new();
        let mut generated_java_paths = Vec::new();

        let jui_files = match &self.project_dir {
            Some(dir) => collect_files(dir, &["jui"])?,
            None => Vec::new(),
        };
        if jui_files.is_empty() && self.inline_jui.is_empty() {
            return Err("E2E fixture contains no `.jui` sources".to_string());
        }

        for file in jui_files {
            let output = compile_file(&file)
                .map_err(|e| format!("failed to compile {}: {e}", file.display()))?;
            let path = write_generated_component(&generated_root, &output)?;
            generated_java_paths.push(path);
            compiled.push(output);
        }
        for (name, source) in &self.inline_jui {
            let output = compile_component(name, source)
                .map_err(|e| format!("failed to compile inline component `{name}`: {e}"))?;
            let path = write_generated_component(&generated_root, &output)?;
            generated_java_paths.push(path);
            compiled.push(output);
        }

        let mut extra_java_paths = Vec::new();
        if let Some(dir) = &self.project_dir {
            extra_java_paths.extend(collect_files(dir, &["java"])?);
        }
        for (relative_path, source) in &self.inline_java {
            let path = java_root.join(relative_path);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
            }
            fs::write(&path, source)
                .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
            extra_java_paths.push(path);
        }

        let entry_output = select_entry(&compiled, self.entry.as_deref())?;
        let entry_fqn = match &entry_output.package_name {
            Some(pkg) => format!("{pkg}.{}", entry_output.component_name),
            None => entry_output.component_name.clone(),
        };

        let mut all_sources = generated_java_paths;
        all_sources.extend(extra_java_paths);

        let runtime = runtime_classes()?;
        let project_classpath = match &self.project_dir {
            Some(dir) => {
                let manifest = jui_lsp::manifest::load_manifest(dir)
                    .map_err(|e| format!("failed to load jui.toml from {}: {e}", dir.display()))?;
                jui_lsp::manifest::resolve_classpath(dir, manifest.as_ref(), &[])
                    .map_err(|e| format!("failed to resolve jui.toml classpath from {}: {e}", dir.display()))?
            }
            None => Vec::new(),
        };
        let mut cp_entries: Vec<&OsStr> = Vec::with_capacity(1 + project_classpath.len());
        cp_entries.push(runtime.as_os_str());
        for entry in &project_classpath {
            cp_entries.push(entry.as_os_str());
        }
        let javac_cp = env::join_paths(cp_entries)
            .map_err(|e| format!("failed to build E2E classpath: {e}"))?;
        compile_java_sources(&classes_dir, &all_sources, Some(&javac_cp))?;

        let mut components = HashMap::new();
        for output in compiled {
            components.insert(
                output.component_name,
                ComponentInfo {
                    scope_class: output.scope_class,
                },
            );
        }

        Ok(CompiledProject {
            _work_dir: work,
            runtime_classes: runtime,
            project_classpath,
            classes_dir,
            entry_fqn,
            components,
        })
    }
}

fn write_generated_component(root: &Path, output: &CompileOutput) -> Result<PathBuf, String> {
    let mut dir = root.to_path_buf();
    if let Some(pkg) = &output.package_name {
        for seg in pkg.split('.') {
            dir.push(seg);
        }
    }
    fs::create_dir_all(&dir)
        .map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.java", output.component_name));
    fs::write(&path, &output.java_source)
        .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok(path)
}

fn select_entry<'a>(
    compiled: &'a [CompileOutput],
    requested: Option<&str>,
) -> Result<&'a CompileOutput, String> {
    if let Some(requested) = requested {
        return compiled
            .iter()
            .find(|out| {
                let fqn = match &out.package_name {
                    Some(pkg) => format!("{pkg}.{}", out.component_name),
                    None => out.component_name.clone(),
                };
                out.component_name == requested || fqn == requested
            })
            .ok_or_else(|| format!("entry component `{requested}` not found in fixture"));
    }
    if let Some(app) = compiled.iter().find(|out| out.component_name == "App") {
        return Ok(app);
    }
    if compiled.len() == 1 {
        return Ok(&compiled[0]);
    }
    Err("could not determine entry component: no `App` component found; call `.entry(...)`".to_string())
}

/// A compiled fixture ready to be mounted in a headless Java driver process.
pub struct CompiledProject {
    _work_dir: WorkDir,
    runtime_classes: PathBuf,
    project_classpath: Vec<PathBuf>,
    classes_dir: PathBuf,
    entry_fqn: String,
    components: HashMap<String, ComponentInfo>,
}

impl CompiledProject {
    pub fn mount(self) -> Result<E2eSession, String> {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let mut cp = format!(
            "{}{sep}{}",
            self.runtime_classes.display(),
            self.classes_dir.display()
        );
        for entry in &self.project_classpath {
            cp.push_str(sep);
            cp.push_str(&entry.to_string_lossy());
        }
        let java = find_jdk_tool("java");
        let mut child = Command::new(&java)
            .arg("-cp")
            .arg(&cp)
            .arg("dev.jui.HeadlessDriver")
            .arg(&self.entry_fqn)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "failed to launch `{}`: {e}\n\
                     The E2E harness requires OpenJDK 25 (`javac` and `java`). \
                     Run inside `nix develop` or install JDK 25 and set JAVA_HOME.",
                    java.display()
                )
            })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "failed to open HeadlessDriver stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "failed to open HeadlessDriver stdout".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "failed to open HeadlessDriver stderr".to_string())?;

        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_writer = Arc::clone(&stderr_buf);
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                let mut guard = stderr_writer.lock().unwrap_or_else(|e| e.into_inner());
                guard.push_str(&line);
                guard.push('\n');
            }
        });

        let scopes = self
            .components
            .into_iter()
            .map(|(name, info)| (name, info.scope_class))
            .collect();

        let mut session = E2eSession {
            _work_dir: self._work_dir,
            arena: DomArena::new(),
            stdin: Some(stdin),
            stdout: BufReader::new(stdout),
            child: Some(child),
            stderr: stderr_buf,
            registered_count: 0,
            scopes,
            mount_batches: Vec::new(),
            mount_commands: Vec::new(),
            mount_java_nanos: 0,
        };

        let (batches, count, mount_java_nanos) = session.read_initial()?;
        let commands = apply_batches(&mut session.arena, &batches)?;
        session.mount_batches = batches;
        session.mount_commands = commands;
        session.registered_count = count;
        session.mount_java_nanos = mount_java_nanos;
        Ok(session)
    }
}

/// Compile and mount a single inline `.jui` component fixture.
pub fn mount_inline(component_name: &str, source: &str) -> Result<E2eSession, String> {
    E2eProject::inline(component_name, source).mount()
}

/// Compile and mount a multi-file `.jui`/`.java` fixture directory.
pub fn mount_project(dir: impl AsRef<Path>) -> Result<E2eSession, String> {
    E2eProject::from_dir(dir).mount()
}

fn encode_line_payload(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return Err(format!("invalid hex payload length: {}", s.len()));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        let byte = u8::from_str_radix(&s[i..i + 2], 16)
            .map_err(|e| format!("invalid hex payload `{}`: {e}", &s[i..i + 2]))?;
        out.push(byte);
    }
    Ok(out)
}

fn decode_error_payload(rest: &str) -> String {
    match hex_decode(rest) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => rest.trim().to_string(),
    }
}

fn apply_batches(arena: &mut DomArena, batches: &[Vec<u8>]) -> Result<Vec<DomCommand>, String> {
    let mut all = Vec::new();
    for (idx, batch) in batches.iter().enumerate() {
        let decoded = decode_commands(batch).map_err(|e| {
            format!(
                "failed to decode command buffer #{idx}: {e}\nraw hex: {}",
                hex_encode(batch)
            )
        })?;
        for cmd in &decoded {
            arena.apply_command(cmd.clone());
        }
        all.extend(decoded);
    }
    Ok(all)
}

/// Result of dispatching one synthetic event or lifecycle command.
#[derive(Debug, Clone)]
pub struct EventOutcome {
    pub batches: Vec<Vec<u8>>,
    pub commands: Vec<DomCommand>,
    pub registered_count: usize,
    /// Java-side dispatch + signal flush + command-buffer encode time reported by HeadlessDriver.
    pub java_nanos: u64,
}

impl EventOutcome {
    pub fn flush_count(&self) -> usize {
        self.batches.len()
    }
}

/// A live headless Java driver session with the decoded DOM arena.
pub struct E2eSession {
    _work_dir: WorkDir,
    arena: DomArena,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    child: Option<Child>,
    stderr: Arc<Mutex<String>>,
    registered_count: usize,
    scopes: HashMap<String, Option<String>>,
    mount_batches: Vec<Vec<u8>>,
    mount_commands: Vec<DomCommand>,
    mount_java_nanos: u64,
}

impl Drop for E2eSession {
    fn drop(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "QUIT");
            let _ = stdin.flush();
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.wait();
        }
    }
}

impl E2eSession {
    fn stderr_snapshot(&self) -> String {
        self.stderr
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    fn read_line(&mut self) -> Result<String, String> {
        let mut line = String::new();
        match self.stdout.read_line(&mut line) {
            Ok(0) => Err(format!(
                "headless driver closed stdout unexpectedly\n--- driver stderr ---\n{}",
                self.stderr_snapshot()
            )),
            Ok(_) => Ok(line.trim_end_matches(['\r', '\n']).to_string()),
            Err(e) => Err(format!(
                "failed to read headless driver stdout: {e}\n--- driver stderr ---\n{}",
                self.stderr_snapshot()
            )),
        }
    }

    fn parse_count(rest: &str) -> Result<usize, String> {
        rest.trim()
            .parse::<usize>()
            .map_err(|e| format!("invalid registered count `{rest}`: {e}"))
    }

    fn read_initial(&mut self) -> Result<(Vec<Vec<u8>>, usize, u64), String> {
        let mut batches = Vec::new();
        let mut mount_nanos = 0u64;
        loop {
            let line = self.read_line()?;
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("BATCH ") {
                batches.push(hex_decode(rest)?);
            } else if let Some(rest) = line.strip_prefix("TIMING_MOUNT ") {
                mount_nanos = rest
                    .trim()
                    .parse::<u64>()
                    .map_err(|e| format!("invalid mount timing `{rest}`: {e}"))?;
            } else if let Some(rest) = line.strip_prefix("READY ") {
                return Ok((batches, Self::parse_count(rest)?, mount_nanos));
            } else if let Some(rest) = line.strip_prefix("ERROR ") {
                return Err(format!(
                    "headless driver failed to mount component: {}\n--- driver stderr ---\n{}",
                    decode_error_payload(rest),
                    self.stderr_snapshot()
                ));
            } else {
                return Err(format!("unexpected headless driver output: {line}"));
            }
        }
    }

    fn send_command(&mut self, command_line: &str) -> Result<(Vec<Vec<u8>>, usize, u64), String> {
        let write_result = {
            let stdin = self
                .stdin
                .as_mut()
                .ok_or_else(|| "headless driver stdin is closed".to_string())?;
            writeln!(stdin, "{command_line}").and_then(|_| stdin.flush())
        };
        if let Err(e) = write_result {
            return Err(format!(
                "failed to send `{command_line}` to headless driver: {e}\n--- driver stderr ---\n{}",
                self.stderr_snapshot()
            ));
        }

        let mut batches = Vec::new();
        let mut java_nanos = 0u64;
        loop {
            let line = self.read_line()?;
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("BATCH ") {
                batches.push(hex_decode(rest)?);
            } else if let Some(rest) = line.strip_prefix("TIMING ") {
                java_nanos = rest
                    .trim()
                    .parse::<u64>()
                    .map_err(|e| format!("invalid timing `{rest}`: {e}"))?;
            } else if let Some(rest) = line.strip_prefix("OK ") {
                return Ok((batches, Self::parse_count(rest)?, java_nanos));
            } else if let Some(rest) = line.strip_prefix("ERROR ") {
                return Err(format!(
                    "headless driver rejected `{command_line}`: {}\n--- driver stderr ---\n{}",
                    decode_error_payload(rest),
                    self.stderr_snapshot()
                ));
            } else if line == "BYE" {
                return Err("headless driver exited before acknowledging command".to_string());
            } else {
                return Err(format!("unexpected headless driver output: {line}"));
            }
        }
    }

    fn dispatch_line(&mut self, command_line: String) -> Result<EventOutcome, String> {
        let (batches, count, java_nanos) = self.send_command(&command_line)?;
        let commands = apply_batches(&mut self.arena, &batches)?;
        self.registered_count = count;
        Ok(EventOutcome {
            batches,
            commands,
            registered_count: count,
            java_nanos,
        })
    }

    pub fn click(&mut self, callback_id: u32) -> Result<EventOutcome, String> {
        self.dispatch_line(format!("CLICK {callback_id}"))
    }

    pub fn input(&mut self, callback_id: u32, text: &str) -> Result<EventOutcome, String> {
        let encoded = encode_line_payload(text);
        self.dispatch_line(format!("INPUT {callback_id} {encoded}"))
    }

    pub fn change(&mut self, callback_id: u32, value: &str) -> Result<EventOutcome, String> {
        let encoded = encode_line_payload(value);
        self.dispatch_line(format!("CHANGE {callback_id} {encoded}"))
    }

    pub fn keydown(&mut self, callback_id: u32, key: &str) -> Result<EventOutcome, String> {
        if key.contains('\n') || key.contains('\r') {
            return Err("key payload must not contain newlines".to_string());
        }
        self.dispatch_line(format!("KEYDOWN {callback_id} {key}"))
    }

    pub fn mouseenter(&mut self, callback_id: u32) -> Result<EventOutcome, String> {
        self.dispatch_line(format!("MOUSEENTER {callback_id}"))
    }

    pub fn mouseleave(&mut self, callback_id: u32) -> Result<EventOutcome, String> {
        self.dispatch_line(format!("MOUSELEAVE {callback_id}"))
    }

    pub fn mousedown(&mut self, callback_id: u32) -> Result<EventOutcome, String> {
        self.dispatch_line(format!("MOUSEDOWN {callback_id}"))
    }

    pub fn mouseup(&mut self, callback_id: u32) -> Result<EventOutcome, String> {
        self.dispatch_line(format!("MOUSEUP {callback_id}"))
    }

    pub fn dispose(&mut self) -> Result<EventOutcome, String> {
        self.dispatch_line("DISPOSE".to_string())
    }

    pub fn pump(&mut self) -> Result<EventOutcome, String> {
        self.dispatch_line("PUMP".to_string())
    }

    pub fn refresh_registered_count(&mut self) -> Result<usize, String> {
        let (batches, count, _) = self.send_command("COUNT")?;
        if !batches.is_empty() {
            let commands = apply_batches(&mut self.arena, &batches)?;
            if !commands.is_empty() {
                return Err("COUNT command unexpectedly emitted DOM commands".to_string());
            }
        }
        self.registered_count = count;
        Ok(count)
    }

    pub fn registered_count(&self) -> usize {
        self.registered_count
    }

    pub fn mount_batches(&self) -> &[Vec<u8>] {
        &self.mount_batches
    }

    pub fn mount_commands(&self) -> &[DomCommand] {
        &self.mount_commands
    }

    pub fn mount_java_nanos(&self) -> u64 {
        self.mount_java_nanos
    }

    pub fn driver_stderr(&self) -> String {
        self.stderr_snapshot()
    }

    pub fn scope_class(&self, component_name: &str) -> Option<&str> {
        self.scopes
            .get(component_name)
            .and_then(|scope| scope.as_deref())
    }

    pub fn arena(&self) -> &DomArena {
        &self.arena
    }

    pub fn element(&self, id: u32) -> &ElementData {
        match self.arena.get(id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => el,
                other => panic!(
                    "node {id} is not an element ({other:?})\n{}",
                    self.dump_tree()
                ),
            },
            None => panic!("node {id} does not exist\n{}", self.dump_tree()),
        }
    }

    pub fn text(&self, id: u32) -> &str {
        match self.arena.get(id) {
            Some(node) => match &node.kind {
                NodeKind::Text(text) => text,
                other => panic!(
                    "node {id} is not a text node ({other:?})\n{}",
                    self.dump_tree()
                ),
            },
            None => panic!("node {id} does not exist\n{}", self.dump_tree()),
        }
    }

    pub fn children(&self, id: u32) -> &[u32] {
        &self.element(id).children
    }

    pub fn classes(&self, id: u32) -> &[String] {
        &self.element(id).classes
    }

    pub fn attr(&self, id: u32, key: &str) -> Option<&str> {
        self.arena.get_attr(id, key)
    }

    pub fn callback(&self, node_id: u32, event_type: u8) -> Option<u32> {
        self.arena.get_event_callback(node_id, event_type)
    }

    pub fn text_content(&self, id: u32) -> String {
        let mut out = String::new();
        self.collect_text(id, &mut out);
        out
    }

    #[allow(unreachable_patterns)]
    fn collect_text(&self, id: u32, out: &mut String) {
        match self.arena.get(id) {
            Some(node) => match &node.kind {
                NodeKind::Text(text) => out.push_str(text),
                NodeKind::Element(el) => {
                    for &child in &el.children {
                        self.collect_text(child, out);
                    }
                }
                _ => {}
            },
            None => {}
        }
    }

    pub fn all_node_ids(&self) -> Vec<u32> {
        let mut out = Vec::new();
        self.walk_node(ROOT_NODE_ID, &mut out);
        out
    }

    fn walk_node(&self, id: u32, out: &mut Vec<u32>) {
        if self.arena.contains(id) {
            out.push(id);
        }
        if let Some(node) = self.arena.get(id) {
            if let NodeKind::Element(el) = &node.kind {
                for &child in &el.children {
                    self.walk_node(child, out);
                }
            }
        }
    }

    pub fn find_by_tag(&self, tag: &str) -> Vec<u32> {
        self.all_node_ids()
            .into_iter()
            .filter(|&id| {
                id != ROOT_NODE_ID
                    && matches!(
                        self.arena.get(id).map(|n| &n.kind),
                        Some(NodeKind::Element(el)) if el.tag.eq_ignore_ascii_case(tag)
                    )
            })
            .collect()
    }

    pub fn find_by_class(&self, class: &str) -> Vec<u32> {
        self.all_node_ids()
            .into_iter()
            .filter(|&id| {
                id != ROOT_NODE_ID
                    && matches!(
                        self.arena.get(id).map(|n| &n.kind),
                        Some(NodeKind::Element(el)) if el.classes.iter().any(|c| c == class)
                    )
            })
            .collect()
    }

    pub fn find_descendants_by_class(&self, root_id: u32, class: &str) -> Vec<u32> {
        let mut ids = Vec::new();
        self.walk_node(root_id, &mut ids);
        ids.into_iter()
            .filter(|&id| {
                matches!(
                    self.arena.get(id).map(|n| &n.kind),
                    Some(NodeKind::Element(el)) if el.classes.iter().any(|c| c == class)
                )
            })
            .collect()
    }

    pub fn find_by_tag_and_text(&self, tag: &str, text: &str) -> Vec<u32> {
        self.all_node_ids()
            .into_iter()
            .filter(|&id| {
                if id == ROOT_NODE_ID {
                    return false;
                }
                matches!(
                    self.arena.get(id).map(|n| &n.kind),
                    Some(NodeKind::Element(el)) if el.tag.eq_ignore_ascii_case(tag)
                ) && self.text_content(id) == text
            })
            .collect()
    }

    pub fn find_descendants_by_tag_and_text(
        &self,
        root_id: u32,
        tag: &str,
        text: &str,
    ) -> Vec<u32> {
        let mut ids = Vec::new();
        self.walk_node(root_id, &mut ids);
        ids.into_iter()
            .filter(|&id| {
                matches!(
                    self.arena.get(id).map(|n| &n.kind),
                    Some(NodeKind::Element(el)) if el.tag.eq_ignore_ascii_case(tag)
                ) && self.text_content(id) == text
            })
            .collect()
    }

    pub fn one_by_class(&self, class: &str) -> u32 {
        let ids = self.find_by_class(class);
        if ids.len() != 1 {
            panic!(
                "expected exactly one element with class `{class}`, found {ids:?}\n{}",
                self.dump_tree()
            );
        }
        ids[0]
    }

    pub fn one_by_tag_and_text(&self, tag: &str, text: &str) -> u32 {
        let ids = self.find_by_tag_and_text(tag, text);
        if ids.len() != 1 {
            panic!(
                "expected exactly one <{tag}> with text {text:?}, found {ids:?}\n{}",
                self.dump_tree()
            );
        }
        ids[0]
    }

    pub fn one_descendant_by_class(&self, root_id: u32, class: &str) -> u32 {
        let ids = self.find_descendants_by_class(root_id, class);
        if ids.len() != 1 {
            panic!(
                "expected exactly one descendant with class `{class}` under node {root_id}, found {ids:?}\n{}",
                self.dump_tree()
            );
        }
        ids[0]
    }

    pub fn dump_tree(&self) -> String {
        let mut out = String::new();
        for &id in self.arena.root_children() {
            self.dump_node(id, 0, &mut out);
        }
        out
    }

    #[allow(unreachable_patterns)]
    fn dump_node(&self, id: u32, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        match self.arena.get(id) {
            Some(node) => match &node.kind {
                NodeKind::Text(text) => {
                    out.push_str(&format!("{indent}#{id} text {text:?}\n"));
                }
                NodeKind::Element(el) => {
                    out.push_str(&format!(
                        "{indent}#{id} <{}> classes={:?} attrs={:?} events={:?}\n",
                        el.tag, el.classes, el.attrs, el.events
                    ));
                    for &child in &el.children {
                        self.dump_node(child, depth + 1, out);
                    }
                }
                other => {
                    out.push_str(&format!("{indent}#{id} other {other:?}\n"));
                }
            },
            None => out.push_str(&format!("{indent}#{id} <missing>\n")),
        }
    }
}

/// Convenience assertion: invoke a click callback and ensure it was registered.
pub fn click_id(app: &mut E2eSession, callback_id: u32) -> EventOutcome {
    app.click(callback_id)
        .unwrap_or_else(|e| panic!("click callback {callback_id} failed: {e}"))
}

pub fn click_node(app: &mut E2eSession, node_id: u32) -> EventOutcome {
    let cb = app
        .callback(node_id, EVENT_CLICK)
        .unwrap_or_else(|| panic!("node {node_id} has no click handler\n{}", app.dump_tree()));
    click_id(app, cb)
}

pub fn text_node_id(app: &E2eSession, exact_text: &str) -> u32 {
    app.all_node_ids()
        .into_iter()
        .find(|&id| matches!(app.arena().get(id).map(|n| &n.kind), Some(NodeKind::Text(t)) if t == exact_text))
        .unwrap_or_else(|| panic!("no text node with exact text {exact_text:?}\n{}", app.dump_tree()))
}
