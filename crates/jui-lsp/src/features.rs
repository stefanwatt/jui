//! LSP interactive features: completion, hover, go-to-definition, and document symbols.

use std::collections::HashSet;

use jui_compiler::ast::MountStmtKind;
use serde_json::{json, Value};

use crate::analysis::{CursorContext, DocumentState, EachVarInfo, SiblingComponent};
use crate::jdtls::JdtlsProxy;
use crate::protocol::{java_ident_at_offset, position_to_byte_offset, word_at_offset};
use crate::shadow::ShadowDoc;

// LSP CompletionItemKind constants
const KIND_METHOD: u32 = 2;
const KIND_FUNCTION: u32 = 3;
const KIND_FIELD: u32 = 5;
const KIND_VARIABLE: u32 = 6;
const KIND_CLASS: u32 = 7;
const KIND_PROPERTY: u32 = 10;
const KIND_KEYWORD: u32 = 14;
const KIND_SNIPPET: u32 = 15;
const KIND_EVENT: u32 = 23;

// LSP SymbolKind constants
const SYM_METHOD: u32 = 6;
const SYM_PROPERTY: u32 = 7;
const SYM_FIELD: u32 = 8;
const SYM_FUNCTION: u32 = 12;
const SYM_VARIABLE: u32 = 13;
const SYM_STRUCT: u32 = 23;

// InsertTextFormat
const FORMAT_PLAIN: u32 = 1;
const FORMAT_SNIPPET: u32 = 2;

const HTML_ELEMENTS: &[(&str, &str)] = &[
    ("div", "Flex/block container element"),
    ("span", "Inline text container"),
    ("p", "Paragraph text element"),
    ("h1", "Heading level 1 (bold, large)"),
    ("h2", "Heading level 2"),
    ("h3", "Heading level 3"),
    ("button", "Clickable button element"),
    ("input", "Single-line focusable text input (`type`, `value`, `checked`, `disabled`, `oninput`, `onchange`, `onkeydown`, `onkeyup`, `onfocus`, `onblur`, `placeholder`)"),
    ("checkbox", "Checkbox form control (`checked`, `disabled`, `onchange`)"),
    ("textarea", "Multi-line focusable text input (`value`, `placeholder`, `oninput`, `disabled`)"),
    ("select", "Focusable selection control (`value`, `disabled`, `onchange`)"),
    ("option", "Option child of `<select>` (`value`)"),
    ("img", "Image element loading a local asset via `src` (`width`, `height`, `border-radius`)"),
    ("svg", "Tinted SVG icon element via `src` (`text_color`)"),
    ("section", "Semantic section container"),
    ("header", "Semantic header container"),
    ("main", "Semantic main content container"),
    ("footer", "Semantic footer container"),
    ("label", "Inline label element"),
    ("slot", "Renders child markup passed into this component"),
];

const BUILTIN_ATTRS: &[(&str, &str, &str, u32)] = &[
    ("class", "class=\"$1\"", "Space-separated Tailwind utilities and scoped CSS classes", KIND_PROPERTY),
    ("style", "style=\"$1\"", "Inline CSS declarations", KIND_PROPERTY),
    ("onclick", "onclick={() -> $1}", "Click event handler (`Runnable`)", KIND_EVENT),
    ("onfocus", "onfocus={() -> $1}", "Focus event handler (`Runnable`)", KIND_EVENT),
    ("onblur", "onblur={() -> $1}", "Blur event handler (`Runnable`)", KIND_EVENT),
    ("oninput", "oninput={(e) -> $1}", "Input change handler (`Consumer<InputEvent>`)", KIND_EVENT),
    ("onkeydown", "onkeydown={(e) -> $1}", "Key press handler (`Consumer<KeyEvent>`)", KIND_EVENT),
    ("onkeyup", "onkeyup={(e) -> $1}", "Key release handler (`Consumer<KeyEvent>`)", KIND_EVENT),
    ("onchange", "onchange={(e) -> $1}", "Change handler for checkbox/select (`Consumer<InputEvent>`)", KIND_EVENT),
    ("onmouseenter", "onmouseenter={() -> $1}", "Mouse enter handler (`Runnable`)", KIND_EVENT),
    ("onmouseleave", "onmouseleave={() -> $1}", "Mouse leave handler (`Runnable`)", KIND_EVENT),
    ("onmousedown", "onmousedown={() -> $1}", "Mouse down handler (`Runnable`)", KIND_EVENT),
    ("onmouseup", "onmouseup={() -> $1}", "Mouse up handler (`Runnable`)", KIND_EVENT),
    ("tabindex", "tabindex={$1}", "Focus order (`0` or positive integer; negative disables Tab focus)", KIND_PROPERTY),
    ("disabled", "disabled", "Disables input, click, and focus for this element", KIND_PROPERTY),
    ("type", "type=\"$1\"", "Input type (e.g. `text`, `checkbox`)", KIND_PROPERTY),
    ("checked", "checked={$1}", "Controlled checkbox checked state (`true`/`false`)", KIND_PROPERTY),
    ("value", "value={$1}", "Controlled `<input>` / `<textarea>` / `<select>` / `<option>` value expression", KIND_PROPERTY),
    ("bind:value", "bind:value={$1}", "Two-way bind `value` on `<input>`, `<textarea>`, `<select>`, or component prop", KIND_PROPERTY),
    ("bind:checked", "bind:checked={$1}", "Two-way bind `checked` on `<input type=\"checkbox\">` or `<checkbox>`", KIND_PROPERTY),
    ("bind:this", "bind:this={$1}", "Bind the mounted `Element` reference to a field/variable (reset to null on unmount)", KIND_PROPERTY),
    ("placeholder", "placeholder=\"$1\"", "Placeholder text shown when input is empty", KIND_PROPERTY),
    ("src", "src=\"$1\"", "Asset path resolved relative to the app assets directory", KIND_PROPERTY),
];

