use tree_sitter::{Node, Parser};

use crate::ast::{
    AttrValue, AttributeNode, AwaitBlockNode, CompileError, ConstTagNode, EachBlockNode,
    ElementNode, ElseIfBranch, IfBlockNode, KeyBlockNode, MarkupNode, ParsedDocument, RawBlock,
    RenderTagNode, SnippetBlockNode, SnippetParam,
};

pub fn parse_jui(source: &str) -> Result<ParsedDocument, CompileError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_jui::LANGUAGE.into())
        .map_err(|e| CompileError::new(format!("Failed to load tree-sitter-jui language: {e}")))?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| CompileError::new("Failed to parse .jui source"))?;

    let root = tree.root_node();
    if let Some(err) = find_syntax_error(root, source) {
        return Err(err);
    }

    let mut script: Option<RawBlock> = None;
    let mut styles: Vec<RawBlock> = Vec::new();
    let mut markup: Vec<MarkupNode> = Vec::new();

    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        match child.kind() {
            "script_element" => {
                if script.is_some() {
                    let pos = child.start_position();
                    return Err(CompileError::at(
                        pos.row + 1,
                        pos.column + 1,
                        "Multiple <script> blocks in a single .jui component are not supported",
                    ));
                }
                if let Some(raw) = find_child_by_kind(child, "raw_text") {
                    script = Some(RawBlock {
                        text: node_text(raw, source).to_string(),
                        start_line: raw.start_position().row + 1,
                    });
                } else {
                    script = Some(RawBlock {
                        text: String::new(),
                        start_line: child.start_position().row + 1,
                    });
                }
            }
            "style_element" => {
                if let Some(raw) = find_child_by_kind(child, "raw_text") {
                    styles.push(RawBlock {
                        text: node_text(raw, source).to_string(),
                        start_line: raw.start_position().row + 1,
                    });
                }
            }
            _ => {
                if let Some(node) = lower_markup_node(child, source)? {
                    markup.push(node);
                }
            }
        }
    }

    Ok(ParsedDocument {
        script,
        styles,
        markup,
    })
}

fn find_syntax_error(node: Node<'_>, source: &str) -> Option<CompileError> {
    if node.is_error() {
        let pos = node.start_position();
        let snippet = node_text(node, source)
            .lines()
            .next()
            .unwrap_or("")
            .trim();
        let msg = if snippet.is_empty() {
            "Syntax error in .jui template".to_string()
        } else {
            format!("Syntax error near `{snippet}`")
        };
        return Some(CompileError::at(pos.row + 1, pos.column + 1, msg));
    }
    if node.is_missing() {
        let pos = node.start_position();
        return Some(CompileError::at(
            pos.row + 1,
            pos.column + 1,
            format!("Missing expected syntax token `{}`", node.kind()),
        ));
    }

    if node.has_error() {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if let Some(err) = find_syntax_error(child, source) {
                return Some(err);
            }
        }
    }
    None
}

fn lower_markup_node(node: Node<'_>, source: &str) -> Result<Option<MarkupNode>, CompileError> {
    match node.kind() {
        "comment" => Ok(None),
        "text" => {
            let raw = node_text(node, source);
            match normalize_text(raw) {
                Some(content) => Ok(Some(MarkupNode::Text {
                    content,
                    line: node.start_position().row + 1,
                })),
                None => Ok(None),
            }
        }
        "interpolation" => {
            let raw_expr = find_child_by_kind(node, "raw_expression").ok_or_else(|| {
                let pos = node.start_position();
                CompileError::at(
                    pos.row + 1,
                    pos.column + 1,
                    "Interpolation is missing an expression",
                )
            })?;
            Ok(Some(MarkupNode::Interpolation {
                expr: node_text(raw_expr, source).trim().to_string(),
                line: node.start_position().row + 1,
            }))
        }
        "element" => Ok(Some(MarkupNode::Element(lower_element(node, source)?))),
        "if_block" => Ok(Some(MarkupNode::IfBlock(lower_if_block(node, source)?))),
        "each_block" => Ok(Some(MarkupNode::EachBlock(lower_each_block(node, source)?))),
        "await_block" => Ok(Some(MarkupNode::AwaitBlock(lower_await_block(node, source)?))),
        "key_block" => Ok(Some(MarkupNode::KeyBlock(lower_key_block(node, source)?))),
        "snippet_block" => Ok(Some(MarkupNode::SnippetBlock(lower_snippet_block(node, source)?))),
        "render_tag" => Ok(Some(MarkupNode::RenderTag(lower_render_tag(node, source)?))),
        "const_tag" => Ok(Some(MarkupNode::ConstTag(lower_const_tag(node, source)?))),
        "script_element" | "style_element" => {
            let pos = node.start_position();
            Err(CompileError::at(
                pos.row + 1,
                pos.column + 1,
                format!("`<{}>` must appear at the top level of a .jui component", node.kind()),
            ))
        }
        _ => Ok(None),
    }
}

