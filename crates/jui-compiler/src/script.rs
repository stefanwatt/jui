use std::collections::HashSet;
use tree_sitter::{Node, Parser};

use crate::ast::{
    BindableField, CompileError, DerivedField, EffectKind, EffectStmt, MethodDecl, MountStmt,
    MountStmtKind, PlainMember, PropField, RewriteEnv, ScriptIr, StateField,
};

pub fn box_java_type(ty: &str) -> String {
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

fn new_java_parser() -> Result<Parser, CompileError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .map_err(|e| CompileError::new(format!("Failed to load tree-sitter-java language: {e}")))?;
    Ok(parser)
}

/// Parses the `<script>` block using `tree-sitter-java` by lifting top-level `package`/`import`
/// declarations above a synthetic wrapper class and wrapping top-level `$effect(...);` calls in
/// instance initializers so the entire script parses with zero errors.
pub fn parse_script(raw_script: &str, script_start_line: usize) -> Result<ScriptIr, CompileError> {
    if raw_script.trim().is_empty() {
        return Ok(ScriptIr::default());
    }

    let (preamble, wrapped_body) = preprocess_script(raw_script);
    let preamble_lines = preamble.bytes().filter(|&b| b == b'\n').count();
    // Synthetic structure:
    // <preamble>\nclass __JuiTmp {\n<wrapped_body>\n}\n
    let synthetic = format!("{preamble}\nclass __JuiTmp {{\n{wrapped_body}\n}}\n");
    let body_start_row = preamble_lines + 2; // 0-based row in `synthetic` where `wrapped_body` begins

    let mut parser = new_java_parser()?;
    let tree = parser
        .parse(&synthetic, None)
        .ok_or_else(|| CompileError::new("Failed to parse <script> block with tree-sitter-java"))?;

    let root = tree.root_node();
    if let Some(err) = find_java_error(root, &synthetic, body_start_row, script_start_line) {
        return Err(err);
    }

    let mut ir = ScriptIr::default();
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        match child.kind() {
            "package_declaration" => {
                let text = node_text(child, &synthetic).trim();
                let pkg = text
                    .strip_prefix("package")
                    .unwrap_or(text)
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                if !pkg.is_empty() {
                    ir.package_name = Some(pkg);
                }
            }
            "import_declaration" => {
                ir.imports.push(node_text(child, &synthetic).trim().to_string());
            }
            "class_declaration" => {
                if let Some(body) = child.child_by_field_name("body") {
                    extract_class_members(
                        body,
                        &synthetic,
                        body_start_row,
                        script_start_line,
                        &mut ir,
                    )?;
                }
            }
            _ => {}
        }
    }

    Ok(ir)
}

fn extract_class_members(
    class_body: Node<'_>,
    src: &str,
    body_start_row: usize,
    script_start_line: usize,
    ir: &mut ScriptIr,
) -> Result<(), CompileError> {
    let mut cursor = class_body.walk();
    for member in class_body.children(&mut cursor) {
        let jui_line = map_row(member.start_position().row, body_start_row, script_start_line);
        match member.kind() {
            "field_declaration" => {
                classify_field_declaration(member, src, jui_line, ir)?;
            }
            "method_declaration" => {
                let name = member
                    .child_by_field_name("name")
                    .map(|n| node_text(n, src).to_string())
                    .unwrap_or_default();
                if !name.is_empty() {
                    ir.method_names.insert(name.clone());
                }
                ir.methods.push(MethodDecl {
                    name,
                    source: node_text(member, src).to_string(),
                    line: jui_line,
                });
            }
            "block" => {
                // Instance initializer: check if this is a wrapped top-level mount statement
                // (`$effect(...)`, `onMount(...)`, `onDestroy(...)`, `Context.set(...)`).
                if let Some((effect_stmt, mount_stmt)) =
                    try_extract_mount_stmt_from_block(member, src, jui_line)?
                {
                    if let Some(effect_stmt) = effect_stmt {
                        ir.effects.push(effect_stmt);
                    }
                    ir.mount_stmts.push(mount_stmt);
                } else {
                    ir.other_members.push(PlainMember {
                        source: node_text(member, src).to_string(),
                        line: jui_line,
                    });
                }
            }
            "record_declaration"
            | "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "static_initializer"
            | "constructor_declaration" => {
                ir.other_members.push(PlainMember {
                    source: node_text(member, src).to_string(),
                    line: jui_line,
                });
            }
            _ => {}
        }
    }
    Ok(())
}

