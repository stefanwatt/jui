mod support;

use jui_gpui::protocol::{
    Command as DomCommand, EVENT_CHANGE, EVENT_CLICK, EVENT_INPUT, EVENT_KEYDOWN, EVENT_MOUSEENTER,
};
use jui_gpui::style::{parse_color, resolve_element_style_with_state};
use support::{click_node, mount_inline, E2eProject};

#[test]
fn counter_example_full_pipeline_e2e() {
    let mut app = E2eProject::from_dir(support::repo_root().join("examples/counter"))
        .entry("App")
        .mount()
        .expect("counter E2E pipeline (.jui -> javac -> Java runtime -> DomArena) should succeed");

    // ---- Initial mount: CSS rules, DOM tree, text, classes, attrs ----
    assert_eq!(
        app.arena().css_rules().len(),
        16,
        "10 scoped App rules + 6 scoped TodoRow rules\n{}",
        app.dump_tree()
    );
    let app_scope = app
        .scope_class("App")
        .expect("App has scoped style")
        .to_string();
    let row_scope = app
        .scope_class("TodoRow")
        .expect("TodoRow has scoped style")
        .to_string();
    let selectors: Vec<&str> = app
        .arena()
        .css_rules()
        .iter()
        .map(|r| r.raw_selector.as_str())
        .collect();
    assert!(selectors.contains(&format!(".app-shell.{app_scope}").as_str()));
    assert!(selectors.contains(&format!(".btn.{app_scope}:hover").as_str()));
    assert!(selectors.contains(&format!(".row.{row_scope}").as_str()));
    assert!(selectors.contains(&format!(".remove-btn.{row_scope}:hover").as_str()));
    let btn_hover = app
        .arena()
        .css_rules()
        .iter()
        .find(|r| r.raw_selector == format!(".btn.{app_scope}:hover"))
        .expect("hover rule present");
    assert!(btn_hover
        .declarations
        .iter()
        .any(|d| d.property == "background-color" && d.value == "#45475a"));

    let shell = app.one_by_class("app-shell");
    assert_eq!(app.arena().root_children(), &[shell]);
    assert_eq!(app.element(shell).tag, "div");
    assert!(app.classes(shell).iter().any(|c| c == &app_scope));
    app.one_by_tag_and_text("h1", "JUI Prototype — Svelte-in-Java on GPUI");
    app.one_by_tag_and_text("h2", "Reactive Task List");
    let count_p = app.one_by_tag_and_text("p", "Count: 0 (doubled = 0)");

    let input_id = app.one_by_class("input");
    assert_eq!(app.element(input_id).tag, "input");
    assert_eq!(app.attr(input_id, "placeholder"), Some("Type a new task..."));
    assert_eq!(app.attr(input_id, "value"), Some(""));
    assert!(app.classes(input_id).iter().any(|c| c == "input"));

    let initial_rows = app.find_by_class("row");
    assert_eq!(initial_rows.len(), 3);
    let expected_labels = [
        "[x] 1. Build FFM bridge",
        "[x] 2. Write Tree-sitter grammar",
        "[ ] 3. Proxy Java LSP via jdtls",
    ];
    let expected_toggle = ["Undo", "Undo", "Done"];
    for (i, &row_id) in initial_rows.iter().enumerate() {
        assert_eq!(app.element(row_id).tag, "div");
        assert!(app.classes(row_id).iter().any(|c| c == "row"));
        assert!(app.classes(row_id).iter().any(|c| c == &row_scope));
        let label_id = app.one_descendant_by_class(row_id, "row-text");
        assert_eq!(app.text_content(label_id), expected_labels[i]);
        let toggle_id = app.one_descendant_by_class(row_id, "toggle-btn");
        assert_eq!(app.text_content(toggle_id), expected_toggle[i]);
        let remove_id = app.one_descendant_by_class(row_id, "remove-btn");
        assert_eq!(app.text_content(remove_id), "Remove");
    }
    assert_eq!(app.registered_count(), 12, "6 app handlers + 3*2 TodoRow handlers");
    assert_eq!(app.mount_batches().len(), 1, "initial mount flushed once");
    assert!(!app.mount_commands().is_empty());

    // ---- Click "+1 Increment": count & doubled update through binary commands ----
    let inc_btn = app.one_by_tag_and_text("button", "+1 Increment");
    let inc_cb = app
        .callback(inc_btn, EVENT_CLICK)
        .expect("increment button has click callback");
    let inc_out = app.click(inc_cb).expect("click +1 Increment");
    assert_eq!(inc_out.flush_count(), 1, "reactive update flushes once");
    assert_eq!(inc_out.commands.len(), 2, "count + doubled SET_TEXT commands");
    let mut updated_texts: Vec<&str> = inc_out
        .commands
        .iter()
        .map(|cmd| match cmd {
            DomCommand::SetText { text, .. } => text.as_str(),
            other => panic!("expected SET_TEXT, got {other:?}"),
        })
        .collect();
    updated_texts.sort();
    assert_eq!(updated_texts, vec!["1", "2"]);
    assert_eq!(app.text_content(count_p), "Count: 1 (doubled = 2)");
    assert_eq!(inc_out.registered_count, 12);

    let reset_btn = app.one_by_tag_and_text("button", "Reset");
    let reset_out = click_node(&mut app, reset_btn);
    assert_eq!(app.text_content(count_p), "Count: 0 (doubled = 0)");
    assert_eq!(reset_out.commands.len(), 2);

    let foo_btn = app.one_by_tag_and_text("button", "Foo");
    let foo_out = click_node(&mut app, foo_btn);
    assert!(foo_out.commands.is_empty(), "Foo prints only; no DOM commands");

    // ---- Type into <input> and click "Add": appends a TodoRow without remounting ----
    let input_cb = app
        .callback(input_id, EVENT_INPUT)
        .expect("input has onInput callback");
    let input_out = app
        .input(input_cb, "Ship JUI v0.1")
        .expect("dispatch INPUT event");
    assert_eq!(
        input_out.commands,
        vec![DomCommand::SetAttr {
            node_id: input_id,
            key: "value".into(),
            value: "Ship JUI v0.1".into(),
        }]
    );
    assert_eq!(app.attr(input_id, "value"), Some("Ship JUI v0.1"));

    let add_btn = app.one_by_tag_and_text("button", "Add");
    let add_out = click_node(&mut app, add_btn);
    let rows_after_add = app.find_by_class("row");
    assert_eq!(rows_after_add.len(), 4);
    assert_eq!(
        &rows_after_add[..3],
        &initial_rows[..],
        "existing keyed TodoRow nodes are reused"
    );
    let new_row = rows_after_add[3];
    assert_eq!(
        app.text_content(app.one_descendant_by_class(new_row, "row-text")),
        "[ ] 4. Ship JUI v0.1"
    );
    assert_eq!(
        app.text_content(app.one_descendant_by_class(new_row, "toggle-btn")),
        "Done"
    );
    assert_eq!(app.attr(input_id, "value"), Some(""));
    assert_eq!(add_out.registered_count, 14, "one new TodoRow adds 2 handlers");
    assert!(!add_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::RemoveNode { .. })));
    assert!(add_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::InsertBefore { .. })));

    // ---- Toggle first row: status badge and toggle button text update in place ----
    let toggle_btn = app.one_descendant_by_class(initial_rows[0], "toggle-btn");
    let toggle_out = click_node(&mut app, toggle_btn);
    let first_label = app.one_descendant_by_class(initial_rows[0], "row-text");
    assert_eq!(app.text_content(first_label), "[ ] 1. Build FFM bridge");
    let first_toggle = app.one_descendant_by_class(initial_rows[0], "toggle-btn");
    assert_eq!(app.text_content(first_toggle), "Done");
    assert_eq!(toggle_out.registered_count, 14, "no handlers leaked or remounted");
    assert!(!toggle_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::InsertBefore { .. } | DomCommand::RemoveNode { .. })));

    // ---- Remove all rows: empty branch mounts, all row handlers unregistered ----
    for expected_remaining in (0..4).rev() {
        let rows = app.find_by_class("row");
        assert_eq!(rows.len(), expected_remaining + 1);
        let remove_btn = app.one_descendant_by_class(rows[0], "remove-btn");
        let remove_out = click_node(&mut app, remove_btn);
        assert_eq!(app.find_by_class("row").len(), expected_remaining);
        assert_eq!(
            remove_out.registered_count,
            14 - (4 - expected_remaining) * 2
        );
        if expected_remaining == 0 {
            assert!(
                remove_out
                    .commands
                    .iter()
                    .any(|c| matches!(c, DomCommand::RemoveNode { .. })),
                "last row removal switches {{#if isEmpty}} branch"
            );
        }
    }
    let empty_msg = app.one_by_tag_and_text("p", "No tasks left — add one above!");
    assert_eq!(app.element(empty_msg).tag, "p");
    assert!(app.classes(empty_msg).iter().any(|c| c == "muted"));
    assert!(app.classes(empty_msg).iter().any(|c| c == &app_scope));
    assert_eq!(app.registered_count(), 6, "only persistent app handlers remain");

    // ---- Dispose root: zero leaked handlers and cleared DOM tree ----
    let dispose_out = app.dispose().expect("dispose root owner");
    assert_eq!(dispose_out.registered_count, 0, "EventRegistry leaked handlers");
    assert_eq!(app.refresh_registered_count().unwrap(), 0);
    assert!(
        app.arena().root_children().is_empty(),
        "root nodes removed on dispose\n{}",
        app.dump_tree()
    );
}