const TAILWIND_CLASSES: &[(&str, &str)] = &[
    ("flex", "display: flex"),
    ("flex-col", "flex-direction: column"),
    ("flex-row", "flex-direction: row"),
    ("flex-1", "flex: 1 1 0%"),
    ("shrink", "flex-shrink: 1"),
    ("shrink-0", "flex-shrink: 0"),
    ("min-h-0", "min-height: 0px (allow flex children to shrink)"),
    ("min-w-0", "min-width: 0px (allow flex children to shrink)"),
    ("items-center", "align-items: center"),
    ("items-start", "align-items: flex-start"),
    ("items-end", "align-items: flex-end"),
    ("justify-between", "justify-content: space-between"),
    ("justify-center", "justify-content: center"),
    ("justify-start", "justify-content: flex-start"),
    ("justify-end", "justify-content: flex-end"),
    ("gap-1", "gap: 4px"),
    ("gap-2", "gap: 8px"),
    ("gap-3", "gap: 12px"),
    ("gap-4", "gap: 16px"),
    ("gap-6", "gap: 24px"),
    ("p-2", "padding: 8px"),
    ("p-3", "padding: 12px"),
    ("p-4", "padding: 16px"),
    ("p-5", "padding: 20px"),
    ("p-6", "padding: 24px"),
    ("px-3", "padding-left/right: 12px"),
    ("px-4", "padding-left/right: 16px"),
    ("py-2", "padding-top/bottom: 8px"),
    ("py-3", "padding-top/bottom: 12px"),
    ("w-full", "width: 100%"),
    ("h-full", "height: 100%"),
    ("text-sm", "font-size: 14px"),
    ("text-base", "font-size: 16px"),
    ("text-lg", "font-size: 18px"),
    ("text-xl", "font-size: 20px"),
    ("text-2xl", "font-size: 24px"),
    ("font-medium", "font-weight: 500"),
    ("font-semibold", "font-weight: 600"),
    ("font-bold", "font-weight: 700"),
    ("rounded", "border-radius: 4px"),
    ("rounded-md", "border-radius: 6px"),
    ("rounded-lg", "border-radius: 8px"),
    ("rounded-xl", "border-radius: 12px"),
    ("border", "border-width: 1px"),
    ("cursor-pointer", "cursor: pointer"),
    ("overflow-hidden", "overflow: hidden"),
    ("overflow-auto", "overflow: auto"),
    ("overflow-y-auto", "overflow-y: auto (scrollable container)"),
    ("overflow-y-scroll", "overflow-y: scroll (scrollable container)"),
    ("overflow-x-auto", "overflow-x: auto (scrollable container)"),
    ("overflow-x-scroll", "overflow-x: scroll (scrollable container)"),
];

const CSS_PROPERTIES: &[(&str, &str)] = &[
    ("background-color", "Element background color (e.g. `#1e1e2e`)"),
    ("color", "Text foreground color (e.g. `#cdd6f4`)"),
    ("padding", "Padding (1-value or `vertical horizontal`, e.g. `8px 14px`)"),
    ("margin", "Outer margin (e.g. `8px`)"),
    ("border-radius", "Corner radius (e.g. `8px`)"),
    ("border-color", "Border stroke color (e.g. `#313244`)"),
    ("border-width", "Border width (e.g. `1px`)"),
    ("font-size", "Font size in px (e.g. `16px`)"),
    ("font-weight", "Font weight (`normal`, `medium`, `semibold`, `bold`, or 100–900)"),
    ("gap", "Flex gap in px (e.g. `12px`)"),
    ("width", "Element width (e.g. `240px` or `100%`)"),
    ("height", "Element height (e.g. `40px` or `100%`)"),
    ("min-width", "Minimum element width (e.g. `0px`)"),
    ("min-height", "Minimum element height (e.g. `0px`)"),
    ("overflow", "Overflow behavior (`hidden`, `auto`, `scroll`)"),
    ("overflow-y", "Vertical overflow behavior (`hidden`, `auto`, `scroll`)"),
    ("overflow-x", "Horizontal overflow behavior (`hidden`, `auto`, `scroll`)"),
];