fn classify_field_declaration(
    field: Node<'_>,
    src: &str,
    line: usize,
    ir: &mut ScriptIr,
) -> Result<(), CompileError> {
    let java_type = field
        .child_by_field_name("type")
        .map(|n| node_text(n, src).trim().to_string())
        .unwrap_or_default();
    let boxed_type = box_java_type(&java_type);

    let mut declarators = Vec::new();
    let mut cursor = field.walk();
    for child in field.children(&mut cursor) {
        if child.kind() == "variable_declarator" {
            declarators.push(child);
        }
    }

    // Check if any declarator uses $state / $derived / $prop
    let mut handled_reactive = false;
    for decl in &declarators {
        let name = decl
            .child_by_field_name("name")
            .map(|n| node_text(n, src).trim().to_string())
            .unwrap_or_default();
        if let Some(val) = decl.child_by_field_name("value") {
            if let Some((rune, args)) = extract_rune_call(val, src) {
                match rune {
                    "$state" => {
                        if args.len() != 1 {
                            return Err(CompileError::at(
                                line,
                                1,
                                format!("$state(...) for `{name}` expects exactly 1 argument"),
                            ));
                        }
                        ir.states.push(StateField {
                            name,
                            java_type: java_type.clone(),
                            boxed_type: boxed_type.clone(),
                            init_expr: args[0].clone(),
                            line,
                        });
                        handled_reactive = true;
                        continue;
                    }
                    "$derived" => {
                        if args.len() != 1 {
                            return Err(CompileError::at(
                                line,
                                1,
                                format!("$derived(...) for `{name}` expects exactly 1 argument"),
                            ));
                        }
                        ir.deriveds.push(DerivedField {
                            name,
                            java_type: java_type.clone(),
                            boxed_type: boxed_type.clone(),
                            expr: args[0].clone(),
                            line,
                        });
                        handled_reactive = true;
                        continue;
                    }
                    "$prop" => {
                        if args.len() > 1 {
                            return Err(CompileError::at(
                                line,
                                1,
                                format!("$prop(...) for `{name}` expects 0 or 1 default argument"),
                            ));
                        }
                        ir.prop_types.insert(name.clone(), java_type.clone());
                        ir.props.push(PropField {
                            name,
                            java_type: java_type.clone(),
                            boxed_type: boxed_type.clone(),
                            default_expr: args.into_iter().next(),
                            line,
                            bindable: false,
                        });
                        handled_reactive = true;
                        continue;
                    }
                    "$bindable" => {
                        if args.len() > 1 {
                            return Err(CompileError::at(
                                line,
                                1,
                                format!(
                                    "$bindable(...) for `{name}` expects 0 or 1 default argument"
                                ),
                            ));
                        }
                        ir.prop_types.insert(name.clone(), java_type.clone());
                        ir.bindables.push(BindableField {
                            name,
                            java_type: java_type.clone(),
                            boxed_type: boxed_type.clone(),
                            default_expr: args.into_iter().next(),
                            line,
                        });
                        handled_reactive = true;
                        continue;
                    }
                    _ => {}
                }
            }
        }
    }

    if !handled_reactive {
        ir.plain_fields.push(PlainMember {
            source: node_text(field, src).to_string(),
            line,
        });
    }

    Ok(())
}

fn try_extract_mount_stmt_from_block(
    block: Node<'_>,
    src: &str,
    line: usize,
) -> Result<Option<(Option<EffectStmt>, MountStmt)>, CompileError> {
    let mut cursor = block.walk();
    let named_children: Vec<Node<'_>> = block
        .named_children(&mut cursor)
        .filter(|n| !matches!(n.kind(), "line_comment" | "block_comment"))
        .collect();

    if named_children.len() == 1 && named_children[0].kind() == "expression_statement" {
        let stmt = named_children[0];
        let mut c2 = stmt.walk();
        let maybe_expr = stmt
            .named_children(&mut c2)
            .find(|n| !matches!(n.kind(), "line_comment" | "block_comment"));
        if let Some(expr) = maybe_expr {
            if let Some((kind, args)) = extract_mount_call(expr, src) {
                let effect = match kind {
                    MountStmtKind::Effect | MountStmtKind::Pre | MountStmtKind::Root => {
                        if args.len() != 1 {
                            let rune = match kind {
                                MountStmtKind::Effect => "$effect",
                                MountStmtKind::Pre => "$effect.pre",
                                MountStmtKind::Root => "$effect.root",
                                _ => unreachable!(),
                            };
                            return Err(CompileError::at(
                                line,
                                1,
                                format!("{rune}(...) expects exactly 1 argument"),
                            ));
                        }
                        let effect_kind = match kind {
                            MountStmtKind::Effect => EffectKind::Effect,
                            MountStmtKind::Pre => EffectKind::Pre,
                            MountStmtKind::Root => EffectKind::Root,
                            _ => unreachable!(),
                        };
                        Some(EffectStmt {
                            lambda_expr: args[0].clone(),
                            line,
                            kind: effect_kind,
                        })
                    }
                    MountStmtKind::OnMount | MountStmtKind::OnDestroy => {
                        if args.len() != 1 {
                            let name = if kind == MountStmtKind::OnMount {
                                "onMount"
                            } else {
                                "onDestroy"
                            };
                            return Err(CompileError::at(
                                line,
                                1,
                                format!("{name}(...) expects exactly 1 argument"),
                            ));
                        }
                        None
                    }
                    MountStmtKind::ContextSet => {
                        if args.len() != 2 {
                            return Err(CompileError::at(
                                line,
                                1,
                                "Context.set(...) expects exactly 2 arguments (key, value)".to_string(),
                            ));
                        }
                        None
                    }
                };
                return Ok(Some((
                    effect,
                    MountStmt {
                        source: node_text(expr, src).trim().to_string(),
                        line,
                        kind,
                    },
                )));
            }
        }
    }
    Ok(None)
}