fn lower_element(node: Node<'_>, source: &str) -> Result<ElementNode, CompileError> {
    let line = node.start_position().row + 1;
    let mut cursor = node.walk();
    let children_nodes: Vec<Node<'_>> = node.children(&mut cursor).collect();

    if let Some(self_closing) = children_nodes.iter().find(|n| n.kind() == "self_closing_tag") {
        let tag_name = self_closing
            .child_by_field_name("name")
            .map(|n| node_text(n, source).to_string())
            .ok_or_else(|| CompileError::at(line, 1, "Element missing tag name"))?;
        let attributes = extract_attributes(*self_closing, source)?;
        return Ok(ElementNode {
            tag_name,
            attributes,
            children: Vec::new(),
            line,
        });
    }

    let start_tag = children_nodes
        .iter()
        .find(|n| n.kind() == "start_tag")
        .copied()
        .ok_or_else(|| CompileError::at(line, 1, "Element missing start tag"))?;

    let tag_name = start_tag
        .child_by_field_name("name")
        .map(|n| node_text(n, source).to_string())
        .ok_or_else(|| CompileError::at(line, 1, "Element start tag missing name"))?;

    if let Some(end_tag) = children_nodes.iter().find(|n| n.kind() == "end_tag") {
        if let Some(end_name_node) = end_tag.child_by_field_name("name") {
            let end_name = node_text(end_name_node, source);
            if end_name != tag_name {
                let pos = end_tag.start_position();
                return Err(CompileError::at(
                    pos.row + 1,
                    pos.column + 1,
                    format!("Mismatched closing tag `</{end_name}>` for `<{tag_name}>`"),
                ));
            }
        }
    }

    let attributes = extract_attributes(start_tag, source)?;
    let mut body = Vec::new();
    for child in children_nodes {
        if matches!(child.kind(), "start_tag" | "end_tag" | "self_closing_tag") {
            continue;
        }
        if let Some(m) = lower_markup_node(child, source)? {
            body.push(m);
        }
    }

    Ok(ElementNode {
        tag_name,
        attributes,
        children: body,
        line,
    })
}

fn extract_attributes(tag_node: Node<'_>, source: &str) -> Result<Vec<AttributeNode>, CompileError> {
    let mut attrs = Vec::new();
    let mut cursor = tag_node.walk();
    for child in tag_node.children(&mut cursor) {
        if child.kind() != "attribute" {
            continue;
        }
        let line = child.start_position().row + 1;
        let name = child
            .child_by_field_name("name")
            .map(|n| node_text(n, source).to_string())
            .ok_or_else(|| CompileError::at(line, 1, "Attribute missing name"))?;

        let value = match child.child_by_field_name("value") {
            None => AttrValue::BoolTrue,
            Some(val_node) => match val_node.kind() {
                "quoted_attribute_value" => {
                    let text = find_child_by_kind(val_node, "attribute_value")
                        .map(|n| node_text(n, source).to_string())
                        .unwrap_or_default();
                    AttrValue::Static(text)
                }
                "expression" => {
                    let expr = find_child_by_kind(val_node, "raw_expression")
                        .map(|n| node_text(n, source).trim().to_string())
                        .unwrap_or_default();
                    AttrValue::Expr(expr)
                }
                other => {
                    let pos = val_node.start_position();
                    return Err(CompileError::at(
                        pos.row + 1,
                        pos.column + 1,
                        format!("Unexpected attribute value node `{other}`"),
                    ));
                }
            },
        };

        attrs.push(AttributeNode { name, value, line });
    }
    Ok(attrs)
}

