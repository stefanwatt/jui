//! Position-preserving Shadow `.java` projector for `.jui` single-file components.
//!
//! Projects a `.jui` file into a valid Java class so `jdtls` can provide real Java
//! type-checking, hover documentation, dot-completions (`draft.`, `items.`, `task.`),
//! JDK/project class completions, and go-to-definition into `.java` and `.jui` files.

use tree_sitter::{Node, Parser};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanMap {
    pub jui_line: u32,    // 0-based
    pub jui_col: u32,     // 0-based UTF-16/char col
    pub shadow_line: u32, // 0-based
    pub shadow_col: u32,  // 0-based
    pub len: u32,         // length of mapped region on that line (UTF-16 units)
}

#[derive(Debug, Clone)]
pub struct ShadowDoc {
    pub component_name: String,
    pub package_name: Option<String>,
    pub java_source: String,
    pub spans: Vec<SpanMap>,
}

impl ShadowDoc {
    /// Maps a 0-based `(line, col)` in `.jui` to a 0-based `(line, col)` in `shadow.java_source`.
    pub fn jui_to_shadow(&self, jui_line: u32, jui_col: u32) -> Option<(u32, u32)> {
        let mut boundary_match: Option<(u32, u32)> = None;
        for span in &self.spans {
            if span.jui_line != jui_line {
                continue;
            }
            let end = span.jui_col.saturating_add(span.len);
            if jui_col >= span.jui_col && jui_col < end {
                let offset = jui_col - span.jui_col;
                return Some((span.shadow_line, span.shadow_col + offset));
            }
            if jui_col == end && boundary_match.is_none() {
                boundary_match = Some((span.shadow_line, span.shadow_col + span.len));
            }
        }
        boundary_match
    }

    /// Maps a 0-based `(line, col)` in `shadow.java_source` back to a 0-based `(line, col)` in `.jui`.
    pub fn shadow_to_jui(&self, shadow_line: u32, shadow_col: u32) -> Option<(u32, u32)> {
        let mut boundary_match: Option<(u32, u32)> = None;
        for span in &self.spans {
            if span.shadow_line != shadow_line {
                continue;
            }
            let end = span.shadow_col.saturating_add(span.len);
            if shadow_col >= span.shadow_col && shadow_col < end {
                let offset = shadow_col - span.shadow_col;
                return Some((span.jui_line, span.jui_col + offset));
            }
            if shadow_col == end && boundary_match.is_none() {
                boundary_match = Some((span.jui_line, span.jui_col + span.len));
            }
        }
        boundary_match
    }
}

/// Builds a position-preserving shadow `.java` document for a `.jui` component.
pub fn build_shadow_java(component_name: &str, jui_source: &str) -> ShadowDoc {
    let line_index = LineIndex::new(jui_source);
    let mut builder = ShadowBuilder::new();

    // 1. Extract <script>...</script> resiliently (works even with syntax errors mid-edit).
    let script_lines = extract_script_lines(jui_source, &line_index);

    // 2. Split leading `package` and `import` declarations from the class body.
    let mut package_name: Option<String> = None;
    let mut package_line: Option<ScriptLine<'_>> = None;
    let mut import_lines: Vec<ScriptLine<'_>> = Vec::new();
    let mut body_start_idx = 0usize;
    let mut in_block_comment = false;

    for (idx, sl) in script_lines.iter().enumerate() {
        let trimmed = sl.text.trim();
        if in_block_comment {
            if trimmed.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("/*") {
            if !trimmed.contains("*/") {
                in_block_comment = true;
            }
            continue;
        }
        if let Some(pkg) = parse_package_decl(trimmed) {
            package_name = Some(pkg);
            package_line = Some(sl.clone());
            body_start_idx = idx + 1;
            continue;
        }
        if trimmed.starts_with("import ") && trimmed.ends_with(';') {
            import_lines.push(sl.clone());
            body_start_idx = idx + 1;
            continue;
        }
        body_start_idx = idx;
        break;
    }
    if body_start_idx == 0 && (!import_lines.is_empty() || package_line.is_some()) {
        body_start_idx = script_lines.len();
    }

    // Emit package declaration first (Java requires `package` before `import`).
    if let Some(pkg_sl) = package_line {
        builder.push_mapped_line(&pkg_sl, "", "");
    }

    // Emit user imports verbatim with 1:1 SpanMaps.
    let mut existing_imports: Vec<String> = Vec::new();
    for imp in &import_lines {
        existing_imports.push(imp.text.trim().to_string());
        builder.push_mapped_line(imp, "", "");
    }

    // Emit required JUI runtime imports if not already imported.
    let required_imports = [
        ("dev.jui.dom.Element", "dev.jui.dom.*"),
        ("dev.jui.dom.InputEvent", "dev.jui.dom.*"),
        ("dev.jui.dom.KeyEvent", "dev.jui.dom.*"),
        ("dev.jui.component.Component", "dev.jui.component.*"),
        ("dev.jui.component.Lifecycle", "dev.jui.component.*"),
        ("dev.jui.component.MountHandle", "dev.jui.component.*"),
        ("dev.jui.component.Slot", "dev.jui.component.*"),
        ("dev.jui.component.Snippet0", "dev.jui.component.*"),
        ("dev.jui.component.Snippet1", "dev.jui.component.*"),
        ("dev.jui.component.Snippet2", "dev.jui.component.*"),
        ("dev.jui.component.Snippet3", "dev.jui.component.*"),
        ("dev.jui.component.Snippet4", "dev.jui.component.*"),
        ("dev.jui.context.Context", "dev.jui.context.*"),
        ("dev.jui.context.ContextKey", "dev.jui.context.*"),
        ("dev.jui.signal.Signal", "dev.jui.signal.*"),
        ("dev.jui.signal.Binding", "dev.jui.signal.*"),
        ("dev.jui.signal.ErrorHandler", "dev.jui.signal.*"),
        ("dev.jui.signal.Resource", "dev.jui.signal.*"),
        ("dev.jui.signal.ReactiveList", "dev.jui.signal.*"),
        ("dev.jui.signal.ReactiveMap", "dev.jui.signal.*"),
        ("dev.jui.signal.ReactiveSet", "dev.jui.signal.*"),
    ];
    for (fqn, wildcard) in required_imports {
        let already = existing_imports.iter().any(|imp| {
            imp == &format!("import {fqn};") || imp == &format!("import {wildcard};") || imp == &format!("import static {fqn};")
        });
        if !already {
            builder.push_synthetic_line(&format!("import {fqn};"));
        }
    }
    for static_fqn in [
        "dev.jui.component.Lifecycle.onMount",
        "dev.jui.component.Lifecycle.onDestroy",
    ] {
        let stmt = format!("import static {static_fqn};");
        let already = existing_imports.iter().any(|imp| {
            imp == &stmt || imp == "import static dev.jui.component.Lifecycle.*;"
        });
        if !already {
            builder.push_synthetic_line(&stmt);
        }
    }

    let safe_name = sanitize_class_name(component_name);
    builder.push_synthetic_line(&format!("public class {safe_name} implements Component {{"));

    // 3. Emit <script> body lines verbatim, wrapping top-level `$effect(...)` in `{ ... }`.
    let body_lines = if body_start_idx <= script_lines.len() {
        &script_lines[body_start_idx..]
    } else {
        &[]
    };
    emit_script_body(&mut builder, body_lines);

    let has_children_decl = body_lines.iter().any(|l| {
        let t = l.text.trim();
        t.contains(" children ") || t.contains(" children=") || t.contains(" children;")
    });
    if !has_children_decl {
        builder.push_synthetic_line("    private Slot children;");
    }

    // 4. Project markup expressions into synthetic `void __jui_template__() { ... }`.
    builder.push_synthetic_line("    void __jui_template__() {");
    project_markup(&mut builder, jui_source, &line_index);
    builder.push_synthetic_line("    }");

    // 5. Emit rune helper stubs + `mount` stub at the bottom of the class.
    builder.push_synthetic_line(
        "    @Override public void mount(dev.jui.dom.Element parent, dev.jui.dom.Node anchor) {}",
    );
    builder.push_synthetic_line(
        "    private static <T> T __jui_unwrapFuture(java.util.concurrent.CompletionStage<T> stage) { return null; }",
    );
    builder.push_synthetic_line("    private static <T> T $state(T initial) { return initial; }");
    builder.push_synthetic_line("    private static <T> T $derived(T value) { return value; }");
    builder.push_synthetic_line("    private static <T> T $prop() { return null; }");
    builder.push_synthetic_line("    private static <T> T $prop(T defaultValue) { return defaultValue; }");
    builder.push_synthetic_line("    private static <T> T $bindable() { return null; }");
    builder.push_synthetic_line("    private static <T> T $bindable(T defaultValue) { return defaultValue; }");
    builder.push_synthetic_line("    private static void $effect(Runnable fn) {}");
    builder.push_synthetic_line("    private static void $effect(java.util.function.Supplier<Runnable> fn) {}");
    builder.push_synthetic_line("    private static void $effect_pre(Runnable fn) {}");
    builder.push_synthetic_line("    private static void $effect_pre(java.util.function.Supplier<Runnable> fn) {}");
    builder.push_synthetic_line("    private static void $effect_root(Runnable fn) {}");
    builder.push_synthetic_line("    private static void $effect_root(java.util.function.Supplier<Runnable> fn) {}");
    builder.push_synthetic_line("    private static void $effect_root(java.util.function.Consumer<Runnable> fn) {}");
    builder.push_synthetic_line("}");

    ShadowDoc {
        component_name: safe_name,
        package_name,
        java_source: builder.out,
        spans: builder.spans,
    }
}

enum ShadowPart {
    Text(String),
    Mapped { start: usize, end: usize },
}

#[derive(Debug, Clone)]
struct ScriptLine<'a> {
    jui_line: u32,
    jui_col: u32,
    text: &'a str,
}

struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    fn new(text: &str) -> Self {
        let mut line_starts = vec![0usize];
        for (idx, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    fn byte_to_pos(&self, text: &str, byte_offset: usize) -> (u32, u32) {
        let clamped = byte_offset.min(text.len());
        let line_idx = match self.line_starts.binary_search(&clamped) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.line_starts[line_idx];
        let col = utf16_len(&text[line_start..clamped]);
        (line_idx as u32, col)
    }
}

struct ShadowBuilder {
    out: String,
    spans: Vec<SpanMap>,
    current_line: u32,
    temp_counter: usize,
}

impl ShadowBuilder {
    fn new() -> Self {
        Self {
            out: String::with_capacity(2048),
            spans: Vec::new(),
            current_line: 0,
            temp_counter: 0,
        }
    }

    fn next_id(&mut self) -> usize {
        let id = self.temp_counter;
        self.temp_counter += 1;
        id
    }

    fn push_synthetic_line(&mut self, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
        self.current_line += 1;
    }

    fn push_mapped_line(&mut self, sl: &ScriptLine<'_>, prefix: &str, suffix: &str) {
        self.push_mapped_line_with_text(sl, sl.text, prefix, suffix);
    }

    fn push_mapped_line_with_text(
        &mut self,
        sl: &ScriptLine<'_>,
        line_text: &str,
        prefix: &str,
        suffix: &str,
    ) {
        let shadow_col = utf16_len(prefix);
        // Alias rewrites keep identical char length, so original JUI columns align exactly.
        let len = utf16_len(sl.text);
        self.out.push_str(prefix);
        self.out.push_str(line_text);
        self.out.push_str(suffix);
        self.out.push('\n');
        self.spans.push(SpanMap {
            jui_line: sl.jui_line,
            jui_col: sl.jui_col,
            shadow_line: self.current_line,
            shadow_col,
            len,
        });
        self.current_line += 1;
    }

    /// Emits a single shadow line composed of synthetic text and 1:1 mapped JUI slices.
    fn push_piecewise_line(
        &mut self,
        jui_source: &str,
        line_index: &LineIndex,
        parts: &[ShadowPart],
    ) {
        let shadow_line = self.current_line;
        let mut col: u32 = 0;
        for part in parts {
            match part {
                ShadowPart::Text(text) => {
                    self.out.push_str(text);
                    col += utf16_len(text);
                }
                ShadowPart::Mapped { start, end } => {
                    let slice = &jui_source[*start..*end];
                    let (jui_line, jui_col) = line_index.byte_to_pos(jui_source, *start);
                    let len = utf16_len(slice);
                    self.spans.push(SpanMap {
                        jui_line,
                        jui_col,
                        shadow_line,
                        shadow_col: col,
                        len,
                    });
                    self.out.push_str(slice);
                    col += len;
                }
            }
        }
        self.out.push('\n');
        self.current_line += 1;
    }

    /// Emits a possibly multi-line `.jui` slice wrapped in `prefix` and `suffix`,
    /// recording a 1:1 `SpanMap` for every line of `slice`.
    fn push_mapped_expr(
        &mut self,
        jui_source: &str,
        line_index: &LineIndex,
        start_byte: usize,
        end_byte: usize,
        prefix: &str,
        suffix: &str,
    ) {
        if start_byte > end_byte || end_byte > jui_source.len() {
            return;
        }
        let slice = &jui_source[start_byte..end_byte];
        let (start_line, start_col) = line_index.byte_to_pos(jui_source, start_byte);
        let lines: Vec<&str> = slice.split('\n').collect();
        let last_idx = lines.len().saturating_sub(1);

        for (i, raw_line) in lines.iter().enumerate() {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let pre = if i == 0 { prefix } else { "" };
            let suf = if i == last_idx { suffix } else { "" };
            let jui_line = start_line + i as u32;
            let jui_col = if i == 0 { start_col } else { 0 };
            let shadow_col = utf16_len(pre);
            let len = utf16_len(line);

            self.out.push_str(pre);
            self.out.push_str(line);
            self.out.push_str(suf);
            self.out.push('\n');

            self.spans.push(SpanMap {
                jui_line,
                jui_col,
                shadow_line: self.current_line,
                shadow_col,
                len,
            });
            self.current_line += 1;
        }
    }
}

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn sanitize_class_name(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if i == 0 {
            if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
                out.push(ch);
            } else {
                out.push('_');
                if ch.is_ascii_digit() {
                    out.push(ch);
                }
            }
        } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "Component".to_string()
    } else {
        out
    }
}

fn parse_package_decl(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix("package ")?.trim();
    let pkg = rest.strip_suffix(';')?.trim();
    if pkg.is_empty() {
        None
    } else {
        Some(pkg.to_string())
    }
}

/// Resiliently extracts the `<script>...</script>` body lines with their exact
/// 0-based `(jui_line, jui_col)` positions.
fn extract_script_lines<'a>(jui_source: &'a str, line_index: &LineIndex) -> Vec<ScriptLine<'a>> {
    let lower = jui_source.to_ascii_lowercase();
    let mut search_from = 0usize;
    let mut body_start: Option<usize> = None;

    while let Some(rel) = lower[search_from..].find("<script") {
        let tag_start = search_from + rel;
        let after = tag_start + "<script".len();
        let next_byte = lower.as_bytes().get(after).copied();
        let valid_boundary = matches!(
            next_byte,
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
        );
        if valid_boundary {
            if let Some(gt_rel) = lower[after..].find('>') {
                body_start = Some(after + gt_rel + 1);
                break;
            }
        }
        search_from = after;
    }

    let Some(start_byte) = body_start else {
        return Vec::new();
    };

    let end_byte = lower[start_byte..]
        .find("</script>")
        .map(|rel| start_byte + rel)
        .unwrap_or(jui_source.len());

    let body = &jui_source[start_byte..end_byte];
    let mut result = Vec::new();
    let mut cursor = start_byte;

    for raw_line in body.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let (jui_line, jui_col) = line_index.byte_to_pos(jui_source, cursor);
        // Skip empty leading fragment immediately after `<script>` before first newline
        if !(cursor == start_byte && line.is_empty()) {
            // Skip trailing whitespace-only fragment immediately before `</script>`
            let is_trailing_before_close =
                cursor + raw_line.len() == end_byte && line.trim().is_empty();
            if !is_trailing_before_close {
                result.push(ScriptLine {
                    jui_line,
                    jui_col,
                    text: line,
                });
            }
        }
        cursor += raw_line.len() + 1;
    }

    result
}

