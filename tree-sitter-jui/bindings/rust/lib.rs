//! Tree-sitter grammar bindings for JUI (`.jui`) single-file components.

use tree_sitter_language::LanguageFn;

extern "C" {
    fn tree_sitter_jui() -> *const ();
}

/// The tree-sitter [`LanguageFn`] for the JUI grammar.
pub const LANGUAGE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_jui) };

/// The content of the [`node-types.json`] file for this grammar.
pub const NODE_TYPES: &str = include_str!("../../src/node-types.json");

/// The syntax highlighting query for this grammar.
pub const HIGHLIGHTS_QUERY: &str = include_str!("../../queries/highlights.scm");

/// The language injection query for this grammar.
pub const INJECTIONS_QUERY: &str = include_str!("../../queries/injections.scm");

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn parse_str(source: &str) -> tree_sitter::Tree {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&LANGUAGE.into())
            .expect("Error loading JUI parser");
        parser.parse(source, None).expect("Parser returned None")
    }

    #[test]
    fn can_load_grammar_and_queries() {
        let language: tree_sitter::Language = LANGUAGE.into();
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&language)
            .expect("Error loading JUI parser");

        tree_sitter::Query::new(&language, HIGHLIGHTS_QUERY)
            .expect("Invalid highlights.scm query");
        tree_sitter::Query::new(&language, INJECTIONS_QUERY)
            .expect("Invalid injections.scm query");
    }

    #[test]
    fn parses_example_app_jui_without_errors() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let app_path = manifest_dir.join("../examples/counter/App.jui");
        let source = std::fs::read_to_string(&app_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {}", app_path.display(), e));

        let tree = parse_str(&source);
        let root = tree.root_node();
        assert_eq!(root.kind(), "document");
        assert!(
            !root.has_error(),
            "App.jui parsed with errors:\n{}",
            root.to_sexp()
        );

        // Verify top-level structure: script_element, element, style_element
        let mut cursor = root.walk();
        let top_nodes: Vec<tree_sitter::Node> = root.named_children(&mut cursor).collect();
        let top_kinds: Vec<&str> = top_nodes.iter().map(|n| n.kind()).collect();
        assert_eq!(top_kinds, vec!["script_element", "element", "style_element"]);

        // Verify script_element and style_element each contain raw_text directly
        let script_raw = top_nodes[0]
            .named_children(&mut top_nodes[0].walk())
            .find(|n| n.kind() == "raw_text")
            .expect("script_element missing raw_text");
        assert!(script_raw.utf8_text(source.as_bytes()).unwrap().contains("int count = $state(0);"));

        let style_raw = top_nodes[2]
            .named_children(&mut top_nodes[2].walk())
            .find(|n| n.kind() == "raw_text")
            .expect("style_element missing raw_text");
        assert!(style_raw.utf8_text(source.as_bytes()).unwrap().contains(".app-shell"));

        // Verify each_start fields in App.jui: {#each items as task, i (task.id())}
        fn find_first<'a>(node: tree_sitter::Node<'a>, kind: &str) -> Option<tree_sitter::Node<'a>> {
            if node.kind() == kind {
                return Some(node);
            }
            let mut c = node.walk();
            for child in node.named_children(&mut c) {
                if let Some(found) = find_first(child, kind) {
                    return Some(found);
                }
            }
            None
        }

        let each_start = find_first(root, "each_start").expect("each_start not found");
        assert_eq!(
            each_start.child_by_field_name("iterable").unwrap().utf8_text(source.as_bytes()).unwrap(),
            "items"
        );
        assert_eq!(
            each_start.child_by_field_name("binding").unwrap().utf8_text(source.as_bytes()).unwrap(),
            "task"
        );
        assert_eq!(
            each_start.child_by_field_name("index").unwrap().utf8_text(source.as_bytes()).unwrap(),
            "i"
        );
        assert_eq!(
            each_start.child_by_field_name("key").unwrap().utf8_text(source.as_bytes()).unwrap(),
            "task.id()"
        );

        let if_start = find_first(root, "if_start").expect("if_start not found");
        assert_eq!(
            if_start.child_by_field_name("condition").unwrap().utf8_text(source.as_bytes()).unwrap(),
            "isEmpty"
        );
    }

    #[test]
    fn parses_example_todo_row_jui_without_errors() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let row_path = manifest_dir.join("../examples/counter/components/TodoRow.jui");
        let source = std::fs::read_to_string(&row_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {}", row_path.display(), e));

        let tree = parse_str(&source);
        let root = tree.root_node();
        assert_eq!(root.kind(), "document");
        assert!(
            !root.has_error(),
            "TodoRow.jui parsed with errors:\n{}",
            root.to_sexp()
        );

        let mut cursor = root.walk();
        let top_kinds: Vec<&str> = root.named_children(&mut cursor).map(|n| n.kind()).collect();
        assert_eq!(top_kinds, vec!["script_element", "element", "style_element"]);

        // Verify `{task.statusBadge()} {index + 1}. {task.title()}` preserves `. ` text span
        let sexp = root.to_sexp();
        assert!(!sexp.contains("ERROR") && !sexp.contains("MISSING"));
        let div = root.named_child(1).unwrap();
        let span = div.named_child(1).unwrap();
        let mut sc = span.walk();
        let span_children: Vec<(&str, &str)> = span
            .named_children(&mut sc)
            .map(|n| (n.kind(), n.utf8_text(source.as_bytes()).unwrap()))
            .collect();
        assert_eq!(span_children[1], ("interpolation", "{task.statusBadge()}"));
        assert_eq!(span_children[2], ("text", " "));
        assert_eq!(span_children[3], ("interpolation", "{index + 1}"));
        assert_eq!(span_children[4], ("text", ". "));
        assert_eq!(span_children[5], ("interpolation", "{task.title()}"));
    }

    #[test]
    fn parses_balanced_expressions_and_control_flow() {
        let src = r#"
<script>
    int count = $state(0);
</script>
<!-- header comment -->
<div class="box">
    <button onclick={() -> { String s = "}\""; char c = '}'; /* } */ // }
        count++; }}>Click</button>
    {#if count > 10}
        <span>Big: {count}</span>
    {:else if count > 0}
        <span>Positive</span>
    {:else}
        <span>Zero</span>
    {/if}
    {#each List.of("as", "b") as item, idx (item.hashCode())}
        <TodoRow index={idx} label={item} />
    {/each}
    <slot />
</div>
<style>
    .box { padding: 8px; }
</style>
"#;
        let tree = parse_str(src);
        let root = tree.root_node();
        assert!(
            !root.has_error(),
            "Parsed with errors:\n{}",
            root.to_sexp()
        );
    }
}