fn lower_if_block(node: Node<'_>, source: &str) -> Result<IfBlockNode, CompileError> {
    let line = node.start_position().row + 1;
    let mut condition = String::new();
    let mut then_body = Vec::new();
    let mut else_ifs = Vec::new();
    let mut else_body = None;

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "if_start" => {
                let cond_node = child.child_by_field_name("condition").ok_or_else(|| {
                    CompileError::at(line, 1, "{#if} block missing condition expression")
                })?;
                condition = node_text(cond_node, source).trim().to_string();
            }
            "else_if_clause" => {
                let branch_line = child.start_position().row + 1;
                let cond_node = child.child_by_field_name("condition").ok_or_else(|| {
                    CompileError::at(branch_line, 1, "{:else if} clause missing condition")
                })?;
                let branch_cond = node_text(cond_node, source).trim().to_string();
                let mut branch_body = Vec::new();
                let mut c2 = child.walk();
                for sub in child.children(&mut c2) {
                    if sub.id() == cond_node.id() {
                        continue;
                    }
                    if let Some(m) = lower_markup_node(sub, source)? {
                        branch_body.push(m);
                    }
                }
                else_ifs.push(ElseIfBranch {
                    condition: branch_cond,
                    line: branch_line,
                    body: branch_body,
                });
            }
            "else_clause" => {
                let mut body = Vec::new();
                let mut c2 = child.walk();
                for sub in child.children(&mut c2) {
                    if let Some(m) = lower_markup_node(sub, source)? {
                        body.push(m);
                    }
                }
                else_body = Some(body);
            }
            "if_end" => {}
            _ => {
                if let Some(m) = lower_markup_node(child, source)? {
                    then_body.push(m);
                }
            }
        }
    }

    Ok(IfBlockNode {
        condition,
        line,
        then_body,
        else_ifs,
        else_body,
    })
}

fn lower_each_block(node: Node<'_>, source: &str) -> Result<EachBlockNode, CompileError> {
    let line = node.start_position().row + 1;
    let mut iterable = String::new();
    let mut binding = String::new();
    let mut index = None;
    let mut key = None;
    let mut body = Vec::new();
    let mut else_body = None;

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "each_start" => {
                iterable = child
                    .child_by_field_name("iterable")
                    .map(|n| node_text(n, source).trim().to_string())
                    .ok_or_else(|| CompileError::at(line, 1, "{#each} missing iterable expression"))?;
                binding = child
                    .child_by_field_name("binding")
                    .map(|n| node_text(n, source).trim().to_string())
                    .ok_or_else(|| CompileError::at(line, 1, "{#each} missing binding identifier"))?;
                index = child
                    .child_by_field_name("index")
                    .map(|n| node_text(n, source).trim().to_string());
                key = child
                    .child_by_field_name("key")
                    .map(|n| node_text(n, source).trim().to_string());
            }
            "each_end" => {}
            "else_clause" => {
                let mut branch_body = Vec::new();
                let mut c2 = child.walk();
                for sub in child.children(&mut c2) {
                    if let Some(m) = lower_markup_node(sub, source)? {
                        branch_body.push(m);
                    }
                }
                else_body = Some(branch_body);
            }
            _ => {
                if let Some(m) = lower_markup_node(child, source)? {
                    body.push(m);
                }
            }
        }
    }

    Ok(EachBlockNode {
        iterable,
        binding,
        index,
        key,
        line,
        body,
        else_body,
    })
}