/// Emits `<script>` body lines verbatim while wrapping top-level `$effect(...);`
/// statements in an instance initializer block `{ ... }` so they are valid Java.
fn emit_script_body(builder: &mut ShadowBuilder, lines: &[ScriptLine<'_>]) {
    let mut brace_depth: i32 = 0;
    let mut in_block_comment = false;
    let mut in_effect = false;
    let mut effect_paren_depth: i32 = 0;
    let mut effect_brace_depth: i32 = 0;

    for sl in lines {
        let trimmed = sl.text.trim();
        let starts_effect = !in_effect
            && !in_block_comment
            && brace_depth == 0
            && is_top_level_mount_call_start(trimmed);

        let prefix = if starts_effect {
            in_effect = true;
            effect_paren_depth = 0;
            effect_brace_depth = 0;
            "{ "
        } else {
            ""
        };

        let mut effect_finished_on_this_line = false;
        scan_java_line(
            sl.text,
            &mut in_block_comment,
            &mut brace_depth,
            in_effect,
            &mut effect_paren_depth,
            &mut effect_brace_depth,
            &mut effect_finished_on_this_line,
        );

        let suffix = if in_effect && effect_finished_on_this_line {
            in_effect = false;
            " }"
        } else {
            ""
        };

        // `$effect.pre(...)` and `$effect.root(...)` are rewritten to same-length stub method
        // names so they resolve cleanly in the shadow Java projection without shifting columns.
        let rewritten = rewrite_effect_rune_aliases(sl.text);
        builder.push_mapped_line_with_text(sl, &rewritten, prefix, suffix);
    }

    // If user is mid-typing an unclosed `$effect(...)`, close the initializer block cleanly.
    if in_effect {
        builder.push_synthetic_line("    }");
    }
}

fn rewrite_effect_rune_aliases(line: &str) -> String {
    line.replace("$effect.pre", "$effect_pre")
        .replace("$effect.root", "$effect_root")
}

fn is_top_level_mount_call_start(trimmed: &str) -> bool {
    let starts_bare_call = |kw: &str| {
        let Some(rest) = trimmed.strip_prefix(kw) else {
            return false;
        };
        rest.trim_start().starts_with('(')
    };
    let starts_qualified_call = |root: &str, methods: &[&str]| {
        let Some(rest) = trimmed.strip_prefix(root) else {
            return false;
        };
        let Some(after_dot) = rest.trim_start().strip_prefix('.') else {
            return false;
        };
        let after_dot = after_dot.trim_start();
        for method in methods {
            if let Some(after_method) = after_dot.strip_prefix(method) {
                if after_method.trim_start().starts_with('(') {
                    return true;
                }
            }
        }
        false
    };

    if let Some(rest) = trimmed.strip_prefix("$effect") {
        let rest = rest.trim_start();
        if rest.starts_with('(') {
            return true;
        }
        if let Some(after_dot) = rest.strip_prefix('.') {
            let after_dot = after_dot.trim_start();
            for alias in ["pre", "root"] {
                if let Some(after_alias) = after_dot.strip_prefix(alias) {
                    if after_alias.trim_start().starts_with('(') {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    starts_bare_call("onMount")
        || starts_bare_call("onDestroy")
        || starts_qualified_call("Lifecycle", &["onMount", "onDestroy"])
        || starts_qualified_call("Context", &["set"])
}

/// Scans a Java line updating `brace_depth`, `in_block_comment`, and `$effect` nesting state,
/// ignoring delimiters inside string/char literals and comments.
fn scan_java_line(
    line: &str,
    in_block_comment: &mut bool,
    brace_depth: &mut i32,
    in_effect: bool,
    effect_paren_depth: &mut i32,
    effect_brace_depth: &mut i32,
    effect_finished: &mut bool,
) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_string = false;
    let mut in_char = false;

    while i < len {
        let b = bytes[i];
        if *in_block_comment {
            if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if in_char {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
            continue;
        }

        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            break;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'\'' {
            in_char = true;
            i += 1;
            continue;
        }

        match b {
            b'{' => {
                *brace_depth += 1;
                if in_effect {
                    *effect_brace_depth += 1;
                }
            }
            b'}' => {
                *brace_depth = (*brace_depth - 1).max(0);
                if in_effect {
                    *effect_brace_depth = (*effect_brace_depth - 1).max(0);
                }
            }
            b'(' => {
                if in_effect {
                    *effect_paren_depth += 1;
                }
            }
            b')' => {
                if in_effect {
                    *effect_paren_depth = (*effect_paren_depth - 1).max(0);
                }
            }
            b';' => {
                if in_effect && *effect_paren_depth == 0 && *effect_brace_depth == 0 {
                    *effect_finished = true;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Walks the `tree-sitter-jui` AST and projects markup expressions, `{#if}`, `{#each}`,
/// and event/attribute expressions into `__jui_template__()`.
fn project_markup(builder: &mut ShadowBuilder, jui_source: &str, line_index: &LineIndex) {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_jui::LANGUAGE.into()).is_err() {
        return;
    }
    let Some(tree) = parser.parse(jui_source, None) else {
        return;
    };
    let root = tree.root_node();
    // Hoist top-level `{#snippet}` declarations first to match `codegen.rs` visibility.
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        if child.kind() == "snippet_block" {
            emit_snippet_block(builder, child, jui_source, line_index, 2);
        }
    }
    let mut cursor2 = root.walk();
    for child in root.children(&mut cursor2) {
        if child.kind() == "snippet_block" {
            continue;
        }
        walk_node(builder, child, jui_source, line_index, 2);
    }
}

fn walk_node(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    match node.kind() {
        "script_element" | "style_element" | "comment" | "text" => {}

        "each_block" => {
            emit_each_block(builder, node, jui_source, line_index, indent);
        }

        "if_block" => {
            emit_if_block(builder, node, jui_source, line_index, indent);
        }

        "key_block" => {
            emit_key_block(builder, node, jui_source, line_index, indent);
        }

        "await_block" => {
            emit_await_block(builder, node, jui_source, line_index, indent);
        }

        "snippet_block" => {
            emit_snippet_block(builder, node, jui_source, line_index, indent);
        }

        "render_tag" => {
            emit_render_tag(builder, node, jui_source, line_index, indent);
        }

        "const_tag" => {
            emit_const_tag(builder, node, jui_source, line_index, indent);
        }

        "attribute" => {
            emit_attribute_expr(builder, node, jui_source, line_index, indent);
        }

        "interpolation" => {
            if let Some(raw_expr) = find_child_by_kind(node, "raw_expression") {
                let id = builder.next_id();
                let pad = "    ".repeat(indent);
                let prefix = format!("{pad}Object __v{id} = (");
                builder.push_mapped_expr(
                    jui_source,
                    line_index,
                    raw_expr.start_byte(),
                    raw_expr.end_byte(),
                    &prefix,
                    ");",
                );
            }
        }

        "raw_expression" => {
            // Error-recovery fallback: if a raw_expression sits directly inside an ERROR node.
            let id = builder.next_id();
            let pad = "    ".repeat(indent);
            let prefix = format!("{pad}Object __v{id} = (");
            builder.push_mapped_expr(
                jui_source,
                line_index,
                node.start_byte(),
                node.end_byte(),
                &prefix,
                ");",
            );
        }

        "element" => {
            let mut has_scoped_child = false;
            let mut c = node.walk();
            for child in node.children(&mut c) {
                if matches!(child.kind(), "const_tag" | "snippet_block") {
                    has_scoped_child = true;
                    break;
                }
            }
            if has_scoped_child {
                let pad = "    ".repeat(indent);
                builder.push_synthetic_line(&format!("{pad}{{"));
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    walk_node(builder, child, jui_source, line_index, indent + 1);
                }
                builder.push_synthetic_line(&format!("{pad}}}"));
            } else {
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    walk_node(builder, child, jui_source, line_index, indent);
                }
            }
        }

        _ => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                walk_node(builder, child, jui_source, line_index, indent);
            }
        }
    }
}

fn emit_each_block(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let pad = "    ".repeat(indent);
    let inner_pad = "    ".repeat(indent + 1);
    let each_start = find_child_by_kind(node, "each_start");

    let binding_node = each_start.and_then(|s| s.child_by_field_name("binding"));
    let iterable_node = each_start.and_then(|s| s.child_by_field_name("iterable"));
    let index_node = each_start.and_then(|s| s.child_by_field_name("index"));
    let key_node = each_start.and_then(|s| s.child_by_field_name("key"));

    let fallback_binding = format!("__item{}", builder.next_id());
    let binding_name = binding_node
        .and_then(|n| n.utf8_text(jui_source.as_bytes()).ok())
        .filter(|s| !s.is_empty())
        .unwrap_or(&fallback_binding);

    if let Some(iter_node) = iterable_node {
        // Emit `for (var <binding> : (<iterable>)) {` mapping both `<binding>` and `<iterable>`
        // when `<iterable>` is single-line, or mapping `<iterable>` cleanly across multiple lines.
        let prefix = format!("{pad}for (var {binding_name} : (");
        let for_shadow_line = builder.current_line;
        let binding_shadow_col = utf16_len(&format!("{pad}for (var "));
        if let Some(b_node) = binding_node {
            let (b_line, b_col) = line_index.byte_to_pos(jui_source, b_node.start_byte());
            builder.spans.push(SpanMap {
                jui_line: b_line,
                jui_col: b_col,
                shadow_line: for_shadow_line,
                shadow_col: binding_shadow_col,
                len: utf16_len(binding_name),
            });
        }
        builder.push_mapped_expr(
            jui_source,
            line_index,
            iter_node.start_byte(),
            iter_node.end_byte(),
            &prefix,
            ")) {",
        );
    } else {
        builder.push_synthetic_line(&format!(
            "{pad}for (var {binding_name} : java.util.Collections.emptyList()) {{"
        ));
    }

    if let Some(idx_node) = index_node {
        if let Ok(idx_name) = idx_node.utf8_text(jui_source.as_bytes()) {
            if !idx_name.is_empty() {
                let (idx_line, idx_col) = line_index.byte_to_pos(jui_source, idx_node.start_byte());
                let idx_prefix = format!("{inner_pad}int ");
                let shadow_line = builder.current_line;
                builder.push_synthetic_line(&format!("{idx_prefix}{idx_name} = 0;"));
                builder.spans.push(SpanMap {
                    jui_line: idx_line,
                    jui_col: idx_col,
                    shadow_line,
                    shadow_col: utf16_len(&idx_prefix),
                    len: utf16_len(idx_name),
                });
            }
        }
    }

    if let Some(k_node) = key_node {
        let id = builder.next_id();
        let prefix = format!("{inner_pad}Object __k{id} = (");
        builder.push_mapped_expr(
            jui_source,
            line_index,
            k_node.start_byte(),
            k_node.end_byte(),
            &prefix,
            ");",
        );
    }

    let mut else_clause: Option<Node<'_>> = None;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "each_start" | "each_end" => continue,
            "else_clause" => {
                else_clause = Some(child);
            }
            _ => walk_node(builder, child, jui_source, line_index, indent + 1),
        }
    }

    builder.push_synthetic_line(&format!("{pad}}}"));

    if let Some(else_node) = else_clause {
        builder.push_synthetic_line(&format!("{pad}if (true) {{"));
        let mut ec = else_node.walk();
        for grand in else_node.children(&mut ec) {
            walk_node(builder, grand, jui_source, line_index, indent + 1);
        }
        builder.push_synthetic_line(&format!("{pad}}}"));
    }
}

fn emit_await_block(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let pad = "    ".repeat(indent);
    let inner_pad = "    ".repeat(indent + 1);
    let branch_pad = "    ".repeat(indent + 2);
    let await_start = find_child_by_kind(node, "await_start");
    let future_node = await_start.and_then(|s| s.child_by_field_name("future"));
    let shorthand_then = await_start.and_then(|s| s.child_by_field_name("then_binding"));
    let shorthand_catch = await_start.and_then(|s| s.child_by_field_name("catch_binding"));
    let id = builder.next_id();
    let await_var = format!("__await{id}");

    if let Some(future) = future_node {
        let prefix = format!("{pad}{{ var {await_var} = __jui_unwrapFuture(");
        builder.push_mapped_expr(
            jui_source,
            line_index,
            future.start_byte(),
            future.end_byte(),
            &prefix,
            ");",
        );
    } else {
        builder.push_synthetic_line(&format!(
            "{pad}{{ var {await_var} = __jui_unwrapFuture((java.util.concurrent.CompletionStage<Object>) null);"
        ));
    }

    let mut top_nodes: Vec<Node<'_>> = Vec::new();
    let mut explicit_then: Option<(Option<Node<'_>>, Vec<Node<'_>>)> = None;
    let mut explicit_catch: Option<(Option<Node<'_>>, Vec<Node<'_>>)> = None;

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "await_start" | "await_end" => {}
            "await_then_clause" | "await_catch_clause" => {
                let binding = child.child_by_field_name("binding");
                let mut body = Vec::new();
                let mut c2 = child.walk();
                for sub in child.children(&mut c2) {
                    if binding.map(|b| b.id() == sub.id()).unwrap_or(false) {
                        continue;
                    }
                    if matches!(sub.kind(), "{" | "}" ) {
                        continue;
                    }
                    body.push(sub);
                }
                if child.kind() == "await_then_clause" {
                    explicit_then = Some((binding, body));
                } else {
                    explicit_catch = Some((binding, body));
                }
            }
            _ => top_nodes.push(child),
        }
    }

    let (pending_nodes, then_binding, then_nodes, catch_binding, catch_nodes) =
        if let Some(binding) = shorthand_then {
            let catch = explicit_catch.or_else(|| shorthand_catch.map(|b| (Some(b), top_nodes.clone())));
            (
                None,
                Some(binding),
                Some(top_nodes),
                catch.as_ref().and_then(|(b, _)| *b),
                catch.map(|(_, nodes)| nodes),
            )
        } else if let Some(binding) = shorthand_catch {
            (
                None,
                explicit_then.as_ref().and_then(|(b, _)| *b),
                explicit_then.map(|(_, nodes)| nodes),
                Some(binding),
                Some(top_nodes),
            )
        } else {
            (
                Some(top_nodes),
                explicit_then.as_ref().and_then(|(b, _)| *b),
                explicit_then.map(|(_, nodes)| nodes),
                explicit_catch.as_ref().and_then(|(b, _)| *b),
                explicit_catch.map(|(_, nodes)| nodes),
            )
        };

    if let Some(pending) = pending_nodes {
        builder.push_synthetic_line(&format!("{inner_pad}if (true) {{"));
        for child in &pending {
            walk_node(builder, *child, jui_source, line_index, indent + 2);
        }
        builder.push_synthetic_line(&format!("{inner_pad}}}"));
    }

    if let Some(then_body) = then_nodes {
        builder.push_synthetic_line(&format!("{inner_pad}if (true) {{"));
        if let Some(binding) = then_binding {
            let parts = vec![
                ShadowPart::Text(format!("{branch_pad}var ")),
                ShadowPart::Mapped {
                    start: binding.start_byte(),
                    end: binding.end_byte(),
                },
                ShadowPart::Text(format!(" = {await_var};")),
            ];
            builder.push_piecewise_line(jui_source, line_index, &parts);
        }
        for child in &then_body {
            walk_node(builder, *child, jui_source, line_index, indent + 2);
        }
        builder.push_synthetic_line(&format!("{inner_pad}}}"));
    }

    if let Some(catch_body) = catch_nodes {
        builder.push_synthetic_line(&format!("{inner_pad}if (true) {{"));
        match catch_binding {
            Some(binding) => {
                let parts = vec![
                    ShadowPart::Text(format!("{branch_pad}Throwable ")),
                    ShadowPart::Mapped {
                        start: binding.start_byte(),
                        end: binding.end_byte(),
                    },
                    ShadowPart::Text(" = null;".to_string()),
                ];
                builder.push_piecewise_line(jui_source, line_index, &parts);
            }
            None => {
                builder.push_synthetic_line(&format!("{branch_pad}Throwable __err{id} = null;"));
            }
        }
        for child in &catch_body {
            walk_node(builder, *child, jui_source, line_index, indent + 2);
        }
        builder.push_synthetic_line(&format!("{inner_pad}}}"));
    }

    builder.push_synthetic_line(&format!("{pad}}}"));
}

fn emit_key_block(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let pad = "    ".repeat(indent);
    let key_start = find_child_by_kind(node, "key_start");
    let expr_node = key_start.and_then(|s| s.child_by_field_name("expression"));
    let id = builder.next_id();

    if let Some(expr) = expr_node {
        let prefix = format!("{pad}{{ Object __k{id} = (");
        builder.push_mapped_expr(
            jui_source,
            line_index,
            expr.start_byte(),
            expr.end_byte(),
            &prefix,
            ");",
        );
    } else {
        builder.push_synthetic_line(&format!("{pad}{{ Object __k{id} = (null);"));
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if matches!(child.kind(), "key_start" | "key_end") {
            continue;
        }
        walk_node(builder, child, jui_source, line_index, indent + 1);
    }

    builder.push_synthetic_line(&format!("{pad}}}"));
}

fn emit_if_block(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let pad = "    ".repeat(indent);
    let if_start = find_child_by_kind(node, "if_start");
    let cond_node = if_start.and_then(|s| s.child_by_field_name("condition"));

    if let Some(cond) = cond_node {
        let prefix = format!("{pad}if (");
        builder.push_mapped_expr(
            jui_source,
            line_index,
            cond.start_byte(),
            cond.end_byte(),
            &prefix,
            ") {",
        );
    } else {
        builder.push_synthetic_line(&format!("{pad}if (true) {{"));
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "if_start" | "if_end" => {}
            "else_if_clause" => {
                if let Some(elif_cond) = child.child_by_field_name("condition") {
                    let prefix = format!("{pad}}} else if (");
                    builder.push_mapped_expr(
                        jui_source,
                        line_index,
                        elif_cond.start_byte(),
                        elif_cond.end_byte(),
                        &prefix,
                        ") {",
                    );
                } else {
                    builder.push_synthetic_line(&format!("{pad}}} else if (true) {{"));
                }
                let mut ec = child.walk();
                for grand in child.children(&mut ec) {
                    if grand.kind() == "raw_expression"
                        && child
                            .child_by_field_name("condition")
                            .map(|c| c.id() == grand.id())
                            .unwrap_or(false)
                    {
                        continue;
                    }
                    walk_node(builder, grand, jui_source, line_index, indent + 1);
                }
            }
            "else_clause" => {
                builder.push_synthetic_line(&format!("{pad}}} else {{"));
                let mut ec = child.walk();
                for grand in child.children(&mut ec) {
                    walk_node(builder, grand, jui_source, line_index, indent + 1);
                }
            }
            _ => {
                walk_node(builder, child, jui_source, line_index, indent + 1);
            }
        }
    }

    builder.push_synthetic_line(&format!("{pad}}}"));
}

