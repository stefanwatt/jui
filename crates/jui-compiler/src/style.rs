use tree_sitter::{Node, Parser};

use crate::ast::{CompileError, CssRule, RawBlock, StyleIr};

pub fn compute_scope_class(component_name: &str, css: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in component_name
        .as_bytes()
        .iter()
        .chain(b":")
        .chain(css.as_bytes())
    {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("jui-{:06x}", (hash as u32) & 0x00ff_ffff)
}

pub fn parse_and_scope_styles(
    component_name: &str,
    styles: &[RawBlock],
) -> Result<StyleIr, CompileError> {
    if styles.is_empty() {
        return Ok(StyleIr {
            scope_class: None,
            rules: Vec::new(),
        });
    }

    let combined: String = styles
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    if combined.trim().is_empty() {
        return Ok(StyleIr {
            scope_class: None,
            rules: Vec::new(),
        });
    }

    let scope_class = compute_scope_class(component_name, &combined);

    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_css::LANGUAGE.into())
        .map_err(|e| CompileError::new(format!("Failed to load tree-sitter-css language: {e}")))?;

    let tree = parser
        .parse(&combined, None)
        .ok_or_else(|| CompileError::new("Failed to parse <style> CSS"))?;

    let root = tree.root_node();
    if let Some(err) = find_css_error(root, &combined, styles[0].start_line) {
        return Err(err);
    }

    let mut rules = Vec::new();
    collect_rules(root, &combined, &scope_class, &mut rules);

    if rules.is_empty() {
        Ok(StyleIr {
            scope_class: None,
            rules,
        })
    } else {
        Ok(StyleIr {
            scope_class: Some(scope_class),
            rules,
        })
    }
}

fn find_css_error(node: Node<'_>, src: &str, style_start_line: usize) -> Option<CompileError> {
    if node.is_error() {
        let pos = node.start_position();
        let snippet = src[node.byte_range()].lines().next().unwrap_or("").trim();
        return Some(CompileError::at(
            style_start_line + pos.row,
            pos.column + 1,
            format!("CSS syntax error in <style> near `{snippet}`"),
        ));
    }
    if node.is_missing() {
        let pos = node.start_position();
        return Some(CompileError::at(
            style_start_line + pos.row,
            pos.column + 1,
            format!("Missing `{}` in <style>", node.kind()),
        ));
    }
    if node.has_error() {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if let Some(err) = find_css_error(child, src, style_start_line) {
                return Some(err);
            }
        }
    }
    None
}

fn collect_rules(node: Node<'_>, src: &str, scope_class: &str, out: &mut Vec<CssRule>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "rule_set" {
            let mut selectors_node = None;
            let mut block_node = None;
            let mut c2 = child.walk();
            for part in child.children(&mut c2) {
                match part.kind() {
                    "selectors" => selectors_node = Some(part),
                    "block" => block_node = Some(part),
                    _ => {}
                }
            }

            if let (Some(sels), Some(block)) = (selectors_node, block_node) {
                let decls = extract_declarations(block, src);
                if decls.is_empty() {
                    continue;
                }
                let mut sc = sels.walk();
                for sel in sels.named_children(&mut sc) {
                    if sel.kind() == "comment" {
                        continue;
                    }
                    let raw_sel = src[sel.byte_range()].trim();
                    if raw_sel.is_empty() {
                        continue;
                    }
                    let scoped = scope_selector(raw_sel, scope_class);
                    out.push(CssRule {
                        selector: scoped,
                        declarations: decls.clone(),
                    });
                }
            }
        }
    }
}

fn extract_declarations(block: Node<'_>, src: &str) -> String {
    let mut decls = Vec::new();
    let mut cursor = block.walk();
    for child in block.named_children(&mut cursor) {
        if child.kind() == "declaration" {
            let raw = src[child.byte_range()].trim().trim_end_matches(';').trim();
            if !raw.is_empty() {
                // Normalize internal whitespace/newlines
                let normalized: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                decls.push(format!("{normalized};"));
            }
        }
    }
    decls.join(" ")
}

/// Scopes a single CSS selector by appending `.jui-xxxxxx` to each compound selector
/// before any pseudo-class/pseudo-element (`:hover`, `::before`, etc.).
///
/// Examples:
/// - `.card` -> `.card.jui-xxxxxx`
/// - `.btn:hover` -> `.btn.jui-xxxxxx:hover`
/// - `button:hover` -> `button.jui-xxxxxx:hover`
/// - `.card > .title:hover` -> `.card.jui-xxxxxx > .title.jui-xxxxxx:hover`
pub fn scope_selector(selector: &str, scope_class: &str) -> String {
    let mut out = String::new();
    let mut current = String::new();
    let mut in_brackets = 0usize;
    let mut in_parens = 0usize;

    let flush_compound = |buf: &mut String, out: &mut String| {
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            out.push_str(&scope_compound(trimmed, scope_class));
        }
        buf.clear();
    };

    let mut chars = selector.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '[' => {
                in_brackets += 1;
                current.push(c);
            }
            ']' => {
                in_brackets = in_brackets.saturating_sub(1);
                current.push(c);
            }
            '(' => {
                in_parens += 1;
                current.push(c);
            }
            ')' => {
                in_parens = in_parens.saturating_sub(1);
                current.push(c);
            }
            '>' | '+' | '~' if in_brackets == 0 && in_parens == 0 => {
                flush_compound(&mut current, &mut out);
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
                out.push(c);
                out.push(' ');
                while matches!(chars.peek(), Some(ch) if ch.is_whitespace()) {
                    chars.next();
                }
            }
            ch if ch.is_whitespace() && in_brackets == 0 && in_parens == 0 => {
                while matches!(chars.peek(), Some(next) if next.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('>' | '+' | '~')) {
                    // Combinator handler will add spacing
                    flush_compound(&mut current, &mut out);
                } else {
                    flush_compound(&mut current, &mut out);
                    if !out.is_empty() && !out.ends_with(' ') {
                        out.push(' ');
                    }
                }
            }
            _ => current.push(c),
        }
    }
    flush_compound(&mut current, &mut out);
    out
}

fn scope_compound(compound: &str, scope_class: &str) -> String {
    // Find first top-level `:` (outside [...] and (...))
    let mut in_brackets = 0usize;
    let mut in_parens = 0usize;
    let mut colon_idx = None;
    for (idx, c) in compound.char_indices() {
        match c {
            '[' => in_brackets += 1,
            ']' => in_brackets = in_brackets.saturating_sub(1),
            '(' => in_parens += 1,
            ')' => in_parens = in_parens.saturating_sub(1),
            ':' if in_brackets == 0 && in_parens == 0 => {
                colon_idx = Some(idx);
                break;
            }
            _ => {}
        }
    }

    match colon_idx {
        Some(idx) => {
            let (base, pseudo) = compound.split_at(idx);
            format!("{base}.{scope_class}{pseudo}")
        }
        None => format!("{compound}.{scope_class}"),
    }
}