fn extract_mount_call(node: Node<'_>, src: &str) -> Option<(MountStmtKind, Vec<String>)> {
    if node.kind() != "method_invocation" {
        return None;
    }
    let name_node = node.child_by_field_name("name")?;
    let name = node_text(name_node, src);
    let args_node = node.child_by_field_name("arguments")?;
    let kind = match node.child_by_field_name("object") {
        None => match name {
            "$effect" => MountStmtKind::Effect,
            "onMount" => MountStmtKind::OnMount,
            "onDestroy" => MountStmtKind::OnDestroy,
            _ => return None,
        },
        Some(obj) => {
            if obj.kind() != "identifier" {
                return None;
            }
            let obj_name = node_text(obj, src);
            match (obj_name, name) {
                ("$effect", "pre") => MountStmtKind::Pre,
                ("$effect", "root") => MountStmtKind::Root,
                ("Lifecycle", "onMount") => MountStmtKind::OnMount,
                ("Lifecycle", "onDestroy") => MountStmtKind::OnDestroy,
                ("Context", "set") => MountStmtKind::ContextSet,
                _ => return None,
            }
        }
    };
    let mut args = Vec::new();
    let mut cursor = args_node.walk();
    for arg in args_node.named_children(&mut cursor) {
        if !matches!(arg.kind(), "line_comment" | "block_comment") {
            args.push(node_text(arg, src).trim().to_string());
        }
    }
    Some((kind, args))
}

fn extract_rune_call<'a>(node: Node<'_>, src: &'a str) -> Option<(&'a str, Vec<String>)> {
    if node.kind() != "method_invocation" {
        return None;
    }
    if node.child_by_field_name("object").is_some() {
        return None;
    }
    let name_node = node.child_by_field_name("name")?;
    let name = node_text(name_node, src);
    if !matches!(
        name,
        "$state" | "$derived" | "$prop" | "$bindable" | "$effect"
    ) {
        return None;
    }
    let args_node = node.child_by_field_name("arguments")?;
    let mut args = Vec::new();
    let mut cursor = args_node.walk();
    for arg in args_node.named_children(&mut cursor) {
        if !matches!(arg.kind(), "line_comment" | "block_comment") {
            args.push(node_text(arg, src).trim().to_string());
        }
    }
    Some((name, args))
}

fn map_row(row: usize, body_start_row: usize, script_start_line: usize) -> usize {
    if row >= body_start_row {
        script_start_line + (row - body_start_row)
    } else {
        script_start_line
    }
}

fn find_java_error(
    node: Node<'_>,
    src: &str,
    body_start_row: usize,
    script_start_line: usize,
) -> Option<CompileError> {
    if node.is_error() {
        let pos = node.start_position();
        let line = map_row(pos.row, body_start_row, script_start_line);
        let snippet = node_text(node, src).lines().next().unwrap_or("").trim();
        return Some(CompileError::at(
            line,
            pos.column + 1,
            format!("Java syntax error in <script> near `{snippet}`"),
        ));
    }
    if node.is_missing() {
        let pos = node.start_position();
        let line = map_row(pos.row, body_start_row, script_start_line);
        return Some(CompileError::at(
            line,
            pos.column + 1,
            format!("Missing `{}` in <script>", node.kind()),
        ));
    }
    if node.has_error() {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if let Some(err) = find_java_error(child, src, body_start_row, script_start_line) {
                return Some(err);
            }
        }
    }
    None
}