fn lower_await_block(node: Node<'_>, source: &str) -> Result<AwaitBlockNode, CompileError> {
    let line = node.start_position().row + 1;
    let await_start = find_child_by_kind(node, "await_start")
        .ok_or_else(|| CompileError::at(line, 1, "{#await} block missing start tag"))?;
    let future = await_start
        .child_by_field_name("future")
        .map(|n| node_text(n, source).trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CompileError::at(line, 1, "{#await} block missing future expression"))?;
    let shorthand_then = await_start
        .child_by_field_name("then_binding")
        .map(|n| node_text(n, source).trim().to_string());
    let shorthand_catch = await_start
        .child_by_field_name("catch_binding")
        .map(|n| node_text(n, source).trim().to_string());

    let mut top_nodes: Vec<MarkupNode> = Vec::new();
    let mut explicit_then: Option<(String, Vec<MarkupNode>)> = None;
    let mut explicit_catch: Option<(String, Vec<MarkupNode>)> = None;

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "await_start" | "await_end" => {}
            "await_then_clause" | "await_catch_clause" => {
                let binding_node = child.child_by_field_name("binding").ok_or_else(|| {
                    CompileError::at(
                        child.start_position().row + 1,
                        1,
                        "await clause missing binding identifier",
                    )
                })?;
                let binding = node_text(binding_node, source).trim().to_string();
                let mut body = Vec::new();
                let mut c2 = child.walk();
                for sub in child.children(&mut c2) {
                    if sub.id() == binding_node.id() {
                        continue;
                    }
                    if let Some(m) = lower_markup_node(sub, source)? {
                        body.push(m);
                    }
                }
                if child.kind() == "await_then_clause" {
                    explicit_then = Some((binding, body));
                } else {
                    explicit_catch = Some((binding, body));
                }
            }
            _ => {
                if let Some(m) = lower_markup_node(child, source)? {
                    top_nodes.push(m);
                }
            }
        }
    }

    if shorthand_then.is_some() && explicit_then.is_some() {
        return Err(CompileError::at(
            line,
            1,
            "{#await ... then ...} cannot also have an explicit {:then} clause",
        ));
    }
    if shorthand_catch.is_some() && explicit_catch.is_some() {
        return Err(CompileError::at(
            line,
            1,
            "{#await ... catch ...} cannot also have an explicit {:catch} clause",
        ));
    }

    let (pending_body, then_binding, then_body, catch_binding, catch_body) =
        if let Some(then_name) = shorthand_then {
            let catch = explicit_catch;
            (
                None,
                Some(then_name),
                Some(top_nodes),
                catch.as_ref().map(|(name, _)| name.clone()),
                catch.map(|(_, body)| body),
            )
        } else if let Some(catch_name) = shorthand_catch {
            let then = explicit_then;
            (
                None,
                then.as_ref().map(|(name, _)| name.clone()),
                then.map(|(_, body)| body),
                Some(catch_name),
                Some(top_nodes),
            )
        } else {
            let then = explicit_then;
            let catch = explicit_catch;
            (
                Some(top_nodes),
                then.as_ref().map(|(name, _)| name.clone()),
                then.map(|(_, body)| body),
                catch.as_ref().map(|(name, _)| name.clone()),
                catch.map(|(_, body)| body),
            )
        };

    Ok(AwaitBlockNode {
        future,
        line,
        pending_body,
        then_binding,
        then_body,
        catch_binding,
        catch_body,
    })
}

fn lower_key_block(node: Node<'_>, source: &str) -> Result<KeyBlockNode, CompileError> {
    let line = node.start_position().row + 1;
    let mut expression = String::new();
    let mut body = Vec::new();

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "key_start" => {
                expression = child
                    .child_by_field_name("expression")
                    .map(|n| node_text(n, source).trim().to_string())
                    .ok_or_else(|| {
                        CompileError::at(line, 1, "{#key} block missing key expression")
                    })?;
            }
            "key_end" => {}
            _ => {
                if let Some(m) = lower_markup_node(child, source)? {
                    body.push(m);
                }
            }
        }
    }

    Ok(KeyBlockNode {
        expression,
        line,
        body,
    })
}

fn lower_snippet_block(node: Node<'_>, source: &str) -> Result<SnippetBlockNode, CompileError> {
    let line = node.start_position().row + 1;
    let mut name = String::new();
    let mut params = Vec::new();
    let mut body = Vec::new();
    let mut saw_start = false;

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "snippet_start" => {
                saw_start = true;
                name = child
                    .child_by_field_name("name")
                    .map(|n| node_text(n, source).trim().to_string())
                    .ok_or_else(|| CompileError::at(line, 1, "{#snippet} missing snippet name"))?;
                let mut pc = child.walk();
                for part in child.children(&mut pc) {
                    if part.kind() != "snippet_param" {
                        continue;
                    }
                    let param_line = part.start_position().row + 1;
                    let type_name = part
                        .child_by_field_name("type")
                        .map(|n| node_text(n, source).trim().to_string())
                        .ok_or_else(|| {
                            CompileError::at(param_line, 1, "{#snippet} parameter missing type")
                        })?;
                    let param_name = part
                        .child_by_field_name("name")
                        .map(|n| node_text(n, source).trim().to_string())
                        .ok_or_else(|| {
                            CompileError::at(param_line, 1, "{#snippet} parameter missing name")
                        })?;
                    params.push(SnippetParam {
                        type_name,
                        name: param_name,
                        line: param_line,
                    });
                }
            }
            "snippet_end" => {}
            _ => {
                if let Some(m) = lower_markup_node(child, source)? {
                    body.push(m);
                }
            }
        }
    }

    if !saw_start || name.is_empty() {
        return Err(CompileError::at(
            line,
            1,
            "{#snippet} block missing snippet name",
        ));
    }

    Ok(SnippetBlockNode {
        name,
        params,
        line,
        body,
    })
}