pub fn completions(
    doc: &DocumentState,
    siblings: &[SiblingComponent],
    shadow: Option<&ShadowDoc>,
    jdtls: Option<&JdtlsProxy>,
    line: u32,
    character: u32,
) -> Value {
    let offset = position_to_byte_offset(&doc.text, line, character);
    let ctx = doc.cursor_context(offset);
    let mut items: Vec<Value> = Vec::new();
    let is_member_dot = is_dot_completion_context(&doc.text, offset);

    match ctx {
        CursorContext::InScript => {
            if is_member_dot {
                if let (Some(path), Some(sh), Some(proxy)) = (doc.path.as_deref(), shadow, jdtls) {
                    items = proxy.completion(path, sh, line, character);
                }
            } else {
                add_rune_completions(&mut items);
                add_component_symbol_completions(doc, &mut items);
                items.push(snippet_item(
                    "import List",
                    "import java.util.List;\nimport java.util.ArrayList;",
                    "Java List/ArrayList imports",
                    KIND_SNIPPET,
                ));
                if let (Some(path), Some(sh), Some(proxy)) = (doc.path.as_deref(), shadow, jdtls) {
                    merge_jdtls_completions(&mut items, proxy.completion(path, sh, line, character));
                }
            }
        }
        CursorContext::InBlockDirective => {
            items.push(snippet_item(
                "#if",
                "#if ${1:condition}}\n\t$2\n{/if}",
                "Svelte-style reactive conditional block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "#each",
                "#each ${1:items} as ${2:item}, ${3:i} (${4:item})}\n\t$5\n{/each}",
                "Keyed reactive list reconciliation block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "#key",
                "#key ${1:value}}\n\t$2\n{/key}",
                "Reactive key block (remounts when key changes)",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "#await",
                "#await ${1:future}}\n\t$2\n{:then ${3:value}}\n\t$4\n{:catch ${5:err}}\n\t$6\n{/await}",
                "Reactive async await block over CompletionStage/CompletableFuture",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                ":then",
                ":then ${1:value}}",
                "Then branch for {#await}",
                KIND_KEYWORD,
            ));
            items.push(snippet_item(
                ":catch",
                ":catch ${1:err}}",
                "Catch branch for {#await}",
                KIND_KEYWORD,
            ));
            items.push(snippet_item(
                ":else",
                ":else}",
                "Else branch for {#if} or {#each}",
                KIND_KEYWORD,
            ));
            items.push(snippet_item(
                ":else if",
                ":else if ${1:condition}}",
                "Else-if branch for {#if}",
                KIND_KEYWORD,
            ));
            items.push(snippet_item(
                "#snippet",
                "#snippet ${1:name}(${2:Type param})}\n\t$3\n{/snippet}",
                "Typed reusable template snippet block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "@render",
                "@render ${1:name}(${2:arg})}",
                "Render a snippet at this position",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "@const",
                "@const ${1:var} ${2:name} = ${3:expr}}",
                "Block-scoped reactive derived value",
                KIND_SNIPPET,
            ));
        }
        CursorContext::InExpression { each_vars } => {
            if is_member_dot {
                if let (Some(path), Some(sh), Some(proxy)) = (doc.path.as_deref(), shadow, jdtls) {
                    items = proxy.completion(path, sh, line, character);
                }
            } else {
                add_each_var_completions(&each_vars, &mut items);
                add_component_symbol_completions(doc, &mut items);
                if let (Some(path), Some(sh), Some(proxy)) = (doc.path.as_deref(), shadow, jdtls) {
                    merge_jdtls_completions(&mut items, proxy.completion(path, sh, line, character));
                }
            }
        }
        CursorContext::InTagName => {
            items.push(snippet_item(
                "jui:boundary",
                "jui:boundary onerror={(${1:err}, ${2:reset}) -> {$3}}>\n\t$4\n{/jui:boundary}",
                "Error boundary element (catch subtree mount/effect errors and render fallback snippet)",
                KIND_SNIPPET,
            ));
            for (tag, desc) in HTML_ELEMENTS {
                items.push(plain_item(tag, desc, KIND_KEYWORD));
            }
            for sib in siblings {
                let prop_snippets: Vec<String> = sib
                    .props
                    .iter()
                    .filter(|p| p.default_expr.is_none())
                    .enumerate()
                    .map(|(i, p)| format!("{}={{${}}}", p.name, i + 1))
                    .collect();
                let insert = if prop_snippets.is_empty() {
                    format!("{} />", sib.name)
                } else {
                    format!("{} {} />", sib.name, prop_snippets.join(" "))
                };
                let detail = format!("JUI Component ({}.jui)", sib.name);
                items.push(snippet_item(&sib.name, &insert, &detail, KIND_CLASS));
            }
        }
        CursorContext::InAttributeName { tag_name } => {
            let clamped = offset.min(doc.text.len());
            let line_start = doc.text[..clamped]
                .rfind('\n')
                .map(|p| p + 1)
                .unwrap_or(0);
            let before = &doc.text[line_start..clamped];
            let current_token = before.rsplit(char::is_whitespace).next().unwrap_or("");
            if tag_name == "jui:boundary" {
                items.push(snippet_item(
                    "onerror",
                    "onerror={(${1:err}, ${2:reset}) -> {$3}}",
                    "Error boundary callback receiving the caught error and reset handle",
                    KIND_PROPERTY,
                ));
            }
            if current_token.starts_with("style:") {
                for (prop, desc) in CSS_PROPERTIES {
                    items.push(plain_item(prop, desc, KIND_PROPERTY));
                }
            } else if current_token.starts_with("class:") {
                add_component_symbol_completions(doc, &mut items);
            } else if let Some(sib) = siblings.iter().find(|s| s.name == *tag_name) {
                for p in &sib.props {
                    let req = if p.default_expr.is_some() || p.bindable { "optional" } else { "required" };
                    let rune = if p.bindable { "$bindable" } else { "$prop" };
                    let detail = format!("{rune} ({req}): {}", p.java_type);
                    let insert = format!("{}={{$1}}", p.name);
                    items.push(snippet_item(&p.name, &insert, &detail, KIND_PROPERTY));
                }
                for (name, snippet, desc, kind) in BUILTIN_ATTRS
                    .iter()
                    .filter(|(n, _, _, _)| n.starts_with("bind:"))
                {
                    items.push(snippet_item(name, snippet, desc, *kind));
                }
            } else {
                for (name, snippet, desc, kind) in BUILTIN_ATTRS {
                    items.push(snippet_item(name, snippet, desc, *kind));
                }
                items.push(snippet_item(
                    "class:active",
                    "class:$1={$2}",
                    "Conditional class directive (`class:name={cond}` or shorthand `class:name`)",
                    KIND_PROPERTY,
                ));
                items.push(snippet_item(
                    "style:color",
                    "style:$1={$2}",
                    "Reactive inline style directive",
                    KIND_PROPERTY,
                ));
            }
        }
        CursorContext::InClassValue => {
            let mut seen = std::collections::HashSet::new();
            for cls in &doc.style_classes {
                if seen.insert(cls.name.clone()) {
                    items.push(plain_item(
                        &cls.name,
                        &format!("Scoped CSS: {} {{ {} }}", cls.selector, cls.declarations),
                        KIND_PROPERTY,
                    ));
                }
            }
            for (tw, desc) in TAILWIND_CLASSES {
                if seen.insert((*tw).to_string()) {
                    items.push(plain_item(tw, &format!("Tailwind: {desc}"), KIND_PROPERTY));
                }
            }
        }
        CursorContext::InStyle => {
            for (prop, desc) in CSS_PROPERTIES {
                items.push(snippet_item(prop, &format!("{prop}: $1;"), desc, KIND_PROPERTY));
            }
            items.push(plain_item(":hover", "Hover pseudo-class state in GPUI", KIND_KEYWORD));
            items.push(plain_item(":focus", "Focus pseudo-class state in GPUI", KIND_KEYWORD));
            items.push(plain_item(":disabled", "Disabled pseudo-class state for form controls", KIND_KEYWORD));
        }
        CursorContext::InMarkupText => {
            items.push(snippet_item(
                "{#if}",
                "{#if ${1:condition}}\n\t$2\n{/if}",
                "Reactive conditional block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "{#each}",
                "{#each ${1:items} as ${2:item}, ${3:i} (${4:item})}\n\t$5\n{/each}",
                "Keyed reactive list block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "{#key}",
                "{#key ${1:value}}\n\t$2\n{/key}",
                "Reactive key block (remounts when key changes)",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "{#await}",
                "{#await ${1:future}}\n\t$2\n{:then ${3:value}}\n\t$4\n{:catch ${5:err}}\n\t$6\n{/await}",
                "Reactive async await block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "{:then}",
                "{:then ${1:value}}",
                "Then branch for {#await}",
                KIND_KEYWORD,
            ));
            items.push(snippet_item(
                "{:catch}",
                "{:catch ${1:err}}",
                "Catch branch for {#await}",
                KIND_KEYWORD,
            ));
            items.push(snippet_item(
                "{#snippet}",
                "{#snippet ${1:name}(${2:Type param})}\n\t$3\n{/snippet}",
                "Typed reusable template snippet block",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "{@render}",
                "{@render ${1:name}(${2:arg})}",
                "Render a snippet at this position",
                KIND_SNIPPET,
            ));
            items.push(snippet_item(
                "{@const}",
                "{@const ${1:var} ${2:name} = ${3:expr}}",
                "Block-scoped reactive derived value",
                KIND_SNIPPET,
            ));
        }
    }

    json!({
        "isIncomplete": false,
        "items": items,
    })
}

pub fn hover(
    doc: &DocumentState,
    siblings: &[SiblingComponent],
    shadow: Option<&ShadowDoc>,
    jdtls: Option<&JdtlsProxy>,
    line: u32,
    character: u32,
) -> Value {
    let offset = position_to_byte_offset(&doc.text, line, character);
    let ctx = doc.cursor_context(offset);

    // 1. CSS class hover inside `class="..."`
    if let CursorContext::InClassValue = &ctx {
        if let Some((word, _, _)) = word_at_offset(&doc.text, offset) {
            let matching: Vec<String> = doc
                .style_classes
                .iter()
                .filter(|c| c.name == word)
                .map(|c| format!("```css\n{} {{\n  {}\n}}\n```", c.selector, c.declarations))
                .collect();
            if !matching.is_empty() {
                return markdown_hover(&format!(
                    "**Scoped CSS class `.{word}`**\n\n{}",
                    matching.join("\n\n")
                ));
            }
            if let Some((_, desc)) = TAILWIND_CLASSES.iter().find(|(tw, _)| *tw == word) {
                return markdown_hover(&format!("**Tailwind utility `{word}`**\n\n`{desc}`"));
            }
        }
    }

    // 2. Sibling component tag or prop hover
    if let CursorContext::InTagName = &ctx {
        if let Some((word, _, _)) = java_ident_at_offset(&doc.text, offset) {
            if let Some(sib) = siblings.iter().find(|s| s.name == word) {
                return markdown_hover(&format_component_hover(sib));
            }
            if let Some((_, desc)) = HTML_ELEMENTS.iter().find(|(t, _)| *t == word) {
                return markdown_hover(&format!("**JUI Element `<{word}>`**\n\n{desc}"));
            }
        }
    }

    if let CursorContext::InAttributeName { tag_name } = &ctx {
        if let Some((word, _, _)) = word_at_offset(&doc.text, offset) {
            let directive_attr = doc
                .text
                .get(..offset.min(doc.text.len()))
                .and_then(|before| before.rsplit(char::is_whitespace).next())
                .unwrap_or("");
            if let Some(prop) = directive_attr.strip_prefix("style:") {
                let prop_name = prop.split('=').next().unwrap_or(prop).trim();
                if let Some((_, desc)) = CSS_PROPERTIES.iter().find(|(p, _)| *p == prop_name) {
                    return markdown_hover(&format!(
                        "**Style directive `style:{}`**\n\n{}",
                        prop_name, desc
                    ));
                }
            }
            if let Some(sib) = siblings.iter().find(|s| s.name == *tag_name) {
                if let Some(prop) = sib.props.iter().find(|p| p.name == word) {
                    let default_info = match &prop.default_expr {
                        Some(d) => format!(" (default: `{d}`)"),
                        None => " *(required)*".to_string(),
                    };
                    return markdown_hover(&format!(
                        "**Prop `{}.{}`**{}\n\n```java\n{} {} = $prop({});\n```",
                        sib.name,
                        prop.name,
                        default_info,
                        prop.java_type,
                        prop.name,
                        prop.default_expr.as_deref().unwrap_or("")
                    ));
                }
            }
            if let Some((_, _, desc, _)) = BUILTIN_ATTRS.iter().find(|(a, _, _, _)| *a == word) {
                return markdown_hover(&format!("**Attribute `{word}`**\n\n{desc}"));
            }
            if directive_attr.starts_with("class:") {
                let cond = directive_attr.strip_prefix("class:").unwrap_or("");
                let cond = cond.split('=').next().unwrap_or(cond).trim();
                if !cond.is_empty() {
                    return markdown_hover(&format!(
                        "**Class directive `class:{cond}`**\n\nAdds `{cond}` to the element class list when `{cond}` is truthy."
                    ));
                }
            }
        }
    }

    // 3. Java identifiers & runes in `<script>` or `{expressions}`
    let Some((ident, _, _)) = java_ident_at_offset(&doc.text, offset) else {
        return Value::Null;
    };

    if let Some(doc_md) = rune_hover_doc(&ident) {
        return markdown_hover(doc_md);
    }

    if let CursorContext::InExpression { each_vars } = &ctx {
        if let Some(ev) = each_vars.iter().find(|v| v.name == ident) {
            return markdown_hover(&format!(
                "**`{{#each}}` {} variable `{}`**\n\nFrom iterable `{}` (line {})\n\nBacked by fine-grained reactive `Supplier`.",
                ev.kind, ev.name, ev.iterable, ev.line
            ));
        }
    }

    if let Some(st) = doc.script_ir.states.iter().find(|s| s.name == ident) {
        return markdown_hover(&format!(
            "**`$state` reactive field**\n\n```java\n{} {} = $state({});\n```\n\nCompiled to `State<{}>`. Reads auto-subscribe; mutations trigger fine-grained DOM updates.",
            st.java_type, st.name, st.init_expr, st.boxed_type
        ));
    }

    if let Some(d) = doc.script_ir.deriveds.iter().find(|d| d.name == ident) {
        return markdown_hover(&format!(
            "**`$derived` memoized signal**\n\n```java\n{} {} = $derived({});\n```\n\nCompiled to `Derived<{}>` (lazy, glitch-free).",
            d.java_type, d.name, d.expr, d.boxed_type
        ));
    }

    if let Some(p) = doc.script_ir.props.iter().find(|p| p.name == ident) {
        let def = p.default_expr.as_deref().unwrap_or("");
        return markdown_hover(&format!(
            "**`$prop` reactive component prop**\n\n```java\n{} {} = $prop({});\n```\n\nCompiled to `Supplier<{}>` on `{}.Props`.",
            p.java_type, p.name, def, p.boxed_type, doc.component_name
        ));
    }

    if let Some(b) = doc.script_ir.bindables.iter().find(|b| b.name == ident) {
        let def = b.default_expr.as_deref().unwrap_or("");
        return markdown_hover(&format!(
            "**`$bindable` two-way component prop**\n\n```java\n{} {} = $bindable({});\n```\n\nCompiled to `Binding<{}>` on `{}.Props`.",
            b.java_type, b.name, def, b.boxed_type, doc.component_name
        ));
    }

    if let Some(m) = doc.script_ir.methods.iter().find(|m| m.name == ident) {
        let sig = m
            .source
            .lines()
            .next()
            .unwrap_or(&m.name)
            .trim()
            .trim_end_matches('{')
            .trim();
        return markdown_hover(&format!("**Component method**\n\n```java\n{sig}\n```"));
    }

    // 4. Delegate Java classes, JDK methods, record accessors, and local variables to `jdtls`!
    if matches!(ctx, CursorContext::InScript | CursorContext::InExpression { .. }) {
        if let (Some(path), Some(sh), Some(proxy)) = (doc.path.as_deref(), shadow, jdtls) {
            if let Some(h) = proxy.hover(path, sh, line, character) {
                return h;
            }
        }
    }

    Value::Null
}

pub fn goto_definition(
    doc: &DocumentState,
    siblings: &[SiblingComponent],
    shadow: Option<&ShadowDoc>,
    jdtls: Option<&JdtlsProxy>,
    line: u32,
    character: u32,
) -> Value {
    let offset = position_to_byte_offset(&doc.text, line, character);
    let ctx = doc.cursor_context(offset);

    // 1. Jump from `class="... card"` -> `.card` in `<style>`
    if let CursorContext::InClassValue = &ctx {
        if let Some((word, _, _)) = word_at_offset(&doc.text, offset) {
            if let Some(cls) = doc.style_classes.iter().find(|c| c.name == word) {
                return location(&doc.uri, cls.line, cls.col, cls.name.len() as u32 + 1);
            }
        }
    }

    // 2. Jump from `<TodoRow ... />` -> `TodoRow.jui`
    if let CursorContext::InTagName = &ctx {
        if let Some((word, _, _)) = java_ident_at_offset(&doc.text, offset) {
            if let Some(sib) = siblings.iter().find(|s| s.name == word) {
                return location(&sib.uri, 0, 0, 0);
            }
        }
    }

    // 3. Jump from `<TodoRow label={item} />` prop -> `String label = $prop();` inside `TodoRow.jui`
    if let CursorContext::InAttributeName { tag_name } = &ctx {
        if let Some((word, _, _)) = word_at_offset(&doc.text, offset) {
            if let Some(sib) = siblings.iter().find(|s| s.name == *tag_name) {
                if let Some(prop) = sib.props.iter().find(|p| p.name == word) {
                    let l0 = prop.line.saturating_sub(1) as u32;
                    return location(&sib.uri, l0, 0, prop.name.len() as u32);
                }
            }
        }
    }

    // 4. Jump from identifier in `<script>` or `{expr}` -> its declaration in `<script>` or `{#each}`
    let Some((ident, _, _)) = java_ident_at_offset(&doc.text, offset) else {
        return Value::Null;
    };

    if let CursorContext::InExpression { each_vars } = &ctx {
        if let Some(ev) = each_vars.iter().find(|v| v.name == ident) {
            let (l, c) = doc.find_script_symbol_pos(&ev.name, ev.line);
            return location(&doc.uri, l, c, ev.name.len() as u32);
        }
    }

    if let Some(st) = doc.script_ir.states.iter().find(|s| s.name == ident) {
        let (l, c) = doc.find_script_symbol_pos(&st.name, st.line);
        return location(&doc.uri, l, c, st.name.len() as u32);
    }
    if let Some(d) = doc.script_ir.deriveds.iter().find(|d| d.name == ident) {
        let (l, c) = doc.find_script_symbol_pos(&d.name, d.line);
        return location(&doc.uri, l, c, d.name.len() as u32);
    }
    if let Some(p) = doc.script_ir.props.iter().find(|p| p.name == ident) {
        let (l, c) = doc.find_script_symbol_pos(&p.name, p.line);
        return location(&doc.uri, l, c, p.name.len() as u32);
    }
    if let Some(b) = doc.script_ir.bindables.iter().find(|b| b.name == ident) {
        let (l, c) = doc.find_script_symbol_pos(&b.name, b.line);
        return location(&doc.uri, l, c, b.name.len() as u32);
    }
    if let Some(m) = doc.script_ir.methods.iter().find(|m| m.name == ident) {
        let (l, c) = doc.find_script_symbol_pos(&m.name, m.line);
        return location(&doc.uri, l, c, m.name.len() as u32);
    }

    // 5. Delegate Java types, methods, and plain `.java` references to `jdtls`!
    if matches!(ctx, CursorContext::InScript | CursorContext::InExpression { .. }) {
        if let (Some(path), Some(sh), Some(proxy)) = (doc.path.as_deref(), shadow, jdtls) {
            if let Some(loc) = proxy.definition(path, sh, line, character) {
                return loc;
            }
        }
    }

    Value::Null
}

fn is_dot_completion_context(text: &str, byte_offset: usize) -> bool {
    let bytes = text.as_bytes();
    let mut i = byte_offset.min(bytes.len());
    // Walk back past any partial identifier being typed after `.`
    while i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'$') {
        i -= 1;
    }
    // Skip spaces between `.` and identifier
    while i > 0 && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
        i -= 1;
    }
    i > 0 && bytes[i - 1] == b'.'
}

