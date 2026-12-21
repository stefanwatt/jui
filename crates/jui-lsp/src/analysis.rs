//! Document analysis, Tree-sitter cursor context detection, and sibling `.jui` component indexing.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use jui_compiler::ast::{
    AwaitBlockNode, EachBlockNode, ElementNode, KeyBlockNode, MarkupNode, ParsedDocument,
    PropField, ScriptIr,
};
use tree_sitter::{Node, Parser};

use crate::protocol::path_to_uri;

#[derive(Debug, Clone)]
pub struct CssClassDef {
    pub name: String,
    pub selector: String,
    pub declarations: String,
    /// 0-based line in the `.jui` file
    pub line: u32,
    /// 0-based UTF-16 column in the `.jui` file
    pub col: u32,
}

#[derive(Debug, Clone)]
pub struct SiblingComponent {
    pub name: String,
    pub uri: String,
    pub package_name: Option<String>,
    pub props: Vec<PropField>,
}

#[derive(Debug, Clone)]
pub struct EachVarInfo {
    pub name: String,
    pub kind: &'static str, // "item" or "index"
    pub iterable: String,
    pub line: usize, // 1-based line of {#each}
}

#[derive(Debug, Clone)]
pub enum CursorContext {
    InScript,
    InStyle,
    InBlockDirective,
    InExpression { each_vars: Vec<EachVarInfo> },
    InClassValue,
    InAttributeName { tag_name: String },
    InTagName,
    InMarkupText,
}

#[derive(Debug, Clone)]
pub struct DocumentState {
    pub uri: String,
    pub path: Option<PathBuf>,
    pub component_name: String,
    pub text: String,
    pub version: i64,
    pub parsed: Option<ParsedDocument>,
    pub script_ir: ScriptIr,
    pub style_classes: Vec<CssClassDef>,
}

impl DocumentState {
    pub fn new(uri: String, path: Option<PathBuf>, text: String, version: i64) -> Self {
        let component_name = path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("Component")
            .to_string();

        let mut state = Self {
            uri,
            path,
            component_name,
            text,
            version,
            parsed: None,
            script_ir: ScriptIr::default(),
            style_classes: Vec::new(),
        };
        state.reanalyze();
        state
    }

    pub fn update(&mut self, text: String, version: i64) {
        self.text = text;
        self.version = version;
        self.reanalyze();
    }

    /// Re-parses the document while keeping the last valid `script_ir` / `style_classes`
    /// if the user is mid-edit on a broken syntax line so completions & hover stay alive.
    pub fn reanalyze(&mut self) {
        if let Ok(doc) = jui_compiler::parser::parse_jui(&self.text) {
            if let Some(raw_script) = &doc.script {
                if let Ok(ir) = jui_compiler::script::parse_script(&raw_script.text, raw_script.start_line) {
                    self.script_ir = ir;
                }
            } else {
                self.script_ir = ScriptIr::default();
            }

            self.style_classes = extract_css_classes(&doc.styles);
            self.parsed = Some(doc);
            return;
        }

        // Resilient fallback when markup is incomplete: try extracting <script> and <style> ranges directly.
        if let Some((script_text, start_line)) = extract_tag_body_fallback(&self.text, "script") {
            if let Ok(ir) = jui_compiler::script::parse_script(&script_text, start_line) {
                self.script_ir = ir;
            }
        }
        if let Some((style_text, start_line)) = extract_tag_body_fallback(&self.text, "style") {
            let block = jui_compiler::ast::RawBlock {
                text: style_text,
                start_line,
            };
            let classes = extract_css_classes(&[block]);
            if !classes.is_empty() {
                self.style_classes = classes;
            }
        }
    }

    /// Finds the 0-based `(line, col)` of a named symbol declared in `<script>`.
    pub fn find_script_symbol_pos(&self, name: &str, line_1based: usize) -> (u32, u32) {
        let line_0 = line_1based.saturating_sub(1) as u32;
        if let Some(line_str) = self.text.lines().nth(line_0 as usize) {
            if let Some(col) = find_whole_word_col(line_str, name) {
                return (line_0, col as u32);
            }
        }
        (line_0, 0)
    }