const INLINE_EVENTS_FIXTURE: &str = r#"
<script>
    package demo;

    int count = $state(0);
    String pressed = $state("");

    void onKey(KeyEvent e) {
        pressed = e.key();
    }
</script>

<div class="panel">
    <p class="count">Count: {count}</p>
    <button class="inc" onclick={() -> count++}>+1</button>
    <input class="keys" onkeydown={onKey} placeholder="press" />
    <p class="pressed">Last key: {pressed}</p>
</div>

<style>
    .panel { padding: 8px; }
</style>
"#;

#[test]
fn inline_fixture_click_keydown_and_css() {
    let mut app = mount_inline("InlinePanel", INLINE_EVENTS_FIXTURE).expect("mount inline fixture");
    assert_eq!(app.arena().css_rules().len(), 1);
    let scope = app.scope_class("InlinePanel").expect("scoped style");
    assert_eq!(
        app.arena().css_rules()[0].raw_selector,
        format!(".panel.{scope}")
    );
    assert_eq!(app.arena().css_rules()[0].declarations[0].property, "padding");
    assert_eq!(app.arena().css_rules()[0].declarations[0].value, "8px");

    let inc_btn = app.one_by_tag_and_text("button", "+1");
    let inc_out = click_node(&mut app, inc_btn);
    assert_eq!(inc_out.commands.len(), 1);
    app.one_by_tag_and_text("p", "Count: 1");

    let input = app.one_by_class("keys");
    assert_eq!(app.attr(input, "placeholder"), Some("press"));
    let key_cb = app
        .callback(input, EVENT_KEYDOWN)
        .expect("input has keydown handler");
    let key_out = app.keydown(key_cb, "enter").expect("dispatch KEYDOWN");
    assert_eq!(key_out.commands.len(), 1);
    app.one_by_tag_and_text("p", "Last key: enter");
    assert_eq!(app.registered_count(), 2);

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}