fn shadow_box_type(ty: &str) -> String {
    match ty.trim() {
        "int" => "Integer".to_string(),
        "boolean" => "Boolean".to_string(),
        "double" => "Double".to_string(),
        "float" => "Float".to_string(),
        "long" => "Long".to_string(),
        "char" => "Character".to_string(),
        "byte" => "Byte".to_string(),
        "short" => "Short".to_string(),
        other => other.to_string(),
    }
}

fn default_value_for_type(ty: &str) -> &'static str {
    match ty.trim() {
        "boolean" => "false",
        "char" => "'a'",
        "byte" | "short" | "int" | "long" | "float" | "double" => "0",
        _ => "null",
    }
}

fn node_text<'a>(node: Node<'_>, jui_source: &'a str) -> &'a str {
    &jui_source[node.byte_range()]
}

fn is_component_element_parent(node: Node<'_>, jui_source: &str) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.kind() != "element" {
        return false;
    }
    let Some(start_tag) = find_child_by_kind(parent, "start_tag") else {
        return false;
    };
    start_tag
        .child_by_field_name("name")
        .map(|n| {
            let tag = node_text(n, jui_source).trim();
            tag == "jui:boundary" || tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        })
        .unwrap_or(false)
}

fn emit_snippet_block(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let Some(start_node) = find_child_by_kind(node, "snippet_start") else {
        return;
    };
    let outer_pad = "    ".repeat(indent);
    let wrap_scope = is_component_element_parent(node, jui_source);
    let scope_indent = if wrap_scope { indent + 1 } else { indent };
    if wrap_scope {
        builder.push_synthetic_line(&format!("{outer_pad}{{"));
    }
    let pad = "    ".repeat(scope_indent);
    let inner_pad = "    ".repeat(scope_indent + 1);
    let name_node = start_node.child_by_field_name("name");
    let snippet_name = name_node
        .map(|n| node_text(n, jui_source).trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("__snippet");

    let mut params: Vec<(Node<'_>, Node<'_>, String)> = Vec::new();
    let mut c = start_node.walk();
    for child in start_node.children(&mut c) {
        if child.kind() != "snippet_param" {
            continue;
        }
        let Some(type_node) = child.child_by_field_name("type") else {
            continue;
        };
        let Some(param_name_node) = child.child_by_field_name("name") else {
            continue;
        };
        let type_text = node_text(type_node, jui_source)
            .replace('\n', " ")
            .trim()
            .to_string();
        params.push((type_node, param_name_node, type_text));
    }

    let snippet_type = if params.is_empty() {
        "Snippet0".to_string()
    } else {
        let args: Vec<String> = params
            .iter()
            .map(|(_, _, ty)| shadow_box_type(ty))
            .collect();
        format!("Snippet{}<{}>", params.len(), args.join(", "))
    };

    // Implicit child snippets inside `<Comp>` become props rather than colliding local vars.
    if !wrap_scope {
        let decl_prefix = format!("{pad}{snippet_type} ");
        let decl_suffix = " = null;".to_string();
        let mut parts = vec![ShadowPart::Text(decl_prefix)];
        if let Some(nn) = name_node {
            parts.push(ShadowPart::Mapped {
                start: nn.start_byte(),
                end: nn.end_byte(),
            });
        } else {
            parts.push(ShadowPart::Text(snippet_name.to_string()));
        }
        parts.push(ShadowPart::Text(decl_suffix));
        builder.push_piecewise_line(jui_source, line_index, &parts);
    }

    builder.push_synthetic_line(&format!("{pad}{{"));

    for (type_node, param_name_node, type_text) in &params {
        let init = default_value_for_type(type_text);
        let type_slice = node_text(*type_node, jui_source);
        let name_slice = node_text(*param_name_node, jui_source);
        if type_slice.contains('\n') || name_slice.contains('\n') {
            let clean_name = name_slice.replace('\n', " ");
            builder.push_synthetic_line(&format!(
                "{inner_pad}{type_text} {} = {init};",
                clean_name.trim()
            ));
        } else {
            let parts = vec![
                ShadowPart::Text(inner_pad.clone()),
                ShadowPart::Mapped {
                    start: type_node.start_byte(),
                    end: type_node.end_byte(),
                },
                ShadowPart::Text(" ".to_string()),
                ShadowPart::Mapped {
                    start: param_name_node.start_byte(),
                    end: param_name_node.end_byte(),
                },
                ShadowPart::Text(format!(" = {init};")),
            ];
            builder.push_piecewise_line(jui_source, line_index, &parts);
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if matches!(child.kind(), "snippet_start" | "snippet_end") {
            continue;
        }
        walk_node(builder, child, jui_source, line_index, scope_indent + 1);
    }

    builder.push_synthetic_line(&format!("{pad}}}"));
    if wrap_scope {
        builder.push_synthetic_line(&format!("{outer_pad}}}"));
    }
}

fn emit_render_tag(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let pad = "    ".repeat(indent);
    let inner_pad = "    ".repeat(indent + 1);
    let Some(callee_node) = node.child_by_field_name("callee") else {
        return;
    };
    let mut optional = false;
    let mut arg_nodes: Vec<Node<'_>> = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "optional_chain" => optional = true,
            "raw_expression" if child.id() != callee_node.id() => arg_nodes.push(child),
            _ => {}
        }
    }

    let id = builder.next_id();
    let rvar = format!("__render_{id}");
    let callee_slice = node_text(callee_node, jui_source);
    if optional {
        if callee_slice.contains('\n') {
            builder.push_mapped_expr(
                jui_source,
                line_index,
                callee_node.start_byte(),
                callee_node.end_byte(),
                &format!("{pad}var {rvar} = ("),
                ");",
            );
        } else {
            let parts = vec![
                ShadowPart::Text(format!("{pad}var {rvar} = (")),
                ShadowPart::Mapped {
                    start: callee_node.start_byte(),
                    end: callee_node.end_byte(),
                },
                ShadowPart::Text(");".to_string()),
            ];
            builder.push_piecewise_line(jui_source, line_index, &parts);
        }
        builder.push_synthetic_line(&format!("{pad}if ({rvar} != null) {{"));
    }

    let call_pad = if optional { inner_pad } else { pad.clone() };
    let call_suffix = if arg_nodes.is_empty() {
        ".mount(null, null);".to_string()
    } else {
        ".mount(null, null,".to_string()
    };
    if optional {
        builder.push_synthetic_line(&format!("{call_pad}{rvar}{call_suffix}"));
    } else {
        builder.push_mapped_expr(
            jui_source,
            line_index,
            callee_node.start_byte(),
            callee_node.end_byte(),
            &format!("{call_pad}("),
            &format!("){call_suffix}"),
        );
    }
    if !arg_nodes.is_empty() {
        let arg_pad = format!("{call_pad}    ");
        let last_idx = arg_nodes.len() - 1;
        for (idx, arg) in arg_nodes.iter().enumerate() {
            let suffix = if idx == last_idx { "));" } else { ")," };
            builder.push_mapped_expr(
                jui_source,
                line_index,
                arg.start_byte(),
                arg.end_byte(),
                &format!("{arg_pad}() -> ("),
                suffix,
            );
        }
    }

    if optional {
        builder.push_synthetic_line(&format!("{pad}}}"));
    }
}