    /// Classifies the cursor context at `byte_offset` using `tree-sitter-jui` plus resilient
    /// lexical checks for incomplete edits.
    pub fn cursor_context(&self, byte_offset: usize) -> CursorContext {
        let clamped = byte_offset.min(self.text.len());
        let before = &self.text[..clamped];

        // 1. Check if inside <script>...</script> or <style>...</style> directly first (resilient even on broken syntax).
        if is_inside_raw_block(&self.text, clamped, "script") {
            return CursorContext::InScript;
        }
        if is_inside_raw_block(&self.text, clamped, "style") {
            return CursorContext::InStyle;
        }

        // 2. Parse with tree-sitter-jui for structural context (tags, attributes, expressions, {#each} scopes).
        let mut parser = Parser::new();
        if parser.set_language(&tree_sitter_jui::LANGUAGE.into()).is_ok() {
            if let Some(tree) = parser.parse(&self.text, None) {
                let root = tree.root_node();
                let probe = if clamped > 0 && clamped == self.text.len() {
                    clamped - 1
                } else {
                    clamped
                };
                if let Some(leaf) = root.descendant_for_byte_range(probe, probe) {
                    if let Some(ctx) = classify_from_ts_node(leaf, &self.text, clamped) {
                        return ctx;
                    }
                }
            }
        }

        // 3. Resilient lexical fallbacks for mid-typing incomplete syntax.
        if let Some(last_open_brace) = before.rfind('{') {
            let after_brace = &before[last_open_brace..];
            if !after_brace.contains('}') {
                if after_brace.starts_with("{#")
                    || after_brace.starts_with("{:")
                    || after_brace.starts_with("{@")
                {
                    // Only directive completion right after `{#` / `{:` before first space
                    if !after_brace.contains(char::is_whitespace) {
                        return CursorContext::InBlockDirective;
                    }
                }
                let each_vars = self.collect_each_vars_at_line(line_number_1based(&self.text, clamped));
                return CursorContext::InExpression { each_vars };
            }
        }

        if let Some(last_lt) = before.rfind('<') {
            let after_lt = &before[last_lt + 1..];
            if !after_lt.contains('>') {
                let trimmed = after_lt.trim_start_matches('/');
                if !trimmed.contains(char::is_whitespace) {
                    return CursorContext::InTagName;
                }
                if let Some(tag_name) = trimmed.split_whitespace().next() {
                    if is_inside_class_attr(after_lt) {
                        return CursorContext::InClassValue;
                    }
                    return CursorContext::InAttributeName {
                        tag_name: tag_name.to_string(),
                    };
                }
            }
        }

        CursorContext::InMarkupText
    }

    fn collect_each_vars_at_line(&self, line_1based: usize) -> Vec<EachVarInfo> {
        let mut vars = Vec::new();
        if let Some(doc) = &self.parsed {
            collect_each_vars_in_nodes(&doc.markup, line_1based, &mut vars);
        }
        vars
    }
}

const IGNORED_PROJECT_DIRS: &[&str] = &[".jui-build", "target", ".git", "node_modules"];

fn is_ignored_project_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| IGNORED_PROJECT_DIRS.contains(&name))
}

fn dir_has_jui_or_java(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("jui" | "java")
            )
        {
            return true;
        }
    }
    false
}