/// Comment- and string-aware pre-pass over `<script>`:
/// 1. Extracts top-level `package ...;` and `import ...;` declarations into `preamble`
///    (leaving equivalent newlines in `body` so line numbers remain 1:1).
/// 2. Wraps top-level `$effect(...);` statements in `{ $effect(...); }` so `tree-sitter-java`
///    parses them cleanly as instance initializers inside `class __JuiTmp { ... }`.
fn preprocess_script(src: &str) -> (String, String) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut preamble = String::new();
    let mut body = String::with_capacity(len + 16);

    let mut i = 0;
    let mut depth: usize = 0;
    let mut at_stmt_start = true;

    while i < len {
        // Handle whitespace
        if bytes[i].is_ascii_whitespace() {
            body.push(bytes[i] as char);
            i += 1;
            continue;
        }

        // Handle line comments
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            body.push_str(&src[start..i]);
            continue;
        }

        // Handle block comments
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            body.push_str(&src[start..i]);
            continue;
        }

        // Handle top-level statement keywords (`package`, `import`, `$effect`)
        if depth == 0 && at_stmt_start {
            if starts_with_keyword(src, i, "package") || starts_with_keyword(src, i, "import") {
                let start = i;
                let end = scan_until_semicolon(src, i);
                let stmt = &src[start..end];
                preamble.push_str(stmt);
                preamble.push('\n');
                // Preserve exact line count in body
                for b in stmt.bytes() {
                    if b == b'\n' {
                        body.push('\n');
                    }
                }
                i = end;
                at_stmt_start = true;
                continue;
            }

            if let Some(paren_idx) = top_level_mount_call_paren(src, i) {
                let start = i;
                let after_parens = scan_balanced_parens(src, paren_idx);
                let mut end = after_parens;
                while end < len && bytes[end].is_ascii_whitespace() {
                    end += 1;
                }
                let has_semi = end < len && bytes[end] == b';';
                if has_semi {
                    end += 1;
                } else {
                    end = after_parens;
                }
                let slice = &src[start..end];
                body.push('{');
                body.push_str(slice);
                if !has_semi {
                    body.push(';');
                }
                body.push('}');
                i = end;
                at_stmt_start = true;
                continue;
            }
        }

        // Handle text blocks `"""..."""`, string literals `"..."`, char literals `'...'`
        if i + 2 < len && bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
            let start = i;
            i = scan_text_block(src, i);
            body.push_str(&src[start..i]);
            at_stmt_start = false;
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let start = i;
            i = scan_quoted(src, i);
            body.push_str(&src[start..i]);
            at_stmt_start = false;
            continue;
        }

        let b = bytes[i];
        match b {
            b'{' | b'(' | b'[' => {
                depth += 1;
                at_stmt_start = false;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    at_stmt_start = true;
                }
            }
            b')' | b']' => {
                depth = depth.saturating_sub(1);
                at_stmt_start = false;
            }
            b';' => {
                if depth == 0 {
                    at_stmt_start = true;
                }
            }
            _ => {
                at_stmt_start = false;
            }
        }

        // Advance one UTF-8 char safely
        let ch = src[i..].chars().next().unwrap();
        body.push(ch);
        i += ch.len_utf8();
    }

    (preamble, body)
}

fn top_level_mount_call_paren(src: &str, i: usize) -> Option<usize> {
    let skip_ws = |mut j: usize| -> usize {
        while j < src.len() && src.as_bytes()[j].is_ascii_whitespace() {
            j += 1;
        }
        j
    };
    let dotted_call = |root: &str, methods: &[&str]| -> Option<usize> {
        if !starts_with_keyword(src, i, root) {
            return None;
        }
        let mut j = skip_ws(i + root.len());
        if j >= src.len() || src.as_bytes()[j] != b'.' {
            return None;
        }
        j = skip_ws(j + 1);
        for method in methods {
            if starts_with_keyword(src, j, method) {
                let k = skip_ws(j + method.len());
                if k < src.len() && src.as_bytes()[k] == b'(' {
                    return Some(k);
                }
            }
        }
        None
    };

    if starts_with_keyword(src, i, "$effect") {
        let mut j = skip_ws(i + "$effect".len());
        if j < src.len() && src.as_bytes()[j] == b'(' {
            return Some(j);
        }
        if j < src.len() && src.as_bytes()[j] == b'.' {
            j = skip_ws(j + 1);
            for alias in ["pre", "root"] {
                if starts_with_keyword(src, j, alias) {
                    let k = skip_ws(j + alias.len());
                    if k < src.len() && src.as_bytes()[k] == b'(' {
                        return Some(k);
                    }
                }
            }
        }
        return None;
    }

    for bare in ["onMount", "onDestroy"] {
        if starts_with_keyword(src, i, bare) {
            let j = skip_ws(i + bare.len());
            if j < src.len() && src.as_bytes()[j] == b'(' {
                return Some(j);
            }
        }
    }
    if let Some(paren) = dotted_call("Lifecycle", &["onMount", "onDestroy"]) {
        return Some(paren);
    }
    if let Some(paren) = dotted_call("Context", &["set"]) {
        return Some(paren);
    }
    None
}

fn starts_with_keyword(src: &str, pos: usize, kw: &str) -> bool {
    if !src[pos..].starts_with(kw) {
        return false;
    }
    let after = pos + kw.len();
    if after >= src.len() {
        return true;
    }
    let next = src[after..].chars().next().unwrap();
    !(next.is_ascii_alphanumeric() || next == '_' || next == '$')
}