fn merge_jdtls_completions(items: &mut Vec<Value>, jdtls_items: Vec<Value>) {
    let mut seen: HashSet<String> = items
        .iter()
        .filter_map(|it| it["label"].as_str().map(String::from))
        .collect();
    for item in jdtls_items {
        if let Some(label) = item["label"].as_str() {
            if seen.insert(label.to_string()) {
                items.push(item);
            }
        }
    }
}

pub fn document_symbols(doc: &DocumentState) -> Value {
    let mut symbols = Vec::new();

    for p in &doc.script_ir.props {
        let (l, c) = doc.find_script_symbol_pos(&p.name, p.line);
        symbols.push(doc_symbol(&p.name, &format!("$prop {}", p.java_type), SYM_PROPERTY, l, c));
    }
    for b in &doc.script_ir.bindables {
        let (l, c) = doc.find_script_symbol_pos(&b.name, b.line);
        symbols.push(doc_symbol(&b.name, &format!("$bindable {}", b.java_type), SYM_PROPERTY, l, c));
    }
    for s in &doc.script_ir.states {
        let (l, c) = doc.find_script_symbol_pos(&s.name, s.line);
        symbols.push(doc_symbol(&s.name, &format!("$state {}", s.java_type), SYM_FIELD, l, c));
    }
    for d in &doc.script_ir.deriveds {
        let (l, c) = doc.find_script_symbol_pos(&d.name, d.line);
        symbols.push(doc_symbol(&d.name, &format!("$derived {}", d.java_type), SYM_VARIABLE, l, c));
    }
    for m in &doc.script_ir.methods {
        let (l, c) = doc.find_script_symbol_pos(&m.name, m.line);
        symbols.push(doc_symbol(&m.name, "method", SYM_METHOD, l, c));
    }
    for (idx, stmt) in doc.script_ir.mount_stmts.iter().enumerate() {
        let l = stmt.line.saturating_sub(1) as u32;
        let (label, detail) = match stmt.kind {
            MountStmtKind::Effect => ("$effect", "reactive effect"),
            MountStmtKind::Pre => ("$effect.pre", "render-phase effect"),
            MountStmtKind::Root => ("$effect.root", "detached effect root"),
            MountStmtKind::OnMount => ("onMount", "mount lifecycle hook"),
            MountStmtKind::OnDestroy => ("onDestroy", "destroy lifecycle hook"),
            MountStmtKind::ContextSet => ("Context.set", "context provider"),
        };
        symbols.push(doc_symbol(&format!("{label} #{}", idx + 1), detail, SYM_FUNCTION, l, 0));
    }
    for cls in &doc.style_classes {
        symbols.push(doc_symbol(&cls.selector, "scoped CSS rule", SYM_STRUCT, cls.line, cls.col));
    }

    Value::Array(symbols)
}