/// Walks up from `doc_path`'s parent directory to locate the JUI project root,
/// bounded by the nearest ancestor containing `Cargo.toml` or `.git`.
pub fn find_project_root(doc_path: Option<&Path>) -> Option<PathBuf> {
    let raw_path = doc_path?;
    let abs_doc_path: Cow<'_, Path> = if raw_path.is_relative() {
        match std::env::current_dir() {
            Ok(cwd) => Cow::Owned(cwd.join(raw_path)),
            Err(_) => Cow::Borrowed(raw_path),
        }
    } else {
        Cow::Borrowed(raw_path)
    };

    let raw_dir = abs_doc_path.parent()?;
    let doc_dir = if raw_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        raw_dir
    };

    let mut repo_boundary: Option<PathBuf> = None;
    let mut boundary_cur = Some(doc_dir);
    while let Some(dir) = boundary_cur {
        if dir.join("Cargo.toml").is_file() || dir.join(".git").exists() {
            repo_boundary = Some(dir.to_path_buf());
            break;
        }
        boundary_cur = dir.parent();
    }

    let mut project_root = doc_dir.to_path_buf();
    if repo_boundary.as_deref() == Some(doc_dir) {
        return Some(project_root);
    }

    let mut cur = doc_dir.parent();
    while let Some(dir) = cur {
        let has_manifest = dir.join(crate::manifest::MANIFEST_FILE).is_file();
        if repo_boundary.as_deref() == Some(dir) {
            if dir_has_jui_or_java(dir) || has_manifest {
                project_root = dir.to_path_buf();
            }
            break;
        }
        if dir_has_jui_or_java(dir) || has_manifest {
            project_root = dir.to_path_buf();
        }
        if has_manifest || repo_boundary.is_none() {
            break;
        }
        cur = dir.parent();
    }

    Some(project_root)
}

/// Recursively collects `(jui_files, java_files)` under `root`, skipping build and VCS directories.
pub fn collect_project_files(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut jui_files = Vec::new();
    let mut java_files = Vec::new();
    collect_project_files_rec(root, &mut jui_files, &mut java_files);
    jui_files.sort();
    java_files.sort();
    (jui_files, java_files)
}

fn collect_project_files_rec(
    dir: &Path,
    jui_files: &mut Vec<PathBuf>,
    java_files: &mut Vec<PathBuf>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !is_ignored_project_dir(&path) {
                collect_project_files_rec(&path, jui_files, java_files);
            }
        } else if path.is_file() {
            match path.extension().and_then(|e| e.to_str()) {
                Some("jui") => jui_files.push(path),
                Some("java") => java_files.push(path),
                _ => {}
            }
        }
    }
}

/// Discovers all `.jui` components in the project (excluding `doc`), using open buffer
/// contents when available so edits reflect immediately.
pub fn load_all_project_components(
    doc: &DocumentState,
    open_docs: &HashMap<String, DocumentState>,
) -> Vec<SiblingComponent> {
    let Some(root) = find_project_root(doc.path.as_deref())
        .or_else(|| doc.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)))
    else {
        return Vec::new();
    };

    let (jui_files, _) = collect_project_files(&root);
    let mut components = Vec::new();
    for entry_path in jui_files {
        let Some(stem) = entry_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };

        let uri = path_to_uri(&entry_path);
        if uri == doc.uri || doc.path.as_deref() == Some(entry_path.as_path()) {
            continue;
        }

        let (package_name, props) = if let Some(open) = open_docs.get(&uri) {
            (
                open.script_ir.package_name.clone(),
                props_with_bindables(&open.script_ir),
            )
        } else if let Ok(src) = fs::read_to_string(&entry_path) {
            parse_package_and_props(&src)
        } else {
            (None, Vec::new())
        };

        if package_name == doc.script_ir.package_name && stem == doc.component_name {
            continue;
        }

        components.push(SiblingComponent {
            name: stem.to_string(),
            uri,
            package_name,
            props,
        });
    }

    components.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.uri.cmp(&b.uri)));
    components
}

/// Discovers `.jui` components in scope for `doc` (same package or explicitly/wildcard imported),
/// using open buffer contents when available so edits to `TodoRow.jui` reflect immediately in `App.jui`.
pub fn load_sibling_components(
    doc: &DocumentState,
    open_docs: &HashMap<String, DocumentState>,
) -> Vec<SiblingComponent> {
    load_all_project_components(doc, open_docs)
        .into_iter()
        .filter(|comp| is_component_in_scope(comp, doc))
        .collect()
}

fn is_component_in_scope(comp: &SiblingComponent, doc: &DocumentState) -> bool {
    if comp.package_name == doc.script_ir.package_name {
        return true;
    }
    let Some(comp_pkg) = comp.package_name.as_deref() else {
        return false;
    };
    doc.script_ir.imports.iter().any(|raw_import| {
        let Some((imp_pkg, imp_name)) = parse_java_import(raw_import) else {
            return false;
        };
        imp_pkg == comp_pkg && (imp_name == "*" || imp_name == comp.name)
    })
}