fn scan_quoted(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn scan_text_block(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + 3;
    while i + 2 < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
            return i + 3;
        }
        i += 1;
    }
    bytes.len()
}

fn scan_until_semicolon(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            i = scan_quoted(src, i);
            continue;
        }
        if bytes[i] == b';' {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn scan_balanced_parens(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start;
    let mut depth = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if i + 2 < bytes.len() && bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"'
        {
            i = scan_text_block(src, i);
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            i = scan_quoted(src, i);
            continue;
        }
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

// ============================================================================
// AST-Aware Java Expression / Method Rewriter
// ============================================================================

/// Returns true if `expr` parses in `tree-sitter-java` as a top-level lambda expression
/// or method reference (ignoring outer parentheses).
pub fn is_lambda_or_method_ref(expr: &str) -> bool {
    let wrapped = format!("class __E {{ Object __x = {expr}; }}");
    let Ok(mut parser) = new_java_parser() else {
        return false;
    };
    let Some(tree) = parser.parse(&wrapped, None) else {
        return false;
    };
    let Some(val_node) = find_wrapped_expr_node(tree.root_node()) else {
        return false;
    };
    let mut cur = val_node;
    while cur.kind() == "parenthesized_expression" {
        let mut cursor = cur.walk();
        let next_inner = cur.named_children(&mut cursor).next();
        if let Some(inner) = next_inner {
            cur = inner;
        } else {
            break;
        }
    }
    matches!(cur.kind(), "lambda_expression" | "method_reference")
}

/// Rewrites a Java expression (including lambdas, assignments, updates, interpolations)
/// using `tree-sitter-java`, respecting local variable/parameter shadowing.
pub fn rewrite_expression(expr: &str, env: &RewriteEnv) -> Result<String, CompileError> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let wrapped = format!("class __E {{ Object __x = {trimmed}; }}");
    let mut parser = new_java_parser()?;
    let tree = parser
        .parse(&wrapped, None)
        .ok_or_else(|| CompileError::new(format!("Failed to parse Java expression `{trimmed}`")))?;

    let root = tree.root_node();
    if root.has_error() {
        return Err(CompileError::new(format!(
            "Invalid Java expression: `{trimmed}`"
        )));
    }

    let expr_node = find_wrapped_expr_node(root).ok_or_else(|| {
        CompileError::new(format!(
            "Could not locate expression node for `{trimmed}`"
        ))
    })?;

    let mut scopes: Vec<HashSet<String>> = Vec::new();
    Ok(rewrite_node(expr_node, &wrapped, env, &mut scopes))
}

/// Rewrites a Java method declaration using `tree-sitter-java`, preserving its signature and
/// respecting parameter & local variable shadowing throughout its body.
pub fn rewrite_method(method_src: &str, env: &RewriteEnv) -> Result<String, CompileError> {
    let wrapped = format!("class __M {{\n{method_src}\n}}");
    let mut parser = new_java_parser()?;
    let tree = parser
        .parse(&wrapped, None)
        .ok_or_else(|| CompileError::new("Failed to parse Java method declaration"))?;

    let root = tree.root_node();
    if root.has_error() {
        return Err(CompileError::new("Invalid Java syntax in method declaration"));
    }

    let method_node = find_first_kind(root, "method_declaration").ok_or_else(|| {
        CompileError::new("Could not locate method_declaration node")
    })?;

    let mut scopes: Vec<HashSet<String>> = Vec::new();
    Ok(rewrite_node(method_node, &wrapped, env, &mut scopes))
}

fn find_wrapped_expr_node(root: Node<'_>) -> Option<Node<'_>> {
    let decl = find_first_kind(root, "variable_declarator")?;
    decl.child_by_field_name("value")
}

fn find_first_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    if node.kind() == kind {
        return Some(node);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if let Some(found) = find_first_kind(child, kind) {
            return Some(found);
        }
    }
    None
}

fn is_shadowed(name: &str, scopes: &[HashSet<String>]) -> bool {
    scopes.iter().rev().any(|s| s.contains(name))
}

/// If `target` refers to a writable `$state` or `$bindable` field (either bare unshadowed
/// `x` or `this.x`), returns `Some(field_name)`.
fn target_state_field<'a>(
    node: Node<'_>,
    src: &'a str,
    env: &RewriteEnv,
    scopes: &[HashSet<String>],
) -> Option<&'a str> {
    match node.kind() {
        "identifier" => {
            let name = node_text(node, src);
            if !is_shadowed(name, scopes)
                && !env.plain_renames.contains_key(name)
                && !env.has_template_binding(name)
                && (env.state_fields.contains(name) || env.bindable_fields.contains(name))
            {
                Some(name)
            } else {
                None
            }
        }
        "field_access" => {
            let obj = node.child_by_field_name("object")?;
            let field = node.child_by_field_name("field")?;
            if obj.kind() == "this" {
                let name = node_text(field, src);
                if env.state_fields.contains(name) || env.bindable_fields.contains(name) {
                    return Some(name);
                }
            }
            None
        }
        "parenthesized_expression" => {
            let mut cursor = node.walk();
            let inner = node.named_children(&mut cursor).next()?;
            target_state_field(inner, src, env, scopes)
        }
        _ => None,
    }
}