fn add_rune_completions(items: &mut Vec<Value>) {
    items.push(snippet_item(
        "$state",
        "\\$state($1)",
        "Declare fine-grained reactive state",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "$derived",
        "\\$derived($1)",
        "Declare memoized derived signal",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "$effect",
        "\\$effect(() -> {\n\t$1\n});",
        "Register reactive side effect",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "$effect.pre",
        "\\$effect.pre(() -> {\n\t$1\n});",
        "Register render-phase reactive effect (runs before DOM updates flush)",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "$effect.root",
        "\\$effect.root(() -> {\n\t$1\n});",
        "Register detached effect root scope",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "$prop",
        "\\$prop($1)",
        "Declare reactive component prop",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "$bindable",
        "\\$bindable($1)",
        "Declare two-way bindable component prop",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "onMount",
        "onMount(() -> {\n\t$1\n});",
        "Run once after initial DOM mount commits (optionally return cleanup)",
        KIND_FUNCTION,
    ));
    items.push(snippet_item(
        "onDestroy",
        "onDestroy(() -> {\n\t$1\n});",
        "Run teardown when component unmounts",
        KIND_FUNCTION,
    ));
}

fn add_component_symbol_completions(doc: &DocumentState, items: &mut Vec<Value>) {
    for s in &doc.script_ir.states {
        items.push(plain_item(&s.name, &format!("$state {}", s.java_type), KIND_FIELD));
    }
    for d in &doc.script_ir.deriveds {
        items.push(plain_item(&d.name, &format!("$derived {}", d.java_type), KIND_VARIABLE));
    }
    for p in &doc.script_ir.props {
        items.push(plain_item(&p.name, &format!("$prop {}", p.java_type), KIND_PROPERTY));
    }
    for b in &doc.script_ir.bindables {
        items.push(plain_item(&b.name, &format!("$bindable {}", b.java_type), KIND_PROPERTY));
    }
    for m in &doc.script_ir.methods {
        items.push(plain_item(&m.name, "component method", KIND_METHOD));
    }
}