const INLINE_IF_BRANCH_FIXTURE: &str = r#"
<script>
    package demo;
    boolean show = $state(true);
</script>

<div class="branch-demo">
    <button class="toggle" onclick={() -> show = !show}>Toggle</button>
    {#if show}
        <button class="child" onclick={() -> show = false}>Hide</button>
    {/if}
</div>
"#;

#[test]
fn inline_fixture_if_branch_unmount_releases_handlers() {
    let mut app = mount_inline("InlineBranch", INLINE_IF_BRANCH_FIXTURE).expect("mount inline fixture");
    assert_eq!(app.find_by_class("child").len(), 1);
    assert_eq!(app.registered_count(), 2);

    let hide_btn = app.one_by_class("child");
    let hide_out = click_node(&mut app, hide_btn);
    assert_eq!(hide_out.registered_count, 1, "branch handler released on unmount");
    assert!(app.find_by_class("child").is_empty());
    assert!(hide_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::RemoveNode { .. })));

    let toggle_btn = app.one_by_class("toggle");
    let toggle_out = click_node(&mut app, toggle_btn);
    assert_eq!(toggle_out.registered_count, 2, "branch remount registers fresh handler");
    assert_eq!(app.find_by_class("child").len(), 1);

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}


const INLINE_FORM_WIDGETS_FIXTURE: &str = r#"
<script>
    package demo;

    boolean checked = $state(false);
    String choice = $state("a");
    String bio = $state("start");
    int clicks = $state(0);
    boolean hovered = $state(false);

    void onChecked(InputEvent e) {
        checked = "true".equals(e.value());
    }

    void onChoice(InputEvent e) {
        choice = e.value();
    }

    void onBio(InputEvent e) {
        bio = e.value();
    }

    void bump() {
        clicks++;
    }

    void onHover() {
        hovered = true;
    }
</script>

<div class="form">
    <input class="check" type="checkbox" checked={checked} onchange={onChecked} />
    <select class="pick" value={choice} onchange={onChoice}>
        <option value="a">Alpha</option>
        <option value="b">Beta</option>
    </select>
    <textarea class="bio" value={bio} oninput={onBio}></textarea>
    <button class="blocked" disabled onclick={bump}>Blocked</button>
    <div class="hover-box" onmouseenter={onHover}>Hover</div>
    <img class="pic" src="icons/logo.png" />
    <svg class="icon" src="icons/check.svg" />
    <p class="checked">{checked}</p>
    <p class="choice">{choice}</p>
    <p class="bio-text">{bio}</p>
    <p class="clicks">{clicks}</p>
    <p class="hovered">{hovered}</p>