fn rewrite_node(
    node: Node<'_>,
    src: &str,
    env: &RewriteEnv,
    scopes: &mut Vec<HashSet<String>>,
) -> String {
    match node.kind() {
        // ---- Writes to $state ----
        "assignment_expression" => {
            if let (Some(left), Some(op), Some(right)) = (
                node.child_by_field_name("left"),
                node.child_by_field_name("operator"),
                node.child_by_field_name("right"),
            ) {
                if let Some(state_name) = target_state_field(left, src, env, scopes) {
                    let rhs = rewrite_node(right, src, env, scopes);
                    let op_text = node_text(op, src);
                    return match op_text {
                        "=" => format!("this.{state_name}.set({rhs})"),
                        "+=" => format!("this.{state_name}.update(__v -> __v + ({rhs}))"),
                        "-=" => format!("this.{state_name}.update(__v -> __v - ({rhs}))"),
                        "*=" => format!("this.{state_name}.update(__v -> __v * ({rhs}))"),
                        "/=" => format!("this.{state_name}.update(__v -> __v / ({rhs}))"),
                        "%=" => format!("this.{state_name}.update(__v -> __v % ({rhs}))"),
                        "&=" => format!("this.{state_name}.update(__v -> __v & ({rhs}))"),
                        "|=" => format!("this.{state_name}.update(__v -> __v | ({rhs}))"),
                        "^=" => format!("this.{state_name}.update(__v -> __v ^ ({rhs}))"),
                        "<<=" => format!("this.{state_name}.update(__v -> __v << ({rhs}))"),
                        ">>=" => format!("this.{state_name}.update(__v -> __v >> ({rhs}))"),
                        ">>>=" => format!("this.{state_name}.update(__v -> __v >>> ({rhs}))"),
                        _ => rewrite_children(node, src, env, scopes),
                    };
                }
            }
            rewrite_children(node, src, env, scopes)
        }

        "update_expression" => {
            let mut operand: Option<Node<'_>> = None;
            let mut op_text: Option<&str> = None;
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                let text = node_text(child, src);
                if text == "++" || text == "--" {
                    op_text = Some(text);
                } else if child.is_named() {
                    operand = Some(child);
                }
            }
            if let (Some(op_node), Some(op)) = (operand, op_text) {
                if let Some(state_name) = target_state_field(op_node, src, env, scopes) {
                    return match op {
                        "++" => format!("this.{state_name}.update(__v -> __v + 1)"),
                        "--" => format!("this.{state_name}.update(__v -> __v - 1)"),
                        _ => unreachable!(),
                    };
                }
            }
            rewrite_children(node, src, env, scopes)
        }

        // ---- Member access & calls (must NOT rewrite member/method names) ----
        "field_access" => {
            if let (Some(obj), Some(field)) = (
                node.child_by_field_name("object"),
                node.child_by_field_name("field"),
            ) {
                if obj.kind() == "this" {
                    let field_name = node_text(field, src);
                    if env.state_fields.contains(field_name)
                        || env.derived_fields.contains(field_name)
                        || env.prop_fields.contains(field_name)
                        || env.bindable_fields.contains(field_name)
                    {
                        return format!("this.{field_name}.get()");
                    }
                    return node_text(node, src).to_string();
                }
                // Rewrite ONLY the object receiver; keep `.field` untouched
                let mut out = String::new();
                let mut last_end = node.start_byte();
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    out.push_str(&src[last_end..child.start_byte()]);
                    if child.id() == obj.id() {
                        out.push_str(&rewrite_node(child, src, env, scopes));
                    } else {
                        out.push_str(node_text(child, src));
                    }
                    last_end = child.end_byte();
                }
                out.push_str(&src[last_end..node.end_byte()]);
                return out;
            }
            rewrite_children(node, src, env, scopes)
        }

        "method_invocation" => {
            let obj = node.child_by_field_name("object");
            let name = node.child_by_field_name("name");
            let args = node.child_by_field_name("arguments");

            // Rewrite `$effect.pre(...)` / `$effect.root(...)` to their Signal runtime APIs.
            if let (Some(obj_node), Some(name_node), Some(args_node)) = (obj, name, args) {
                if obj_node.kind() == "identifier" && node_text(obj_node, src) == "$effect" {
                    let mapped = match node_text(name_node, src) {
                        "pre" => Some("Signal.effectPre"),
                        "root" => Some("Signal.effectRoot"),
                        _ => None,
                    };
                    if let Some(mapped) = mapped {
                        let rewritten_args = rewrite_node(args_node, src, env, scopes);
                        return format!("{mapped}{rewritten_args}");
                    }
                }
            }

            // Rewrite bare `$effect(...)` calls inside methods/blocks to `Signal.effect(...)`
            let is_effect_call = obj.is_none()
                && name.map(|n| node_text(n, src) == "$effect").unwrap_or(false);

            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if is_effect_call && name.map(|n| n.id() == child.id()).unwrap_or(false) {
                    out.push_str("Signal.effect");
                } else if name.map(|n| n.id() == child.id()).unwrap_or(false) {
                    // Never rewrite method names!
                    out.push_str(node_text(child, src));
                } else if obj.map(|o| o.id() == child.id()).unwrap_or(false)
                    || args.map(|a| a.id() == child.id()).unwrap_or(false)
                {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                } else {
                    out.push_str(node_text(child, src));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            out
        }

        "method_reference" => {
            // Rewrite receiver before `::`, keep method name after `::` untouched
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut seen_double_colon = false;
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if node_text(child, src) == "::" {
                    seen_double_colon = true;
                    out.push_str("::");
                } else if !seen_double_colon {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                } else {
                    out.push_str(node_text(child, src));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            out
        }

        // ---- Scope-introducing constructs ----
        "block" => {
            scopes.push(HashSet::new());
            let out = rewrite_children(node, src, env, scopes);
            scopes.pop();
            out
        }

        "method_declaration" | "constructor_declaration" => {
            scopes.push(HashSet::new());
            if let Some(params) = node.child_by_field_name("parameters") {
                if let Some(top) = scopes.last_mut() {
                    collect_param_names(params, src, top);
                }
            }
            let body_id = node.child_by_field_name("body").map(|b| b.id());
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if body_id == Some(child.id()) {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                } else {
                    out.push_str(node_text(child, src));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            scopes.pop();
            out
        }

        "lambda_expression" => {
            scopes.push(HashSet::new());
            if let Some(params) = node.child_by_field_name("parameters") {
                if let Some(top) = scopes.last_mut() {
                    collect_param_names(params, src, top);
                }
            }
            let body_id = node.child_by_field_name("body").map(|b| b.id());
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if body_id == Some(child.id()) {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                } else {
                    out.push_str(node_text(child, src));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            scopes.pop();
            out
        }

        "local_variable_declaration" => {
            // Rewrite each declarator's initializer BEFORE adding the declared variable to scope
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if child.kind() == "variable_declarator" {
                    out.push_str(&rewrite_variable_declarator(child, src, env, scopes));
                } else {
                    out.push_str(node_text(child, src));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            out
        }

        "for_statement" => {
            scopes.push(HashSet::new());
            let out = rewrite_children(node, src, env, scopes);
            scopes.pop();
            out
        }

        "enhanced_for_statement" => {
            scopes.push(HashSet::new());
            let name_node = node.child_by_field_name("name");
            let value_node = node.child_by_field_name("value");
            let body_node = node.child_by_field_name("body");

            // Note: in Java source order, `name` appears BEFORE `value`,
            // so we must NOT insert `name` into scope until AFTER `value` is rewritten!
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if name_node.map(|n| n.id() == child.id()).unwrap_or(false) {
                    out.push_str(node_text(child, src));
                } else if value_node.map(|v| v.id() == child.id()).unwrap_or(false) {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                    if let Some(nn) = name_node {
                        if let Some(top) = scopes.last_mut() {
                            top.insert(node_text(nn, src).to_string());
                        }
                    }
                } else if body_node.map(|b| b.id() == child.id()).unwrap_or(false) {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                } else {
                    out.push_str(node_text(child, src));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            scopes.pop();
            out
        }

        "catch_clause" => {
            scopes.push(HashSet::new());
            let mut cursor = node.walk();
            let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
            for child in &children {
                if child.kind() == "catch_formal_parameter" {
                    if let Some(name) = child.child_by_field_name("name") {
                        if let Some(top) = scopes.last_mut() {
                            top.insert(node_text(name, src).to_string());
                        }
                    }
                }
            }
            let mut out = String::new();
            let mut last_end = node.start_byte();
            for child in children {
                out.push_str(&src[last_end..child.start_byte()]);
                if child.kind() == "catch_formal_parameter" {
                    out.push_str(node_text(child, src));
                } else {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            scopes.pop();
            out
        }

        "try_with_resources_statement" => {
            scopes.push(HashSet::new());
            let out = rewrite_children(node, src, env, scopes);
            scopes.pop();
            out
        }

        "resource" => {
            let name_node = node.child_by_field_name("name");
            let value_node = node.child_by_field_name("value");
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if name_node.map(|n| n.id() == child.id()).unwrap_or(false) {
                    out.push_str(node_text(child, src));
                } else if value_node.map(|v| v.id() == child.id()).unwrap_or(false) {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                } else {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            if let Some(nn) = name_node {
                if let Some(top) = scopes.last_mut() {
                    top.insert(node_text(nn, src).to_string());
                }
            }
            out
        }

        "instanceof_expression" => {
            let name_node = node.child_by_field_name("name");
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if name_node.map(|n| n.id() == child.id()).unwrap_or(false) {
                    out.push_str(node_text(child, src));
                    if let Some(top) = scopes.last_mut() {
                        top.insert(node_text(child, src).to_string());
                    }
                } else {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            out
        }

        // Do not rewrite break/continue/labeled statement label names
        "break_statement" | "continue_statement" => node_text(node, src).to_string(),
        "labeled_statement" => {
            let mut out = String::new();
            let mut last_end = node.start_byte();
            let mut skipped_label = false;
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&src[last_end..child.start_byte()]);
                if !skipped_label && child.kind() == "identifier" {
                    skipped_label = true;
                    out.push_str(node_text(child, src));
                } else {
                    out.push_str(&rewrite_node(child, src, env, scopes));
                }
                last_end = child.end_byte();
            }
            out.push_str(&src[last_end..node.end_byte()]);
            out
        }

        // ---- Bare identifier read ----
        "identifier" => {
            let name = node_text(node, src);
            if is_shadowed(name, scopes) {
                name.to_string()
            } else if let Some(renamed) = env.plain_renames.get(name) {
                renamed.clone()
            } else if let Some(each_var) = env.each_vars.get(name) {
                format!("{each_var}.get()")
            } else if let Some(snippet_var) = env.snippet_vars.get(name) {
                snippet_var.clone()
            } else if let Some(snippet_param) = env.snippet_params.get(name) {
                format!("{snippet_param}.get()")
            } else if let Some(const_var) = env.const_vars.get(name) {
                format!("{const_var}.get()")
            } else if env.state_fields.contains(name)
                || env.derived_fields.contains(name)
                || env.prop_fields.contains(name)
                || env.bindable_fields.contains(name)
            {
                format!("this.{name}.get()")
            } else {
                name.to_string()
            }
        }

        // ---- Default: recursively rewrite children preserving exact whitespace/comments ----
        _ => rewrite_children(node, src, env, scopes),
    }
}

fn rewrite_variable_declarator(
    decl: Node<'_>,
    src: &str,
    env: &RewriteEnv,
    scopes: &mut Vec<HashSet<String>>,
) -> String {
    let name_node = decl.child_by_field_name("name");
    let value_node = decl.child_by_field_name("value");

    let mut out = String::new();
    let mut last_end = decl.start_byte();
    let mut cursor = decl.walk();
    for child in decl.children(&mut cursor) {
        out.push_str(&src[last_end..child.start_byte()]);
        if name_node.map(|n| n.id() == child.id()).unwrap_or(false) {
            out.push_str(node_text(child, src));
        } else if value_node.map(|v| v.id() == child.id()).unwrap_or(false) {
            out.push_str(&rewrite_node(child, src, env, scopes));
        } else {
            out.push_str(node_text(child, src));
        }
        last_end = child.end_byte();
    }
    out.push_str(&src[last_end..decl.end_byte()]);

    if let Some(nn) = name_node {
        if let Some(top) = scopes.last_mut() {
            top.insert(node_text(nn, src).to_string());
        }
    }
    out
}

fn rewrite_children(
    node: Node<'_>,
    src: &str,
    env: &RewriteEnv,
    scopes: &mut Vec<HashSet<String>>,
) -> String {
    if node.child_count() == 0 {
        return node_text(node, src).to_string();
    }
    let mut out = String::new();
    let mut last_end = node.start_byte();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        out.push_str(&src[last_end..child.start_byte()]);
        out.push_str(&rewrite_node(child, src, env, scopes));
        last_end = child.end_byte();
    }
    out.push_str(&src[last_end..node.end_byte()]);
    out
}

fn collect_param_names(node: Node<'_>, src: &str, out: &mut HashSet<String>) {
    match node.kind() {
        "identifier" => {
            out.insert(node_text(node, src).to_string());
        }
        "formal_parameter" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.insert(node_text(name, src).to_string());
            }
        }
        "spread_parameter" => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if child.kind() == "variable_declarator" {
                    if let Some(name) = child.child_by_field_name("name") {
                        out.insert(node_text(name, src).to_string());
                    }
                }
            }
        }
        "formal_parameters" | "inferred_parameters" => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                collect_param_names(child, src, out);
            }
        }
        _ => {}
    }
}

fn node_text<'a>(node: Node<'_>, src: &'a str) -> &'a str {
    &src[node.byte_range()]
}