fn add_each_var_completions(each_vars: &[EachVarInfo], items: &mut Vec<Value>) {
    for ev in each_vars {
        items.push(plain_item(
            &ev.name,
            &format!("{{#each}} {} from `{}`", ev.kind, ev.iterable),
            KIND_VARIABLE,
        ));
    }
}

fn rune_hover_doc(ident: &str) -> Option<&'static str> {
    match ident {
        "$state" => Some(
            "**`$state(initial)`** — JUI reactive state rune\n\n\
             Compiles to `dev.jui.signal.State<T>`. Direct assignments (`x = v`, `x++`) are rewritten into fine-grained signal updates.",
        ),
        "$derived" => Some(
            "**`$derived(expr)`** — JUI derived signal rune\n\n\
             Compiles to `dev.jui.signal.Derived<T>`. Lazily recomputed and memoized whenever referenced signals change.",
        ),
        "$effect" => Some(
            "**`$effect(() -> { ... })`** — JUI reactive effect rune\n\n\
             Runs on component mount and automatically re-runs whenever any tracked signal read inside changes. Disposed on unmount.",
        ),
        "$effect.pre" => Some(
            "**`$effect.pre(() -> { ... })`** — JUI render-phase effect rune\n\n\
             Compiles to `Signal.effectPre(...)` and always runs before user effects during DOM updates.",
        ),
        "$effect.root" => Some(
            "**`$effect.root(() -> { ... })`** — JUI detached effect root rune\n\n\
             Compiles to `Signal.effectRoot(...)` and creates a detached effect scope with an explicit disposal handle.",
        ),
        "$prop" => Some(
            "**`$prop([default])`** — JUI component prop rune\n\n\
             Exposes a typed fluent setter on `<Component>.Props` backed by `Supplier<T>` so parent updates stay fine-grained reactive.",
        ),
        "$bindable" => Some(
            "**`$bindable([default])`** — JUI two-way component prop rune\n\n\
             Exposes a typed fluent setter on `<Component>.Props` backed by `Binding<T>` so parents can use `<Component bind:prop={state} />`.",
        ),
        "onMount" => Some(
            "**`onMount(fn)`** — runs once, untracked, after the component's initial DOM mount commits. Return a `Runnable` cleanup (or use `onDestroy`) to tear down on unmount.",
        ),
        "onDestroy" => Some(
            "**`onDestroy(fn)`** — registers a cleanup callback on the component `Owner`, run when the component unmounts.",
        ),
        "Context" => Some(
            "**`Context`** — hierarchical component context. Use `Context.create(name)` for typed keys, `Context.set(key, value)` in a provider component, and `Context.get(key)` / `Context.find(key)` in descendants.",
        ),
        _ => None,
    }
}

fn format_component_hover(sib: &SiblingComponent) -> String {
    let mut md = format!("**JUI Component `<{}>`** (`{}.jui`)\n\n", sib.name, sib.name);
    if sib.props.is_empty() {
        md.push_str("_No declared `$prop()` fields._");
    } else {
        md.push_str("```java\n");
        for p in &sib.props {
            match &p.default_expr {
                Some(def) => md.push_str(&format!("{} {} = $prop({}); // optional\n", p.java_type, p.name, def)),
                None => md.push_str(&format!("{} {} = $prop(); // required\n", p.java_type, p.name)),
            }
        }
        md.push_str("```");
    }
    md
}

fn plain_item(label: &str, detail: &str, kind: u32) -> Value {
    json!({
        "label": label,
        "kind": kind,
        "detail": detail,
        "insertTextFormat": FORMAT_PLAIN,
    })
}

fn snippet_item(label: &str, insert_text: &str, detail: &str, kind: u32) -> Value {
    json!({
        "label": label,
        "kind": kind,
        "detail": detail,
        "insertText": insert_text,
        "insertTextFormat": FORMAT_SNIPPET,
    })
}

fn markdown_hover(md: &str) -> Value {
    json!({
        "contents": {
            "kind": "markdown",
            "value": md,
        }
    })
}

fn location(uri: &str, line: u32, col: u32, len: u32) -> Value {
    json!({
        "uri": uri,
        "range": {
            "start": { "line": line, "character": col },
            "end": { "line": line, "character": col + len },
        }
    })
}