</div>

<style>
    .blocked:disabled { background-color: #222222; }
</style>
"#;

#[test]
fn inline_fixture_checkbox_select_textarea_disabled_and_pointer_events() {
    let mut app =
        mount_inline("FormWidgets", INLINE_FORM_WIDGETS_FIXTURE).expect("mount form fixture");

    // ---- Checkbox: click/native toggle emits EVENT_CHANGE with "true"/"false" ----
    let checkbox = app.one_by_class("check");
    assert_eq!(app.element(checkbox).tag, "input");
    assert_eq!(app.attr(checkbox, "type"), Some("checkbox"));
    assert_eq!(app.attr(checkbox, "checked"), Some("false"));
    let check_cb = app
        .callback(checkbox, EVENT_CHANGE)
        .expect("checkbox has onchange callback");
    let out = app.change(check_cb, "true").expect("dispatch CHANGE true");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, key, value }
            if *node_id == checkbox && key == "checked" && value == "true"
    )));
    assert_eq!(app.attr(checkbox, "checked"), Some("true"));
    assert_eq!(
        app.text_content(app.one_by_class("checked")),
        "true"
    );
    let out = app.change(check_cb, "false").expect("dispatch CHANGE false");
    assert!(out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::SetAttr { value, .. } if value == "false")));
    assert_eq!(app.attr(checkbox, "checked"), Some("false"));

    // ---- Select with <option> children emits EVENT_CHANGE with selected value ----
    let select = app.one_by_class("pick");
    assert_eq!(app.element(select).tag, "select");
    assert_eq!(app.attr(select, "value"), Some("a"));
    let options = app.find_by_tag("option");
    assert_eq!(options.len(), 2);
    assert_eq!(app.attr(options[0], "value"), Some("a"));
    assert_eq!(app.text_content(options[0]), "Alpha");
    assert_eq!(app.attr(options[1], "value"), Some("b"));
    assert_eq!(app.text_content(options[1]), "Beta");
    let select_cb = app
        .callback(select, EVENT_CHANGE)
        .expect("select has onchange callback");
    let out = app.change(select_cb, "b").expect("dispatch select CHANGE");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, key, value }
            if *node_id == select && key == "value" && value == "b"
    )));
    assert_eq!(app.attr(select, "value"), Some("b"));
    assert_eq!(app.text_content(app.one_by_class("choice")), "b");

    // ---- Textarea multi-line input preserves newlines ----
    let textarea = app.one_by_class("bio");
    assert_eq!(app.element(textarea).tag, "textarea");
    assert_eq!(app.attr(textarea, "value"), Some("start"));
    let bio_cb = app
        .callback(textarea, EVENT_INPUT)
        .expect("textarea has oninput callback");
    let multiline = "line1\nline2\nline3";
    let out = app.input(bio_cb, multiline).expect("dispatch multiline input");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, key, value }
            if *node_id == textarea && key == "value" && value == multiline
    )));
    assert_eq!(app.attr(textarea, "value"), Some(multiline));
    assert_eq!(app.text_content(app.one_by_class("bio-text")), multiline);

    // ---- Disabled button is not focusable and styles via :disabled ----
    let blocked = app.one_by_class("blocked");
    assert_eq!(app.element(blocked).tag, "button");
    assert_eq!(app.attr(blocked, "disabled"), Some("true"));
    assert!(!app.arena().is_focusable(blocked));
    let classes = app.classes(blocked).to_vec();
    let resolved = resolve_element_style_with_state(
        "button",
        &classes,
        app.attr(blocked, "style"),
        app.arena().css_rules(),
        false,
        true,
    );
    assert_eq!(resolved.base.bg, parse_color("#222222"));

    // ---- Mouse enter event registration and dispatch ----
    let hover_box = app.one_by_class("hover-box");
    let enter_cb = app
        .callback(hover_box, EVENT_MOUSEENTER)
        .expect("hover box has onmouseenter callback");
    app.mouseenter(enter_cb).expect("dispatch MOUSEENTER");
    assert_eq!(app.text_content(app.one_by_class("hovered")), "true");

    // ---- Media element src attributes flow through to DomArena ----
    let img = app.one_by_class("pic");
    assert_eq!(app.element(img).tag, "img");
    assert_eq!(app.attr(img, "src"), Some("icons/logo.png"));
    let svg = app.one_by_class("icon");
    assert_eq!(app.element(svg).tag, "svg");
    assert_eq!(app.attr(svg, "src"), Some("icons/check.svg"));

    assert_eq!(app.registered_count(), 5);
    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}