fn emit_const_tag(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let pad = "    ".repeat(indent);
    let type_node = node.child_by_field_name("type");
    let name_node = node.child_by_field_name("name");
    let expr_node = node.child_by_field_name("expr");
    let (Some(type_node), Some(name_node), Some(expr_node)) = (type_node, name_node, expr_node)
    else {
        return;
    };
    let type_text = node_text(type_node, jui_source)
        .replace('\n', " ")
        .trim()
        .to_string();
    let name_text = node_text(name_node, jui_source)
        .replace('\n', " ")
        .trim()
        .to_string();
    let expr_slice = node_text(expr_node, jui_source);
    if !expr_slice.contains('\n')
        && !node_text(type_node, jui_source).contains('\n')
        && !node_text(name_node, jui_source).contains('\n')
    {
        let parts = vec![
            ShadowPart::Text(format!("{pad}final ")),
            ShadowPart::Mapped {
                start: type_node.start_byte(),
                end: type_node.end_byte(),
            },
            ShadowPart::Text(" ".to_string()),
            ShadowPart::Mapped {
                start: name_node.start_byte(),
                end: name_node.end_byte(),
            },
            ShadowPart::Text(" = (".to_string()),
            ShadowPart::Mapped {
                start: expr_node.start_byte(),
                end: expr_node.end_byte(),
            },
            ShadowPart::Text(");".to_string()),
        ];
        builder.push_piecewise_line(jui_source, line_index, &parts);
    } else {
        let prefix = format!("{pad}final {type_text} {name_text} = (");
        builder.push_mapped_expr(
            jui_source,
            line_index,
            expr_node.start_byte(),
            expr_node.end_byte(),
            &prefix,
            ");",
        );
    }
}