fn lower_render_tag(node: Node<'_>, source: &str) -> Result<RenderTagNode, CompileError> {
    let line = node.start_position().row + 1;
    let callee_node = node.child_by_field_name("callee").ok_or_else(|| {
        CompileError::at(line, 1, "{@render} tag missing snippet expression")
    })?;
    let callee = node_text(callee_node, source).trim().to_string();
    if callee.is_empty() {
        return Err(CompileError::at(
            line,
            1,
            "{@render} tag missing snippet expression",
        ));
    }

    let mut optional = false;
    let mut args = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "optional_chain" => optional = true,
            "raw_expression" if child.id() != callee_node.id() => {
                args.push(node_text(child, source).trim().to_string());
            }
            _ => {}
        }
    }

    Ok(RenderTagNode {
        callee,
        optional,
        args,
        line,
    })
}

fn lower_const_tag(node: Node<'_>, source: &str) -> Result<ConstTagNode, CompileError> {
    let line = node.start_position().row + 1;
    let type_name = node
        .child_by_field_name("type")
        .map(|n| node_text(n, source).trim().to_string())
        .ok_or_else(|| CompileError::at(line, 1, "{@const} tag missing type or `var`"))?;
    let name = node
        .child_by_field_name("name")
        .map(|n| node_text(n, source).trim().to_string())
        .ok_or_else(|| CompileError::at(line, 1, "{@const} tag missing variable name"))?;
    let expr = node
        .child_by_field_name("expr")
        .map(|n| node_text(n, source).trim().to_string())
        .ok_or_else(|| CompileError::at(line, 1, "{@const} tag missing expression"))?;
    if type_name.is_empty() || name.is_empty() || expr.is_empty() {
        return Err(CompileError::at(
            line,
            1,
            "{@const} tag requires `<type|var> <name> = <expr>`",
        ));
    }
    Ok(ConstTagNode {
        type_name,
        name,
        expr,
        line,
    })
}

fn find_child_by_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).find(|c| c.kind() == kind);
    found
}

fn node_text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

/// Normalizes template text nodes:
/// - Pure whitespace containing a newline (formatting/indentation between tags) is dropped.
/// - Pure horizontal whitespace (e.g. a space between `{a} {b}`) is collapsed to `" "`.
/// - Non-empty text strips leading/trailing whitespace that includes a newline, while preserving
///   meaningful spaces adjacent to inline interpolations (e.g. `"Count: "`, `" (doubled = "`, `". "`).
fn normalize_text(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if raw.trim().is_empty() {
        if raw.contains('\n') || raw.contains('\r') {
            return None;
        }
        return Some(" ".to_string());
    }

    // Check leading whitespace: strip only if it contains a newline
    let lead_len = raw.len() - raw.trim_start().len();
    let start = if raw[..lead_len].contains('\n') || raw[..lead_len].contains('\r') {
        lead_len
    } else {
        0
    };

    // Check trailing whitespace: strip only if it contains a newline
    let trimmed_end = raw.trim_end();
    let end = if raw[trimmed_end.len()..].contains('\n') || raw[trimmed_end.len()..].contains('\r') {
        trimmed_end.len()
    } else {
        raw.len()
    };

    if start >= end {
        return None;
    }

    let slice = &raw[start..end];
    if !slice.contains('\n') && !slice.contains('\r') {
        return Some(slice.to_string());
    }

    // Collapse internal runs of whitespace containing newlines into a single space
    let mut out = String::with_capacity(slice.len());
    let mut chars = slice.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' || c == '\r' {
            while let Some(&next) = chars.peek() {
                if next.is_whitespace() {
                    chars.next();
                } else {
                    break;
                }
            }
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}
