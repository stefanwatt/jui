//! Document analysis, Tree-sitter cursor context detection, and sibling `.jui` component indexing.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use jui_compiler::ast::{EachBlockNode, ElementNode, MarkupNode, ParsedDocument, PropField, ScriptIr};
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
                if after_brace.starts_with("{#") || after_brace.starts_with("{:") {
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

/// Discovers sibling `.jui` components in the same directory as `doc`, using open buffer
/// contents when available so edits to `TodoRow.jui` reflect immediately in `App.jui`.
pub fn load_sibling_components(
    doc: &DocumentState,
    open_docs: &HashMap<String, DocumentState>,
) -> Vec<SiblingComponent> {
    let Some(path) = &doc.path else {
        return Vec::new();
    };
    let Some(dir) = path.parent() else {
        return Vec::new();
    };

    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut siblings = Vec::new();
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.extension().and_then(|e| e.to_str()) != Some("jui") {
            continue;
        }
        let Some(stem) = entry_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem == doc.component_name {
            continue;
        }

        let uri = path_to_uri(&entry_path);
        let props = if let Some(open) = open_docs.get(&uri) {
            open.script_ir.props.clone()
        } else if let Ok(src) = fs::read_to_string(&entry_path) {
            parse_props_only(&src)
        } else {
            Vec::new()
        };

        siblings.push(SiblingComponent {
            name: stem.to_string(),
            uri,
            props,
        });
    }

    siblings.sort_by(|a, b| a.name.cmp(&b.name));
    siblings
}

fn parse_props_only(source: &str) -> Vec<PropField> {
    if let Ok(doc) = jui_compiler::parser::parse_jui(source) {
        if let Some(raw) = &doc.script {
            if let Ok(ir) = jui_compiler::script::parse_script(&raw.text, raw.start_line) {
                return ir.props;
            }
        }
    }
    Vec::new()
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
            "raw_expression" | "expression" | "interpolation" => {
                in_expression = true;
            }
            "quoted_attribute_value" | "attribute_value" => {
                in_quoted_attr = true;
            }
            "attribute" => {
                if let Some(name_node) = node.child_by_field_name("name") {
                    attr_name = Some(text[name_node.byte_range()].to_string());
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
                if let Some(start) = find_child_of_kind(node, "each_start") {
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
            _ => {}
        }
        cur = node.parent();
    }

    // Check directive typing like `{#` or `{:`
    if let Some(last_brace) = before.rfind('{') {
        let after = &before[last_brace..];
        if !after.contains('}')
            && (after.starts_with("{#") || after.starts_with("{:"))
            && !after.contains(char::is_whitespace)
        {
            return Some(CursorContext::InBlockDirective);
        }
    }

    if in_expression {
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
            MarkupNode::EachBlock(EachBlockNode {
                iterable,
                binding,
                index,
                line,
                body,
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