fn parse_java_import(raw: &str) -> Option<(&str, &str)> {
    let trimmed = raw.trim().strip_prefix("import")?.trim();
    if trimmed.starts_with("static")
        && trimmed
            .as_bytes()
            .get("static".len())
            .is_some_and(|b| b.is_ascii_whitespace())
    {
        return None;
    }
    let path = trimmed.strip_suffix(';').unwrap_or(trimmed).trim();
    let (pkg, name) = path.rsplit_once('.')?;
    let pkg = pkg.trim();
    let name = name.trim();
    if pkg.is_empty() || name.is_empty() {
        return None;
    }
    Some((pkg, name))
}

fn props_with_bindables(ir: &ScriptIr) -> Vec<PropField> {
    let mut props = ir.props.clone();
    for b in &ir.bindables {
        props.push(PropField {
            name: b.name.clone(),
            java_type: b.java_type.clone(),
            boxed_type: b.boxed_type.clone(),
            default_expr: b.default_expr.clone(),
            line: b.line,
            bindable: true,
        });
    }
    props
}

fn parse_package_and_props(source: &str) -> (Option<String>, Vec<PropField>) {
    if let Ok(doc) = jui_compiler::parser::parse_jui(source) {
        if let Some(raw) = &doc.script {
            if let Ok(ir) = jui_compiler::script::parse_script(&raw.text, raw.start_line) {
                return (ir.package_name.clone(), props_with_bindables(&ir));
            }
        }
    } else if let Some((script_text, start_line)) = extract_tag_body_fallback(source, "script") {
        if let Ok(ir) = jui_compiler::script::parse_script(&script_text, start_line) {
            return (ir.package_name.clone(), props_with_bindables(&ir));
        }
    }
    (None, Vec::new())
}