fn doc_symbol(name: &str, detail: &str, kind: u32, line: u32, col: u32) -> Value {
    let range = json!({
        "start": { "line": line, "character": col },
        "end": { "line": line, "character": col + name.len() as u32 },
    });
    json!({
        "name": name,
        "detail": detail,
        "kind": kind,
        "range": range,
        "selectionRange": range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::DocumentState;
    use crate::protocol::byte_offset_to_position;

    fn completions_at(text: &str, line: u32, character: u32) -> Vec<Value> {
        let doc = DocumentState::new("file:///test/Test.jui".to_string(), None, text.to_string(), 1);
        let result = completions(&doc, &[], None, None, line, character);
        result["items"].as_array().cloned().unwrap_or_default()
    }

    fn has_label(items: &[Value], label: &str) -> bool {
        items.iter().any(|item| item["label"].as_str() == Some(label))
    }

    #[test]
    fn completions_include_focus_blur_keyup_and_focus_style() {
        let attr_text = "<button \n</button>";
        // Offset 8 is just after `<button `.
        let doc = DocumentState::new(
            "file:///test/Test.jui".to_string(),
            None,
            attr_text.to_string(),
            1,
        );
        let offset = attr_text.find("button ").unwrap() + "button ".len();
        let items = completions(&doc, &[], None, None, 0, offset as u32);
        let items = items["items"].as_array().cloned().unwrap_or_default();
        assert!(has_label(&items, "onfocus"), "onfocus completion expected");
        assert!(has_label(&items, "onblur"), "onblur completion expected");
        assert!(has_label(&items, "onkeydown"), "onkeydown completion expected");
        assert!(has_label(&items, "onkeyup"), "onkeyup completion expected");
        assert!(has_label(&items, "onchange"), "onchange completion expected");
        assert!(has_label(&items, "onmouseenter"), "onmouseenter completion expected");
        assert!(has_label(&items, "onmouseleave"), "onmouseleave completion expected");
        assert!(has_label(&items, "onmousedown"), "onmousedown completion expected");
        assert!(has_label(&items, "onmouseup"), "onmouseup completion expected");
        assert!(has_label(&items, "tabindex"), "tabindex completion expected");
        assert!(has_label(&items, "type"), "type completion expected");
        assert!(has_label(&items, "checked"), "checked completion expected");
        assert!(has_label(&items, "disabled"), "disabled completion expected");
        assert!(has_label(&items, "src"), "src completion expected");
        assert!(has_label(&items, "value"), "value completion expected");

        let style_text = "<style>\n\n</style>";
        let style_items = completions_at(style_text, 1, 0);
        assert!(has_label(&style_items, ":hover"));
        assert!(has_label(&style_items, ":focus"));
        assert!(has_label(&style_items, ":disabled"));

        let tag_text = "<te";
        let tag_items = completions_at(tag_text, 0, 3);
        for tag in ["textarea", "select", "option", "img", "svg"] {
            assert!(has_label(&tag_items, tag), "{tag} tag completion expected");
        }

        let class_text = r#"<div class=""></div>"#;
        let class_offset = r#"<div class=""#.len() as u32;
        let class_items = completions_at(class_text, 0, class_offset);
        assert!(has_label(&class_items, "min-h-0"));
        assert!(has_label(&class_items, "min-w-0"));
        assert!(has_label(&class_items, "overflow-y-auto"));
    }

    fn doc_for(name: &str, src: &str) -> DocumentState {
        DocumentState::new(format!("file:///tmp/{name}.jui"), None, src.to_string(), 1)
    }

    fn pos_at(src: &str, byte: usize) -> (u32, u32) {
        byte_offset_to_position(src, byte)
    }

    fn labels(result: &Value) -> Vec<String> {
        result["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i["label"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn completions_include_directives_for_block_block_else_and_attr_directives() {
        let block_src = "<div>\n  {#\n</div>";
        let block_doc = doc_for("BlockDirective", block_src);
        let (line, ch) = pos_at(block_src, block_src.find("{#").unwrap() + 2);
        let block_labels = labels(&completions(&block_doc, &[], None, None, line, ch));
        assert!(block_labels.iter().any(|l| l == "#key"), "{block_labels:?}");
        assert!(block_labels.iter().any(|l| l == ":else"), "{block_labels:?}");

        let style_src = "<div>\n  <p style:\n</div>";
        let style_doc = doc_for("StyleDirective", style_src);
        let (line, ch) = pos_at(style_src, style_src.find("style:").unwrap() + "style:".len());
        let style_labels = labels(&completions(&style_doc, &[], None, None, line, ch));
        assert!(style_labels.iter().any(|l| l == "color"), "{style_labels:?}");
        assert!(style_labels.iter().any(|l| l == "background-color"), "{style_labels:?}");

        let class_src = "<script>\n    boolean active = $state(false);\n</script>\n<div class:\n</div>";
        let class_doc = doc_for("ClassDirective", class_src);
        let (line, ch) = pos_at(class_src, class_src.find("class:").unwrap() + "class:".len());
        let class_labels = labels(&completions(&class_doc, &[], None, None, line, ch));
        assert!(class_labels.iter().any(|l| l == "active"), "{class_labels:?}");
    }

    #[test]
    fn completions_include_snippet_render_and_const_blocks() {
        let block_src = "<div>\n  {#\n</div>";
        let block_doc = doc_for("SnippetBlockDirective", block_src);
        let (line, ch) = pos_at(block_src, block_src.find("{#").unwrap() + 2);
        let block_labels = labels(&completions(&block_doc, &[], None, None, line, ch));
        assert!(block_labels.iter().any(|l| l == "#snippet"), "{block_labels:?}");
        assert!(block_labels.iter().any(|l| l == "@render"), "{block_labels:?}");
        assert!(block_labels.iter().any(|l| l == "@const"), "{block_labels:?}");

        let at_src = "<div>\n  {@\n</div>";
        let at_doc = doc_for("AtBlockDirective", at_src);
        let (line, ch) = pos_at(at_src, at_src.find("{@").unwrap() + 2);
        let at_labels = labels(&completions(&at_doc, &[], None, None, line, ch));
        assert!(at_labels.iter().any(|l| l == "@render"), "{at_labels:?}");
        assert!(at_labels.iter().any(|l| l == "@const"), "{at_labels:?}");

        let markup_items = completions_at("<div></div>", 0, 5);
        assert!(has_label(&markup_items, "{#snippet}"));
        assert!(has_label(&markup_items, "{@render}"));
        assert!(has_label(&markup_items, "{@const}"));
    }

    #[test]
    fn completions_and_hover_work_inside_key_and_each_else() {
        let src = r##"<script>
    package demo;
    import java.util.List;
    boolean active = $state(false);
    boolean hovered = $state(false);
    String color = $state("#fff");
    List<String> items = $state(List.of());
</script>
<div class:active={active} class:hovered style:color={color}>
    {#key active}
        <span>{active}</span>
    {/key}
    {#key active}
        <span>keyed</span>
    {/key}
    {#each items as item, i (item)}
        <span>{item}</span>
    {:else}
        <span>{color}</span>
    {/each}
</div>
"##;
        let doc = doc_for("DirectiveFeatures", src);

        // `{:else` inside each offers block directive completion.
        let else_off = src.find("{:else}").unwrap() + 2;
        let (line, ch) = pos_at(src, else_off);
        let else_labels = labels(&completions(&doc, &[], None, None, line, ch));
        assert!(else_labels.iter().any(|l| l == ":else"), "{else_labels:?}");

        // `{#key` expression completions include script state.
        let key_off = src.find("{#key active}").unwrap() + "{#key ".len() + 2;
        let (line, ch) = pos_at(src, key_off);
        let key_labels = labels(&completions(&doc, &[], None, None, line, ch));
        assert!(key_labels.iter().any(|l| l == "active"), "{key_labels:?}");

        // Hover on identifiers inside class:, style:, {#key}, and each {:else} resolves state.
        let class_expr_off = src.find("class:active={active}").unwrap() + "class:active={".len() + 2;
        let (line, ch) = pos_at(src, class_expr_off);
        let class_hover = hover(&doc, &[], None, None, line, ch);
        let class_md = class_hover["contents"]["value"].as_str().unwrap_or("");
        assert!(class_md.contains("$state") && class_md.contains("State<Boolean>"), "{class_md}");

        let style_expr_off = src.find("style:color={color}").unwrap() + "style:color={".len() + 2;
        let (line, ch) = pos_at(src, style_expr_off);
        let style_hover = hover(&doc, &[], None, None, line, ch);
        let style_md = style_hover["contents"]["value"].as_str().unwrap_or("");
        assert!(style_md.contains("$state") && style_md.contains("State<String>"), "{style_md}");

        let key_hover_off = src.find("{#key active}").unwrap() + "{#key ".len() + 2;
        let (line, ch) = pos_at(src, key_hover_off);
        let key_hover = hover(&doc, &[], None, None, line, ch);
        let key_md = key_hover["contents"]["value"].as_str().unwrap_or("");
        assert!(key_md.contains("$state") && key_md.contains("State<Boolean>"), "{key_md}");

        let else_expr_off = src.find("<span>{color}</span>").unwrap() + "<span>{".len() + 2;
        let (line, ch) = pos_at(src, else_expr_off);
        let else_hover = hover(&doc, &[], None, None, line, ch);
        let else_md = else_hover["contents"]["value"].as_str().unwrap_or("");
        assert!(else_md.contains("$state") && else_md.contains("State<String>"), "{else_md}");
    }

    #[test]
    fn completions_include_bind_directives_and_bindable_rune() {
        let attr_src = "<input \n/>";
        let attr_doc = doc_for("BindAttrs", attr_src);
        let (line, ch) = pos_at(attr_src, attr_src.find("input ").unwrap() + "input ".len());
        let attr_labels = labels(&completions(&attr_doc, &[], None, None, line, ch));
        assert!(attr_labels.iter().any(|l| l == "bind:value"), "{attr_labels:?}");
        assert!(attr_labels.iter().any(|l| l == "bind:checked"), "{attr_labels:?}");
        assert!(attr_labels.iter().any(|l| l == "bind:this"), "{attr_labels:?}");

        let script_src = "<script>\n    int x = $bindable(0);\n</script>\n<div>{x}</div>";
        let script_doc = doc_for("BindRune", script_src);
        let cursor = script_src.find("$bindable").unwrap() + 2;
        let (line, ch) = pos_at(script_src, cursor);
        let script_labels = labels(&completions(&script_doc, &[], None, None, line, ch));
        assert!(
            script_labels.iter().any(|l| l == "$bindable"),
            "{script_labels:?}"
        );

        let bindable_off = script_src.find("$bindable").unwrap() + 2;
        let (line, ch) = pos_at(script_src, bindable_off);
        let bindable_hover = hover(&script_doc, &[], None, None, line, ch);
        let md = bindable_hover["contents"]["value"].as_str().unwrap_or("");
        assert!(md.contains("$bindable") && md.contains("Binding"), "{md}");
    }

    #[test]
    fn completions_include_await_directives_and_jui_boundary_tag() {
        let block_src = "<div>\n  {#\n</div>";
        let block_doc = doc_for("AwaitBlockDirective", block_src);
        let (line, ch) = pos_at(block_src, block_src.find("{#").unwrap() + 2);
        let block_labels = labels(&completions(&block_doc, &[], None, None, line, ch));
        assert!(block_labels.iter().any(|l| l == "#await"), "{block_labels:?}");
        assert!(block_labels.iter().any(|l| l == ":then"), "{block_labels:?}");
        assert!(block_labels.iter().any(|l| l == ":catch"), "{block_labels:?}");

        let colon_src = "<div>\n  {:then\n</div>";
        let colon_doc = doc_for("ThenDirective", colon_src);
        let (line, ch) = pos_at(colon_src, colon_src.find("{:then").unwrap() + "{:then".len());
        let colon_labels = labels(&completions(&colon_doc, &[], None, None, line, ch));
        assert!(colon_labels.iter().any(|l| l == ":then"), "{colon_labels:?}");
        assert!(colon_labels.iter().any(|l| l == ":catch"), "{colon_labels:?}");

        let markup_items = completions_at("<div></div>", 0, 5);
        assert!(has_label(&markup_items, "{#await}"));
        assert!(has_label(&markup_items, "{:then}"));
        assert!(has_label(&markup_items, "{:catch}"));

        let tag_src = "<jui";
        let tag_doc = doc_for("BoundaryTag", tag_src);
        let (line, ch) = pos_at(tag_src, tag_src.len());
        let tag_labels = labels(&completions(&tag_doc, &[], None, None, line, ch));
        assert!(tag_labels.iter().any(|l| l == "jui:boundary"), "{tag_labels:?}");

        let attr_src = "<jui:boundary \n</jui:boundary>";
        let attr_doc = doc_for("BoundaryAttr", attr_src);
        let (line, ch) = pos_at(attr_src, attr_src.find("boundary ").unwrap() + "boundary ".len());
        let attr_labels = labels(&completions(&attr_doc, &[], None, None, line, ch));
        assert!(attr_labels.iter().any(|l| l == "onerror"), "{attr_labels:?}");
    }

}