fn emit_attribute_expr(
    builder: &mut ShadowBuilder,
    node: Node<'_>,
    jui_source: &str,
    line_index: &LineIndex,
    indent: usize,
) {
    let name_node = node.child_by_field_name("name");
    let attr_name = name_node
        .and_then(|n| n.utf8_text(jui_source.as_bytes()).ok())
        .unwrap_or("");
    let pad = "    ".repeat(indent);
    let val_node = node.child_by_field_name("value");

    if let Some(bind_name) = attr_name.strip_prefix("bind:") {
        let id = builder.next_id();
        let is_html_tag = node
            .parent()
            .and_then(|tag| tag.child_by_field_name("name"))
            .and_then(|n| n.utf8_text(jui_source.as_bytes()).ok())
            .map(|t| !t.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
            .unwrap_or(false);
        let expected_type = if is_html_tag {
            match bind_name.to_ascii_lowercase().as_str() {
                "checked" => Some("boolean"),
                "this" => Some("dev.jui.dom.Element"),
                _ => None,
            }
        } else {
            None
        };
        match val_node {
            Some(v) if v.kind() == "expression" => {
                if let Some(raw_expr) = find_child_by_kind(v, "raw_expression") {
                    emit_bind_target(
                        builder,
                        jui_source,
                        line_index,
                        raw_expr.start_byte(),
                        raw_expr.end_byte(),
                        &pad,
                        id,
                        expected_type,
                    );
                }
            }
            None if !bind_name.is_empty() => {
                if let Some(nn) = name_node {
                    let start = nn.start_byte() + "bind:".len();
                    let end = nn.end_byte();
                    emit_bind_target(
                        builder,
                        jui_source,
                        line_index,
                        start,
                        end,
                        &pad,
                        id,
                        expected_type,
                    );
                }
            }
            _ => {}
        }
        return;
    }

    if let Some(cond_name) = attr_name.strip_prefix("class:") {
        match val_node {
            Some(v) if v.kind() == "expression" => {
                if let Some(raw_expr) = find_child_by_kind(v, "raw_expression") {
                    let id = builder.next_id();
                    let prefix = format!("{pad}boolean __c{id} = (");
                    builder.push_mapped_expr(
                        jui_source,
                        line_index,
                        raw_expr.start_byte(),
                        raw_expr.end_byte(),
                        &prefix,
                        ");",
                    );
                }
            }
            None if !cond_name.is_empty() => {
                if let Some(nn) = name_node {
                    let id = builder.next_id();
                    let start = nn.start_byte() + "class:".len();
                    let end = nn.end_byte();
                    let prefix = format!("{pad}boolean __c{id} = (");
                    builder.push_mapped_expr(
                        jui_source,
                        line_index,
                        start,
                        end,
                        &prefix,
                        ");",
                    );
                }
            }
            _ => {}
        }
        return;
    }

    if let Some(prop_name) = attr_name.strip_prefix("style:") {
        match val_node {
            Some(v) if v.kind() == "expression" => {
                if let Some(raw_expr) = find_child_by_kind(v, "raw_expression") {
                    let id = builder.next_id();
                    let prefix = format!("{pad}Object __s{id} = (");
                    builder.push_mapped_expr(
                        jui_source,
                        line_index,
                        raw_expr.start_byte(),
                        raw_expr.end_byte(),
                        &prefix,
                        ");",
                    );
                }
            }
            None if !prop_name.is_empty() => {
                if let Some(nn) = name_node {
                    let id = builder.next_id();
                    let start = nn.start_byte() + "style:".len();
                    let end = nn.end_byte();
                    let prefix = format!("{pad}Object __s{id} = (");
                    builder.push_mapped_expr(
                        jui_source,
                        line_index,
                        start,
                        end,
                        &prefix,
                        ");",
                    );
                }
            }
            _ => {}
        }
        return;
    }

    let Some(val_node) = val_node else {
        return;
    };
    if val_node.kind() != "expression" {
        return;
    }
    let Some(raw_expr) = find_child_by_kind(val_node, "raw_expression") else {
        return;
    };

    let expr_text = raw_expr.utf8_text(jui_source.as_bytes()).unwrap_or("");

    let id = builder.next_id();

    let (prefix, suffix) = match attr_name {
        "onerror" => (
            format!("{pad}dev.jui.signal.ErrorHandler __h{id} = "),
            ";",
        ),
        "oninput" | "onchange" => (
            format!("{pad}java.util.function.Consumer<InputEvent> __h{id} = "),
            ";",
        ),
        "onkeydown" | "onkeyup" => (
            format!("{pad}java.util.function.Consumer<KeyEvent> __h{id} = "),
            ";",
        ),
        "onclick" | "onfocus" | "onblur" | "onmouseenter" | "onmouseleave" | "onmousedown"
        | "onmouseup" => {
            if expr_text.contains("->") || expr_text.contains("::") || expr_text.contains('.') {
                (format!("{pad}Runnable __h{id} = "), ";")
            } else {
                (format!("{pad}Object __v{id} = ("), ");")
            }
        }
        _ if expr_text.trim_start().starts_with("()") && expr_text.contains("->") => {
            (format!("{pad}Runnable __h{id} = "), ";")
        }
        _ => (format!("{pad}Object __v{id} = ("), ");"),
    };

    builder.push_mapped_expr(
        jui_source,
        line_index,
        raw_expr.start_byte(),
        raw_expr.end_byte(),
        &prefix,
        suffix,
    );
}

fn emit_bind_target(
    builder: &mut ShadowBuilder,
    jui_source: &str,
    line_index: &LineIndex,
    start_byte: usize,
    end_byte: usize,
    pad: &str,
    id: usize,
    expected_type: Option<&str>,
) {
    let decl_type = expected_type.unwrap_or("var");
    let prefix = format!("{pad}{decl_type} __b{id} = (");
    builder.push_mapped_expr(
        jui_source,
        line_index,
        start_byte,
        end_byte,
        &prefix,
        ");",
    );
    let target_text = jui_source[start_byte..end_byte]
        .replace('\n', " ")
        .trim()
        .to_string();
    builder.push_synthetic_line(&format!("{pad}{target_text} = __b{id};"));
}

fn find_child_by_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == kind {
            return Some(child);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn char_at(text: &str, line: u32, col: u32) -> Option<char> {
        let line_str = text.lines().nth(line as usize)?;
        let mut u16_pos = 0u32;
        for ch in line_str.chars() {
            if u16_pos == col {
                return Some(ch);
            }
            u16_pos += ch.len_utf16() as u32;
        }
        None
    }

    fn slice_at(text: &str, line: u32, col: u32, len: usize) -> String {
        let Some(line_str) = text.lines().nth(line as usize) else {
            return String::new();
        };
        line_str
            .chars()
            .skip(col as usize)
            .take(len)
            .collect()
    }

    #[test]
    fn maps_script_lines_and_package_imports() {
        let src = r#"<script>
    package demo.app;
    import java.util.List;

    String draft = $state("");
    void clear() {
        draft = "";
    }
</script>
<div>{draft}</div>
"#;
        let doc = build_shadow_java("App", src);
        assert_eq!(doc.package_name.as_deref(), Some("demo.app"));
        assert!(doc.java_source.contains("package demo.app;"));
        assert!(doc.java_source.contains("import java.util.List;"));
        assert!(doc.java_source.contains("import dev.jui.dom.InputEvent;"));
        assert!(doc.java_source.contains("public class App implements Component {"));

        // Line 4 in src: `    String draft = $state("");` -> `draft` starts at col 11
        let (sl, sc) = doc.jui_to_shadow(4, 11).expect("draft should map");
        assert_eq!(slice_at(&doc.java_source, sl, sc, 5), "draft");
        assert_eq!(doc.shadow_to_jui(sl, sc), Some((4, 11)));

        // Line 6 in src: `        draft = "";` -> `draft` starts at col 8
        let (sl2, sc2) = doc.jui_to_shadow(6, 8).expect("body line should map");
        assert_eq!(slice_at(&doc.java_source, sl2, sc2, 5), "draft");
        assert_eq!(doc.shadow_to_jui(sl2, sc2), Some((6, 8)));
    }

    #[test]
    fn maps_multiline_and_singleline_effect_blocks() {
        let src = r#"<script>
    int count = $state(0);
    $effect(() -> {
        System.out.println(count);
    });
    $effect(() -> System.out.println(count));
</script>
<div>{count}</div>
"#;
        let doc = build_shadow_java("Counter", src);
        // Opening `$effect` line (line 2) should be prefixed with `{ `
        let (sl_open, sc_open) = doc.jui_to_shadow(2, 4).expect("effect open should map");
        assert_eq!(slice_at(&doc.java_source, sl_open, sc_open, 7), "$effect");
        assert_eq!(doc.shadow_to_jui(sl_open, sc_open), Some((2, 4)));
        let open_line = doc.java_source.lines().nth(sl_open as usize).unwrap();
        assert!(open_line.starts_with("{ "));

        // Inside `$effect` body (line 3): `count` at col 27
        let (sl_body, sc_body) = doc.jui_to_shadow(3, 27).expect("effect body should map");
        assert_eq!(slice_at(&doc.java_source, sl_body, sc_body, 5), "count");
        assert_eq!(doc.shadow_to_jui(sl_body, sc_body), Some((3, 27)));

        // Closing `$effect` line (line 4) should end with ` }`
        let (sl_close, _) = doc.jui_to_shadow(4, 4).expect("effect close should map");
        let close_line = doc.java_source.lines().nth(sl_close as usize).unwrap();
        assert!(close_line.ends_with(" }"));

        // Single-line `$effect` (line 5) should have both `{ ` and ` }`
        let (sl_single, sc_single) = doc.jui_to_shadow(5, 4).expect("single effect should map");
        assert_eq!(slice_at(&doc.java_source, sl_single, sc_single, 7), "$effect");
        let single_line = doc.java_source.lines().nth(sl_single as usize).unwrap();
        assert!(single_line.starts_with("{ ") && single_line.ends_with(" }"));
    }

    #[test]
    fn maps_each_body_and_oninput_event_inference() {
        let src = r#"<script>
    import java.util.List;
    String draft = $state("");
    List<String> items = $state(List.of("a", "b"));
</script>
<div>
    <input value={draft} oninput={(e) -> draft = e.value()} />
    {#each items as item, i (item)}
        <span>{item.toUpperCase()}</span>
    {/each}
</div>
"#;
        let doc = build_shadow_java("Todo", src);
        assert!(doc
            .java_source
            .contains("java.util.function.Consumer<InputEvent> __h"));
        assert!(doc.java_source.contains("for (var item : (items)) {"));
        assert!(doc.java_source.contains("int i = 0;"));

        // Line 6: `    <input value={draft} oninput={(e) -> draft = e.value()} />`
        let line6 = src.lines().nth(6).unwrap();
        let e_val_col = line6.find("e.value()").unwrap() as u32;
        let (sl, sc) = doc
            .jui_to_shadow(6, e_val_col)
            .expect("oninput expr should map");
        assert_eq!(slice_at(&doc.java_source, sl, sc, 9), "e.value()");
        assert_eq!(doc.shadow_to_jui(sl, sc), Some((6, e_val_col)));

        // Line 8: `        <span>{item.toUpperCase()}</span>`
        let line8 = src.lines().nth(8).unwrap();
        let item_col = line8.find("item.toUpperCase()").unwrap() as u32;
        let (sl8, sc8) = doc
            .jui_to_shadow(8, item_col)
            .expect("each body expr should map");
        assert_eq!(
            slice_at(&doc.java_source, sl8, sc8, 18),
            "item.toUpperCase()"
        );
        assert_eq!(doc.shadow_to_jui(sl8, sc8), Some((8, item_col)));
        assert_eq!(char_at(&doc.java_source, sl8, sc8), Some('i'));
    }

    #[test]
    fn maps_effect_pre_and_root_aliases_without_errors() {
        let src = r#"<script>
    int count = $state(0);
    $effect.pre(() -> {
        System.out.println(count);
    });
    $effect.root(() -> {
        $effect(() -> System.out.println(count));
    });
    void helper() {
        $effect.pre(() -> System.out.println(count));
    }
</script>
<div>{count}</div>
"#;
        let doc = build_shadow_java("Phases", src);

        // Shadow stubs exist for all effect rune variants.
        assert!(doc.java_source.contains("$effect_pre(Runnable fn)"));
        assert!(doc.java_source.contains("$effect_root(Runnable fn)"));
        assert!(doc.java_source.contains("$effect_root(java.util.function.Consumer<Runnable> fn)"));
        assert!(doc.java_source.contains("$effect(java.util.function.Supplier<Runnable> fn)"));

        // Raw dotted runes are rewritten to same-length stub method names.
        assert!(!doc.java_source.contains("$effect.pre"));
        assert!(!doc.java_source.contains("$effect.root"));

        // Mapping remains 1:1 including the `{ ` initializer prefix for top-level runes.
        let (sl_pre, sc_pre) = doc.jui_to_shadow(2, 4).expect("pre rune should map");
        assert_eq!(slice_at(&doc.java_source, sl_pre, sc_pre, 11), "$effect_pre");
        assert_eq!(doc.shadow_to_jui(sl_pre, sc_pre), Some((2, 4)));
        let pre_line = doc.java_source.lines().nth(sl_pre as usize).unwrap();
        assert!(pre_line.starts_with("{ "));
        let (sl_pre_close, _) = doc.jui_to_shadow(4, 4).expect("pre rune close should map");
        let pre_close_line = doc.java_source.lines().nth(sl_pre_close as usize).unwrap();
        assert!(pre_close_line.ends_with(" }"));

        let (sl_root, sc_root) = doc.jui_to_shadow(5, 4).expect("root rune should map");
        assert_eq!(slice_at(&doc.java_source, sl_root, sc_root, 12), "$effect_root");
        assert_eq!(doc.shadow_to_jui(sl_root, sc_root), Some((5, 4)));
        let root_line = doc.java_source.lines().nth(sl_root as usize).unwrap();
        assert!(root_line.starts_with("{ "));
        let (sl_root_close, _) = doc.jui_to_shadow(7, 4).expect("root rune close should map");
        let root_close_line = doc.java_source.lines().nth(sl_root_close as usize).unwrap();
        assert!(root_close_line.ends_with(" }"));

        // Nested method rune alias also maps cleanly.
        let (sl_nested, sc_nested) = doc.jui_to_shadow(9, 8).expect("nested pre rune should map");
        assert_eq!(slice_at(&doc.java_source, sl_nested, sc_nested, 11), "$effect_pre");
        assert_eq!(doc.shadow_to_jui(sl_nested, sc_nested), Some((9, 8)));
    }

    #[test]
    fn maps_top_level_lifecycle_context_and_reactive_collections() {
        let src = r#"<script>
    package demo;
    ContextKey<String> theme = Context.create("theme");
    ReactiveList<String> items = $state(new ReactiveList<>());
    onMount(() -> {
        Context.set(theme, "dark");
    });
    onDestroy(() -> {
        System.out.println("bye");
    });
</script>
<div>{items.size()}</div>
"#;
        let doc = build_shadow_java("LifecycleContext", src);

        assert!(doc.java_source.contains("import dev.jui.context.Context;"));
        assert!(doc.java_source.contains("import dev.jui.context.ContextKey;"));
        assert!(doc.java_source.contains("import dev.jui.signal.ReactiveList;"));
        assert!(doc.java_source.contains("import static dev.jui.component.Lifecycle.onMount;"));
        assert!(doc.java_source.contains("import static dev.jui.component.Lifecycle.onDestroy;"));

        // Top-level lifecycle statements are wrapped in instance initializer blocks like `$effect`.
        let (sl_mount, sc_mount) = doc.jui_to_shadow(4, 4).expect("onMount line should map");
        assert_eq!(slice_at(&doc.java_source, sl_mount, sc_mount, 8), "onMount(");
        assert_eq!(doc.shadow_to_jui(sl_mount, sc_mount), Some((4, 4)));
        let mount_line = doc.java_source.lines().nth(sl_mount as usize).unwrap();
        assert!(mount_line.starts_with("{ ") && mount_line.contains("onMount("), "mount line: {mount_line}");

        let (sl_context, sc_context) = doc.jui_to_shadow(5, 8).expect("Context.set line should map");
        assert_eq!(slice_at(&doc.java_source, sl_context, sc_context, 11), "Context.set");
        assert_eq!(doc.shadow_to_jui(sl_context, sc_context), Some((5, 8)));

        let (sl_mount_close, _) = doc.jui_to_shadow(6, 4).expect("onMount close line should map");
        let mount_close = doc.java_source.lines().nth(sl_mount_close as usize).unwrap();
        assert!(mount_close.ends_with(" }"));

        let (sl_destroy, sc_destroy) = doc.jui_to_shadow(7, 4).expect("onDestroy line should map");
        assert_eq!(slice_at(&doc.java_source, sl_destroy, sc_destroy, 10), "onDestroy(");
        let destroy_line = doc.java_source.lines().nth(sl_destroy as usize).unwrap();
        assert!(destroy_line.starts_with("{ ") && destroy_line.contains("onDestroy("), "destroy line: {destroy_line}");
    }

    #[test]
    fn projects_class_style_directives_key_and_each_else() {
        let src = r##"<script>
    package demo;
    boolean active = $state(false);
    boolean hovered = $state(false);
    String color = $state("#fff");
    java.util.List<String> items = $state(java.util.List.of());
</script>
<div class:active={active} class:hovered style:color={color} style:opacity>
    {#key active}
        <span>{active}</span>
    {/key}
    {#each items as item}
        <span>{item}</span>
    {:else}
        <em>{color}</em>
    {/each}
</div>
"##;
        let doc = build_shadow_java("Directives", src);
        let java = &doc.java_source;

        assert!(java.contains("boolean __c"), "missing class directive projection:\n{java}");
        assert!(java.contains("= (active);"), "missing class:active expr:\n{java}");
        assert!(java.contains("Object __s"), "missing style directive projection:\n{java}");
        assert!(java.contains("= (color);"), "missing style:color expr:\n{java}");
        assert!(java.contains("= (opacity);"), "missing style shorthand projection:\n{java}");
        assert!(java.contains("Object __k"), "missing key block projection:\n{java}");
        assert!(java.contains("if (true) {"), "missing each else block projection:\n{java}");

        // Shorthand `class:hovered` maps the identifier suffix into the shadow Java expression.
        let hovered_line = src
            .lines()
            .position(|l| l.contains("class:hovered"))
            .unwrap() as u32;
        let hovered_col = src
            .lines()
            .nth(hovered_line as usize)
            .unwrap()
            .find("hovered")
            .unwrap() as u32;
        let (sl, sc) = doc
            .jui_to_shadow(hovered_line, hovered_col)
            .expect("shorthand class:hovered should map");
        assert_eq!(slice_at(&doc.java_source, sl, sc, 7), "hovered");
        assert_eq!(doc.shadow_to_jui(sl, sc), Some((hovered_line, hovered_col)));

        // `{#key active}` expression maps 1:1.
        let key_line = src
            .lines()
            .position(|l| l.contains("{#key active}"))
            .unwrap() as u32;
        let key_col = src
            .lines()
            .nth(key_line as usize)
            .unwrap()
            .find("{#key active}")
            .unwrap() as u32
            + "{#key ".len() as u32;
        let (ksl, ksc) = doc.jui_to_shadow(key_line, key_col).expect("key expr should map");
        assert_eq!(slice_at(&doc.java_source, ksl, ksc, 6), "active");
        assert_eq!(doc.shadow_to_jui(ksl, ksc), Some((key_line, key_col)));

        // `{#each} ... {:else}` body interpolation maps 1:1 inside `__jui_template__`.
        let else_line = src
            .lines()
            .position(|l| l.contains("<em>{color}</em>"))
            .unwrap() as u32;
        let else_col = src
            .lines()
            .nth(else_line as usize)
            .unwrap()
            .find("color")
            .unwrap() as u32;
        let (esl, esc) = doc
            .jui_to_shadow(else_line, else_col)
            .expect("each else expression should map");
        assert_eq!(slice_at(&doc.java_source, esl, esc, 5), "color");
        assert_eq!(doc.shadow_to_jui(esl, esc), Some((else_line, else_col)));
    }

    #[test]
    fn resilient_when_mid_typing_dot_completion() {
        let src = r#"<script>
    String draft = $state("");
    void test() {
        draft.
    }
</script>
<div>{draft}</div>
"#;
        let doc = build_shadow_java("DraftTest", src);
        // Line 3: `        draft.` -> cursor right after `.` at col 14
        let (sl, sc) = doc
            .jui_to_shadow(3, 14)
            .expect("cursor right after dot should map");
        assert_eq!(doc.shadow_to_jui(sl, sc), Some((3, 14)));
        let shadow_line = doc.java_source.lines().nth(sl as usize).unwrap();
        assert_eq!(shadow_line, "        draft.");
    }
    #[test]
    fn projects_snippets_render_tags_and_const_with_spans() {
        let src = r#"<script>
    package demo;
    import java.util.List;
    List<Task> items = $state(List.of());
    Snippet2<Task, Integer> row = $prop();
    Snippet0 header = $prop(null);
</script>
{#snippet row(Task item, int i)}
    {@const var label = item.title().toUpperCase()}
    <span class="label">{label}</span>
    <span class="idx">{i}</span>
{/snippet}
<div>
    {@render header?.()}
    {#each items as item, i (item.id())}
        {@render row(item, i)}
    {/each}
</div>
<Card>
    {#snippet header()}
        <h2>Header</h2>
    {/snippet}
    <p>Body</p>
</Card>
"#;
        let doc = build_shadow_java("SnippetShadow", src);
        let java = &doc.java_source;

        assert!(java.contains("import dev.jui.component.Snippet0;"), "{java}");
        assert!(java.contains("import dev.jui.component.Snippet2;"), "{java}");
        assert!(java.contains("Snippet2<Task, Integer> row = null;"), "{java}");
        assert!(java.contains("Task item = null;"), "{java}");
        assert!(java.contains("int i = 0;"), "{java}");
        assert!(java.contains("final var label = (item.title().toUpperCase());"), "{java}");
        assert!(java.contains("var __render_2 = (header);"), "{java}");
        assert!(java.contains("if (__render_2 != null) {"), "{java}");
        assert!(java.contains("__render_2.mount(null, null);"), "{java}");
        assert!(java.contains("(row).mount(null, null,"), "{java}");
        assert!(java.contains("() -> (item)"), "{java}");
        assert!(java.contains("() -> (i));"), "{java}");

        // Parameter type and name spans map 1:1 into shadow param declarations.
        let param_line = src.lines().position(|l| l.contains("{#snippet row(Task item, int i)}")).unwrap() as u32;
        let type_col = src.lines().nth(param_line as usize).unwrap().find("Task").unwrap() as u32;
        let (sl, sc) = doc.jui_to_shadow(param_line, type_col).expect("param type maps");
        assert_eq!(slice_at(&doc.java_source, sl, sc, 4), "Task");
        let name_col = src.lines().nth(param_line as usize).unwrap().find("item").unwrap() as u32;
        let (sl2, sc2) = doc.jui_to_shadow(param_line, name_col).expect("param name maps");
        assert_eq!(slice_at(&doc.java_source, sl2, sc2, 4), "item");

        // Body and const expression mapping (`item.title()` inside snippet body).
        let body_line = src.lines().position(|l| l.contains("item.title().toUpperCase()")).unwrap() as u32;
        let body_col = src.lines().nth(body_line as usize).unwrap().find("item.title()").unwrap() as u32;
        let (bsl, bsc) = doc.jui_to_shadow(body_line, body_col).expect("snippet body expr maps");
        assert_eq!(slice_at(&doc.java_source, bsl, bsc, "item.title()".len()), "item.title()");

        // Render tag callee & args map into valid Java call.
        let render_line = src.lines().position(|l| l.contains("{@render row(item, i)}")).unwrap() as u32;
        let line_text = src.lines().nth(render_line as usize).unwrap();
        let callee_col = line_text.find("row(").unwrap() as u32;
        let (rsl, rsc) = doc.jui_to_shadow(render_line, callee_col).expect("render callee maps");
        assert_eq!(slice_at(&doc.java_source, rsl, rsc, 3), "row");
        let arg_col = line_text.find("item,").unwrap() as u32;
        let (asl, asc) = doc.jui_to_shadow(render_line, arg_col).expect("render arg maps");
        assert_eq!(slice_at(&doc.java_source, asl, asc, 4), "item");
    }

    #[test]
    fn maps_focus_blur_and_keyup_event_handler_attrs() {
        let src = r#"<script>
    int x = 0;
</script>
<div>
    <button onfocus={() -> x++} onblur={() -> x--}>Go</button>
    <input onkeyup={(e) -> x++} />
</div>
"#;
        let doc = build_shadow_java("Events", src);
        assert!(doc.java_source.contains("Runnable __h"));
        assert!(doc.java_source.contains("java.util.function.Consumer<KeyEvent> __h"));
    }

    #[test]
    fn maps_change_and_mouse_event_handler_attrs() {
        let src = r#"<script>
    boolean checked = $state(false);
    int hovers = $state(0);
</script>
<div>
    <input type="checkbox" checked={checked} onchange={(e) -> checked = e.value().equals("true")} />
    <button onmouseenter={() -> hovers++} onmouseleave={() -> hovers--} onmousedown={() -> hovers++} onmouseup={() -> hovers--}>Hover</button>
</div>
"#;
        let doc = build_shadow_java("Events", src);
        assert!(doc
            .java_source
            .contains("java.util.function.Consumer<InputEvent> __h"));
        assert!(doc.java_source.contains("Runnable __h"));
    }


    #[test]
    fn projects_bindable_stubs_and_bind_directives_as_typed_assignments() {
        let src = r#"<script>
    int qty = $bindable(0);
    String draft = $state("");
    String value = $state("v");
    Element el = $state(null);
</script>
<div>
    <MyInput bind:value={draft} />
    <input bind:value={qty} />
    <input bind:value />
    <input type="checkbox" bind:checked={qty} />
    <div bind:this={el}></div>
</div>
"#;
        let doc = build_shadow_java("BindShadow", src);
        assert!(doc
            .java_source
            .contains("import dev.jui.signal.Binding;"));
        assert!(doc
            .java_source
            .contains("private static <T> T $bindable() { return null; }"));
        assert!(doc
            .java_source
            .contains("private static <T> T $bindable(T defaultValue) { return defaultValue; }"));
        // Every bind target is projected as a type-checked read and assignment.
        assert!(doc.java_source.contains("var __b"), "missing bind read projection:\n{}", doc.java_source);
        assert!(doc.java_source.contains("draft = __b"), "missing draft assignment projection:\n{}", doc.java_source);
        assert!(doc.java_source.contains("qty = __b"), "missing qty assignment projection:\n{}", doc.java_source);
        assert!(doc.java_source.contains("el = __b"), "missing el assignment projection:\n{}", doc.java_source);
        assert!(doc.java_source.contains("value = __b"), "missing shorthand bind:value assignment projection:\n{}", doc.java_source);

        // Target expression coordinates map back to the .jui file.
        let bind_line = src
            .lines()
            .position(|l| l.contains("bind:value={draft}"))
            .unwrap() as u32;
        let bind_col = src
            .lines()
            .nth(bind_line as usize)
            .unwrap()
            .find("draft")
            .unwrap() as u32;
        let (sl, sc) = doc
            .jui_to_shadow(bind_line, bind_col)
            .expect("bind target should map into shadow Java");
        assert_eq!(slice_at(&doc.java_source, sl, sc, 5), "draft");
        assert_eq!(doc.shadow_to_jui(sl, sc), Some((bind_line, bind_col)));
    }

    #[test]
    fn projects_await_blocks_with_inferred_then_and_catch_types() {
        let src = r#"<script>
    package demo;
    import java.util.concurrent.CompletableFuture;
    CompletableFuture<Task> future = $state(CompletableFuture.completedFuture(null));
</script>
{#await future}
    <p>Loading...</p>
{:then value}
    <span>{value.title()}</span>
{:catch err}
    <span>{err.getMessage()}</span>
{/await}
"#;
        let doc = build_shadow_java("AwaitShadow", src);
        let java = &doc.java_source;
        assert!(java.contains("import dev.jui.signal.Resource;"), "{java}");
        assert!(java.contains("private static <T> T __jui_unwrapFuture("), "{java}");
        assert!(java.contains("var __await"), "missing await var projection:\n{java}");
        assert!(java.contains("__jui_unwrapFuture(future);"), "{java}");
        assert!(java.contains("var value = __await"), "missing inferred then binding:\n{java}");
        assert!(java.contains("Throwable err = null;"), "missing catch binding:\n{java}");

        let expr_line = src
            .lines()
            .position(|l| l.contains("value.title()"))
            .unwrap() as u32;
        let expr_col = src
            .lines()
            .nth(expr_line as usize)
            .unwrap()
            .find("value.title()")
            .unwrap() as u32;
        let (sl, sc) = doc
            .jui_to_shadow(expr_line, expr_col)
            .expect("then body expression maps");
        assert_eq!(slice_at(&java, sl, sc, "value.title()".len()), "value.title()");
        assert_eq!(doc.shadow_to_jui(sl, sc), Some((expr_line, expr_col)));

        let catch_line = src
            .lines()
            .position(|l| l.contains("err.getMessage()"))
            .unwrap() as u32;
        let catch_col = src
            .lines()
            .nth(catch_line as usize)
            .unwrap()
            .find("err.getMessage()")
            .unwrap() as u32;
        let (csl, csc) = doc
            .jui_to_shadow(catch_line, catch_col)
            .expect("catch body expression maps");
        assert_eq!(slice_at(&java, csl, csc, "err.getMessage()".len()), "err.getMessage()");
        assert_eq!(doc.shadow_to_jui(csl, csc), Some((catch_line, catch_col)));

        let shorthand = r#"{#await future then item}
    <span>{item.title()}</span>
{/await}
"#;
        let short_doc = build_shadow_java("AwaitShort", shorthand);
        assert!(short_doc.java_source.contains("var item = __await"));
        assert!(!short_doc.java_source.contains("if (true) {\n        Object"), "shorthand omits pending branch");
    }

    #[test]
    fn projects_boundary_onerror_and_failed_snippet() {
        let src = r#"<script>
    package demo;
    int errors = $state(0);
    void onError(Throwable err, Runnable reset) {
        errors++;
    }
</script>
<jui:boundary onerror={(err, reset) -> onError(err, reset)}>
    <RiskyView />
    {#snippet failed(Throwable err, Runnable reset)}
        <p>{err.getMessage()}</p>
        <button onclick={reset}>Retry</button>
    {/snippet}
</jui:boundary>
"#;
        let doc = build_shadow_java("BoundaryShadow", src);
        let java = &doc.java_source;
        assert!(java.contains("import dev.jui.signal.ErrorHandler;"), "{java}");
        assert!(java.contains("dev.jui.signal.ErrorHandler __h"), "{java}");
        assert!(
            java.contains("(err, reset) -> onError(err, reset)"),
            "onerror lambda types must be inferred:\n{java}"
        );
        assert!(
            !java.contains("Snippet2<Throwable, Runnable> failed = null;"),
            "boundary failed snippet should not emit a colliding local variable:\n{java}"
        );
        assert!(java.contains("Throwable err = null;"), "{java}");
        assert!(java.contains("Runnable reset = null;"), "{java}");
    }

}