fn classify_from_ts_node(leaf: Node<'_>, text: &str, byte_offset: usize) -> Option<CursorContext> {
    let before = &text[..byte_offset.min(text.len())];
    let mut cur = Some(leaf);
    let mut in_expression = false;
    let mut in_quoted_attr = false;
    let mut attr_name: Option<String> = None;
    let mut tag_name: Option<String> = None;
    let mut in_tag_name = false;
    let mut in_start_or_self_tag = false;
    let mut shorthand_class_expr = false;
    let mut in_each_else = false;
    let mut each_vars: Vec<EachVarInfo> = Vec::new();

    while let Some(node) = cur {
        match node.kind() {
            "script_element" => {
                // Only InScript if actually inside raw_text, not on `<script>` tag itself
                if is_inside_raw_block(text, byte_offset, "script") {
                    return Some(CursorContext::InScript);
                }
            }
            "style_element" => {
                if is_inside_raw_block(text, byte_offset, "style") {
                    return Some(CursorContext::InStyle);
                }
            }
            "raw_expression" | "expression" | "interpolation" | "type" | "snippet_param"
            | "const_tag" => {
                in_expression = true;
            }
            "quoted_attribute_value" | "attribute_value" => {
                in_quoted_attr = true;
            }
            "attribute" => {
                if let Some(name_node) = node.child_by_field_name("name") {
                    let name = text[name_node.byte_range()].to_string();
                    if let Some(prefix_len) = if name.starts_with("class:") {
                        Some("class:".len())
                    } else if name.starts_with("style:") {
                        Some("style:".len())
                    } else {
                        None
                    } {
                        if node.child_by_field_name("value").is_none()
                            && byte_offset >= name_node.start_byte() + prefix_len
                            && byte_offset <= name_node.end_byte()
                        {
                            shorthand_class_expr = true;
                        }
                    }
                    attr_name = Some(name);
                }
            }
            "tag_name" => {
                in_tag_name = true;
            }
            "start_tag" | "self_closing_tag" => {
                in_start_or_self_tag = true;
                if let Some(name_node) = node.child_by_field_name("name") {
                    tag_name = Some(text[name_node.byte_range()].to_string());
                }
            }
            "each_block" => {
                if in_each_else {
                    // This each_block owns the else_clause we walked out of; skip its bindings
                    // and reset the flag so enclosing outer each_blocks remain visible.
                    in_each_else = false;
                } else if let Some(start) = find_child_of_kind(node, "each_start") {
                        let iterable = start
                            .child_by_field_name("iterable")
                            .map(|n| text[n.byte_range()].trim().to_string())
                            .unwrap_or_default();
                        let line = start.start_position().row + 1;
                        if let Some(binding) = start.child_by_field_name("binding") {
                            each_vars.push(EachVarInfo {
                                name: text[binding.byte_range()].to_string(),
                                kind: "item",
                                iterable: iterable.clone(),
                                line,
                            });
                        }
                        if let Some(index) = start.child_by_field_name("index") {
                            each_vars.push(EachVarInfo {
                                name: text[index.byte_range()].to_string(),
                                kind: "index",
                                iterable,
                                line,
                            });
                        }
                    }
            }
            "else_clause" => {
                if node
                    .parent()
                    .map(|p| p.kind() == "each_block")
                    .unwrap_or(false)
                {
                    in_each_else = true;
                }
            }
            _ => {}
        }
        cur = node.parent();
    }

    // Check directive typing like `{#` or `{:`
    if let Some(last_brace) = before.rfind('{') {
        let after = &before[last_brace..];
        if !after.contains('}')
            && (after.starts_with("{#")
                || after.starts_with("{:")
                || after.starts_with("{@"))
            && !after.contains(char::is_whitespace)
        {
            return Some(CursorContext::InBlockDirective);
        }
    }

    if in_expression || shorthand_class_expr {
        return Some(CursorContext::InExpression { each_vars });
    }
    if in_tag_name {
        return Some(CursorContext::InTagName);
    }
    if in_quoted_attr && attr_name.as_deref() == Some("class") {
        return Some(CursorContext::InClassValue);
    }
    if in_start_or_self_tag && !in_quoted_attr {
        // Make sure cursor isn't sitting right after `>`
        if !before.ends_with('>') {
            if let Some(t) = tag_name {
                return Some(CursorContext::InAttributeName { tag_name: t });
            }
        }
    }

    None
}

fn find_child_of_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == kind {
            return Some(child);
        }
    }
    None
}

fn is_inside_raw_block(text: &str, byte_offset: usize, tag: &str) -> bool {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut search_from = 0;
    while let Some(rel_start) = text[search_from..].find(&open) {
        let tag_start = search_from + rel_start;
        let after_name = tag_start + open.len();
        let next_ch = text.as_bytes().get(after_name).copied();
        if !matches!(next_ch, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')) {
            search_from = after_name;
            continue;
        }
        let Some(rel_gt) = text[after_name..].find('>') else {
            return false;
        };
        let body_start = after_name + rel_gt + 1;
        let body_end = text[body_start..]
            .find(&close)
            .map(|r| body_start + r)
            .unwrap_or(text.len());
        if byte_offset >= body_start && byte_offset <= body_end {
            return true;
        }
        search_from = body_end.min(text.len());
        if search_from >= text.len() {
            break;
        }
    }
    false
}

fn extract_tag_body_fallback(text: &str, tag: &str) -> Option<(String, usize)> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut search_from = 0;
    while let Some(rel_start) = text[search_from..].find(&open) {
        let tag_start = search_from + rel_start;
        let after_name = tag_start + open.len();
        let next_ch = text.as_bytes().get(after_name).copied();
        if !matches!(next_ch, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')) {
            search_from = after_name;
            continue;
        }
        let rel_gt = text[after_name..].find('>')?;
        let body_start = after_name + rel_gt + 1;
        let rel_close = text[body_start..].find(&close)?;
        let body_end = body_start + rel_close;
        let start_line = line_number_1based(text, body_start);
        return Some((text[body_start..body_end].to_string(), start_line));
    }
    None
}

fn is_inside_class_attr(after_lt: &str) -> bool {
    if let Some(pos) = after_lt.rfind("class=\"") {
        let rest = &after_lt[pos + "class=\"".len()..];
        return !rest.contains('"');
    }
    false
}

fn line_number_1based(text: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(text.len());
    text[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

fn find_whole_word_col(line: &str, word: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let mut from = 0;
    while let Some(rel) = line[from..].find(word) {
        let start = from + rel;
        let end = start + word.len();
        let left_ok = start == 0 || !is_ident(bytes[start - 1]);
        let right_ok = end >= bytes.len() || !is_ident(bytes[end]);
        if left_ok && right_ok {
            return Some(start);
        }
        from = start + 1;
    }
    None
}

fn collect_each_vars_in_nodes(nodes: &[MarkupNode], line_1based: usize, out: &mut Vec<EachVarInfo>) {
    for node in nodes {
        match node {
            MarkupNode::Element(ElementNode { children, .. }) => {
                collect_each_vars_in_nodes(children, line_1based, out);
            }
            MarkupNode::IfBlock(ifb) => {
                collect_each_vars_in_nodes(&ifb.then_body, line_1based, out);
                for elif in &ifb.else_ifs {
                    collect_each_vars_in_nodes(&elif.body, line_1based, out);
                }
                if let Some(else_body) = &ifb.else_body {
                    collect_each_vars_in_nodes(else_body, line_1based, out);
                }
            }
            MarkupNode::KeyBlock(KeyBlockNode { body, .. }) => {
                collect_each_vars_in_nodes(body, line_1based, out);
            }
            MarkupNode::AwaitBlock(AwaitBlockNode {
                pending_body,
                then_body,
                catch_body,
                ..
            }) => {
                if let Some(body) = pending_body {
                    collect_each_vars_in_nodes(body, line_1based, out);
                }
                if let Some(body) = then_body {
                    collect_each_vars_in_nodes(body, line_1based, out);
                }
                if let Some(body) = catch_body {
                    collect_each_vars_in_nodes(body, line_1based, out);
                }
            }
            MarkupNode::SnippetBlock(snippet) => {
                collect_each_vars_in_nodes(&snippet.body, line_1based, out);
            }
            MarkupNode::EachBlock(EachBlockNode {
                iterable,
                binding,
                index,
                line,
                body,
                else_body,
                ..
            }) => {
                if line_1based >= *line {
                    out.push(EachVarInfo {
                        name: binding.clone(),
                        kind: "item",
                        iterable: iterable.clone(),
                        line: *line,
                    });
                    if let Some(idx) = index {
                        out.push(EachVarInfo {
                            name: idx.clone(),
                            kind: "index",
                            iterable: iterable.clone(),
                            line: *line,
                        });
                    }
                    collect_each_vars_in_nodes(body, line_1based, out);
                    if let Some(else_body) = else_body {
                        collect_each_vars_in_nodes(else_body, line_1based, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Extracts CSS `.class` definitions with their exact line/col and declaration body from `<style>` blocks.
fn extract_css_classes(styles: &[jui_compiler::ast::RawBlock]) -> Vec<CssClassDef> {
    let mut out = Vec::new();
    for block in styles {
        let text = &block.text;
        let mut i = 0;
        let bytes = text.as_bytes();
        while i < bytes.len() {
            // Skip comments
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                if let Some(end) = text[i + 2..].find("*/") {
                    i += 2 + end + 2;
                    continue;
                } else {
                    break;
                }
            }
            let Some(rel_open) = text[i..].find('{') else {
                break;
            };
            let open = i + rel_open;
            let Some(rel_close) = text[open + 1..].find('}') else {
                break;
            };
            let close = open + 1 + rel_close;

            let selector_raw = text[i..open].trim();
            let decls_raw = text[open + 1..close]
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ");

            // Extract each `.className` token inside selector_raw
            let sel_offset = i + text[i..open].find(selector_raw).unwrap_or(0);
            let mut s_idx = 0;
            let s_bytes = selector_raw.as_bytes();
            while s_idx < s_bytes.len() {
                if s_bytes[s_idx] == b'.' {
                    let name_start = s_idx + 1;
                    let mut name_end = name_start;
                    while name_end < s_bytes.len()
                        && (s_bytes[name_end].is_ascii_alphanumeric()
                            || s_bytes[name_end] == b'-'
                            || s_bytes[name_end] == b'_')
                    {
                        name_end += 1;
                    }
                    if name_end > name_start {
                        let abs_byte = sel_offset + s_idx;
                        let rel_line = text[..abs_byte].bytes().filter(|&b| b == b'\n').count();
                        let line_start = text[..abs_byte].rfind('\n').map(|p| p + 1).unwrap_or(0);
                        let col = abs_byte - line_start;
                        let line_0 = (block.start_line.saturating_sub(1) + rel_line) as u32;
                        out.push(CssClassDef {
                            name: selector_raw[name_start..name_end].to_string(),
                            selector: selector_raw.to_string(),
                            declarations: decls_raw.clone(),
                            line: line_0,
                            col: col as u32,
                        });
                        s_idx = name_end;
                        continue;
                    }
                }
                s_idx += 1;
            }

            i = close + 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);
    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "jui-lsp-analysis-test-{}-{label}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn find_project_root_and_collect_files_multi_package() {
        let guard = TempDirGuard::new("multi_pkg");
        let repo = &guard.0;
        fs::create_dir_all(repo.join(".git")).unwrap();
        let proj = repo.join("examples/counter");
        fs::create_dir_all(proj.join("components")).unwrap();
        fs::create_dir_all(proj.join("model")).unwrap();
        fs::create_dir_all(proj.join(".jui-build/src")).unwrap();
        fs::create_dir_all(proj.join("target")).unwrap();

        let app = proj.join("App.jui");
        let row = proj.join("components/TodoRow.jui");
        let task = proj.join("model/Task.java");
        fs::write(&app, "<script>\npackage counter;\n</script>\n<div />").unwrap();
        fs::write(&row, "<script>\npackage counter.components;\n</script>\n<div />").unwrap();
        fs::write(&task, "package counter.model;\npublic class Task {}").unwrap();
        fs::write(proj.join(".jui-build/src/App.java"), "class App {}").unwrap();
        fs::write(proj.join("target/Ignored.java"), "class Ignored {}").unwrap();

        assert_eq!(find_project_root(Some(&app)).as_deref(), Some(proj.as_path()));
        assert_eq!(find_project_root(Some(&row)).as_deref(), Some(proj.as_path()));
        assert_eq!(find_project_root(Some(&task)).as_deref(), Some(proj.as_path()));

        let (jui_files, java_files) = collect_project_files(&proj);
        assert_eq!(jui_files, vec![app, row]);
        assert_eq!(java_files, vec![task]);
    }

    #[test]
    fn cursor_contexts_for_directives_key_and_each_else() {
        let src = r##"<script>
    boolean active = $state(false);
    boolean hovered = $state(false);
    String color = $state("#fff");
    java.util.List<String> items = $state(java.util.List.of());
</script>
<div class:active={active} class:hovered style:color={color}>
    {#key active}
        <span>{active}</span>
    {/key}
    {#each items as item, i (item)}
        <span>{item}</span>
    {:else}
        <span>{color}</span>
    {/each}
</div>
"##;
        let doc = DocumentState::new("file:///tmp/Directives.jui".into(), None, src.into(), 1);

        // `{#` / `{:` trigger block directive completions.
        let key_idx = src.find("{#key active}").unwrap();
        match doc.cursor_context(key_idx + 2) {
            CursorContext::InBlockDirective => {}
            other => panic!("expected InBlockDirective after `{{#`, got {other:?}"),
        }
        let else_idx = src.find("{:else}").unwrap();
        match doc.cursor_context(else_idx + 2) {
            CursorContext::InBlockDirective => {}
            other => panic!("expected InBlockDirective after `{{:`, got {other:?}"),
        }

        // Explicit class:, shorthand class:, and style: directive expressions classify as expressions.
        let class_expr_idx = src.find("class:active={active}").unwrap() + "class:active={".len();
        match doc.cursor_context(class_expr_idx + 1) {
            CursorContext::InExpression { .. } => {}
            other => panic!("expected InExpression in class directive, got {other:?}"),
        }
        let class_short_idx = src.find("class:hovered").unwrap() + "class:".len();
        match doc.cursor_context(class_short_idx + 2) {
            CursorContext::InExpression { .. } => {}
            other => panic!("expected InExpression in shorthand class directive, got {other:?}"),
        }
        let style_expr_idx = src.find("style:color={color}").unwrap() + "style:color={".len();
        match doc.cursor_context(style_expr_idx + 1) {
            CursorContext::InExpression { .. } => {}
            other => panic!("expected InExpression in style directive, got {other:?}"),
        }

        // Key expression and each body expose expressions; each else body does not leak item scope.
        let key_expr_idx = src.find("{#key active}").unwrap() + "{#key ".len();
        match doc.cursor_context(key_expr_idx + 1) {
            CursorContext::InExpression { each_vars } => assert!(each_vars.is_empty()),
            other => panic!("expected InExpression in #key, got {other:?}"),
        }
        let each_body_idx = src.find("<span>{item}</span>").unwrap() + "<span>{".len();
        match doc.cursor_context(each_body_idx + 1) {
            CursorContext::InExpression { each_vars } => {
                assert!(each_vars.iter().any(|v| v.name == "item" && v.kind == "item"));
                assert!(each_vars.iter().any(|v| v.name == "i" && v.kind == "index"));
            }
            other => panic!("expected InExpression in each body, got {other:?}"),
        }
        let else_body_idx = src.find("<span>{color}</span>").unwrap() + "<span>{".len();
        match doc.cursor_context(else_body_idx + 1) {
            CursorContext::InExpression { each_vars } => {
                assert!(each_vars.is_empty(), "else body must not expose item vars: {each_vars:?}");
            }
            other => panic!("expected InExpression in each else body, got {other:?}"),
        }
    }

    #[test]
    fn package_aware_sibling_component_resolution() {
        let guard = TempDirGuard::new("pkg_scope");
        let proj = &guard.0;
        fs::create_dir_all(proj.join(".git")).unwrap();
        fs::create_dir_all(proj.join("components")).unwrap();
        fs::create_dir_all(proj.join("widgets")).unwrap();

        let app_path = proj.join("App.jui");
        let same_pkg_path = proj.join("Header.jui");
        let explicit_import_path = proj.join("components/TodoRow.jui");
        let wildcard_import_path = proj.join("widgets/Badge.jui");
        let unimported_path = proj.join("components/SecretModal.jui");

        let app_src = "<script>\npackage counter;\nimport counter.components.TodoRow;\nimport counter.widgets.*;\n</script>\n<div />";
        fs::write(&app_path, app_src).unwrap();
        fs::write(
            &same_pkg_path,
            "<script>\npackage counter;\nString title = $prop();\n</script>\n<div />",
        )
        .unwrap();
        fs::write(
            &explicit_import_path,
            "<script>\npackage counter.components;\nboolean done = $prop();\n</script>\n<div />",
        )
        .unwrap();
        fs::write(
            &wildcard_import_path,
            "<script>\npackage counter.widgets;\nString label = $prop();\n</script>\n<div />",
        )
        .unwrap();
        fs::write(
            &unimported_path,
            "<script>\npackage counter.components;\n</script>\n<div />",
        )
        .unwrap();

        let doc = DocumentState::new(path_to_uri(&app_path), Some(app_path), app_src.to_string(), 1);
        let open_docs = HashMap::new();

        let all = load_all_project_components(&doc, &open_docs);
        assert_eq!(all.len(), 4);

        let in_scope = load_sibling_components(&doc, &open_docs);
        let names: Vec<&str> = in_scope.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Badge", "Header", "TodoRow"]);
        assert_eq!(in_scope[0].package_name.as_deref(), Some("counter.widgets"));
        assert_eq!(in_scope[1].package_name.as_deref(), Some("counter"));
        assert_eq!(in_scope[2].package_name.as_deref(), Some("counter.components"));
    }
}
