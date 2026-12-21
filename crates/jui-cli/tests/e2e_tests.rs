mod support;

use jui_gpui::protocol::{
    Command as DomCommand, EVENT_CHANGE, EVENT_CLICK, EVENT_INPUT, EVENT_KEYDOWN, EVENT_MOUSEENTER,
};
use jui_gpui::style::{parse_color, resolve_element_style_with_state};
use support::{click_node, mount_inline, E2eProject, E2eSession};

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

const KEYS_JAVA: &str = r#"
package demo;
import dev.jui.context.Context;
import dev.jui.context.ContextKey;
public final class Keys {
    public static final ContextKey<String> THEME = Context.create("theme");
    private Keys() {}
}
"#;

const PROBE_JAVA: &str = r#"
package demo;
import dev.jui.signal.Signal;
import dev.jui.signal.State;
public final class Probe {
    public static final State<Integer> mounts = Signal.state(0);
    public static final State<Integer> destroys = Signal.state(0);
    public static final State<Integer> cleanups = Signal.state(0);
    public static void onMount() { mounts.update(v -> v + 1); }
    public static void onDestroy() { destroys.update(v -> v + 1); }
    public static void onCleanup() { cleanups.update(v -> v + 1); }
    private Probe() {}
}
"#;

const PROVIDER_JUI: &str = r#"
<script>
    package demo;
    String mountSeen = $state("pending");
    Context.set(Keys.THEME, "from-provider");
    onMount(() -> {
        Probe.onMount();
        mountSeen = Context.get(Keys.THEME);
        return () -> Probe.onCleanup();
    });
    onDestroy(() -> Probe.onDestroy());
</script>

<div class="provider">
    <span class="provider-value">{mountSeen}</span>
    <Consumer />
</div>
"#;

const CONSUMER_JUI: &str = r#"
<script>
    package demo;
    String ctorSeen = Context.get(Keys.THEME);
    String mountSeen = $state("pending");
    onMount(() -> {
        mountSeen = Context.get(Keys.THEME);
    });
</script>

<p class="consumer">ctor={ctorSeen} mount={mountSeen}</p>
"#;

const SIBLING_JUI: &str = r#"
<script>
    package demo;
    String ctorSeen = Context.get(Keys.THEME);
    String mountSeen = $state("pending");
    onMount(() -> {
        mountSeen = Context.get(Keys.THEME);
    });
</script>

<p class="sibling">ctor={ctorSeen} mount={mountSeen}</p>
"#;

const APP_ISOLATION_JUI: &str = r#"
<script>
    package demo;
    import java.util.List;

    boolean show = $state(true);
    ReactiveList<String> items = $state(new ReactiveList<>(List.of("alpha")));

    Context.set(Keys.THEME, "dark");

    void addItem() {
        items.add("beta" + items.size());
    }

    void removeItem() {
        if (!items.isEmpty()) {
            items.remove(0);
        }
    }
</script>

<div class="app">
    <button class="toggle" onclick={() -> show = !show}>Toggle</button>
    <button class="add" onclick={addItem}>Add</button>
    <button class="remove" onclick={removeItem}>Remove</button>
    <p class="stats">mounts={Probe.mounts.get()} destroys={Probe.destroys.get()} cleanups={Probe.cleanups.get()}</p>
    <p class="items">{items.size()}:{items}</p>
    {#if show}
        <Provider />
    {/if}
    <Sibling />
</div>
"#;

#[test]
fn e2e_context_isolation_lifecycle_hooks_and_reactive_list() {
    let mut app = E2eProject::inline("App", APP_ISOLATION_JUI)
        .with_inline_component("Provider", PROVIDER_JUI)
        .with_inline_component("Consumer", CONSUMER_JUI)
        .with_inline_component("Sibling", SIBLING_JUI)
        .with_java("demo/Keys.java", KEYS_JAVA)
        .with_java("demo/Probe.java", PROBE_JAVA)
        .entry("App")
        .mount()
        .expect("context/lifecycle/reactive-list E2E should compile and mount");

    // Provider and its nested Consumer see Provider's context in constructor AND onMount.
    let consumer = app.one_by_class("consumer");
    assert_eq!(app.text_content(consumer), "ctor=from-provider mount=from-provider");
    let provider_value = app.one_by_class("provider-value");
    assert_eq!(app.text_content(provider_value), "from-provider");

    // Sibling remains isolated from Provider's Context.set and sees App's "dark" context.
    let sibling = app.one_by_class("sibling");
    assert_eq!(app.text_content(sibling), "ctor=dark mount=dark");

    // onMount ran after initial mount and updated Probe.mounts reactively.
    let stats = app.one_by_class("stats");
    assert_eq!(app.text_content(stats), "mounts=1 destroys=0 cleanups=0");
    assert_eq!(app.text_content(app.one_by_class("items")), "1:[alpha]");

    // ReactiveList mutations without copying update {#each}-style size/interpolation reactively.
    let add_btn = app.one_by_class("add");
    click_node(&mut app, add_btn);
    assert_eq!(app.text_content(app.one_by_class("items")), "2:[alpha, beta1]");

    let remove_btn = app.one_by_class("remove");
    click_node(&mut app, remove_btn);
    assert_eq!(app.text_content(app.one_by_class("items")), "1:[beta1]");

    // Toggling the {#if} branch unmounts Provider: returned onMount cleanup + onDestroy run.
    let toggle_btn = app.one_by_class("toggle");
    click_node(&mut app, toggle_btn);
    assert!(app.find_by_class("provider").is_empty(), "Provider branch removed");
    assert!(app.find_by_class("consumer").is_empty(), "Consumer descendant removed");
    assert_eq!(
        app.text_content(app.one_by_class("stats")),
        "mounts=1 destroys=1 cleanups=1",
        "onMount returned cleanup and onDestroy ran on branch unmount"
    );
    assert_eq!(app.text_content(app.one_by_class("sibling")), "ctor=dark mount=dark");

    // Re-mounting the branch runs onMount again in the fresh component owner.
    click_node(&mut app, toggle_btn);
    assert_eq!(app.text_content(app.one_by_class("consumer")), "ctor=from-provider mount=from-provider");
    assert_eq!(app.text_content(app.one_by_class("stats")), "mounts=2 destroys=1 cleanups=1");

    let dispose_out = app.dispose().expect("dispose root");
    assert_eq!(dispose_out.registered_count, 0, "no leaked handlers after dispose");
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

const INLINE_DIRECTIVES_FIXTURE: &str = r##"
<script>
    package demo;
    boolean active = $state(false);
    boolean highlighted = $state(false);
    String color = $state(null);
</script>

<div class="base card" class:active={active} class:highlighted>
    <button class="toggle-active" onclick={() -> active = !active}>Toggle active</button>
    <button class="toggle-highlight" onclick={() -> highlighted = !highlighted}>Toggle highlight</button>
    <button class="toggle-color" onclick={() -> color = (color == null ? "#fff" : null)}>Toggle color</button>
    <p class="styled" style="padding: 4px" style:color={color} style:background-color="red">Styled</p>
</div>

<style>
    .card { padding: 8px; }
    .active { color: #fff; }
</style>
"##;

#[test]
fn inline_fixture_class_and_style_directives() {
    let mut app = mount_inline("Directives", INLINE_DIRECTIVES_FIXTURE).expect("mount directives fixture");
    let scope = app.scope_class("Directives").expect("scoped style").to_string();

    let base = app.one_by_class("base");
    let initial_classes = app.classes(base).to_vec();
    assert!(initial_classes.iter().any(|c| c == "base"), "{initial_classes:?}");
    assert!(initial_classes.iter().any(|c| c == "card"), "{initial_classes:?}");
    assert!(initial_classes.iter().any(|c| c == &scope), "{initial_classes:?}");
    assert!(!initial_classes.iter().any(|c| c == "active"), "{initial_classes:?}");
    assert!(!initial_classes.iter().any(|c| c == "highlighted"), "{initial_classes:?}");
    assert_eq!(initial_classes.iter().filter(|c| *c == &scope).count(), 1, "no duplicate scope class");

    let styled = app.one_by_class("styled");
    assert_eq!(app.attr(styled, "style"), Some("padding: 4px; background-color: red"));

    let toggle_active = app.one_by_class("toggle-active");
    click_node(&mut app, toggle_active);
    let classes_after_active = app.classes(base).to_vec();
    assert!(classes_after_active.iter().any(|c| c == "active"), "{classes_after_active:?}");
    assert_eq!(classes_after_active.iter().filter(|c| *c == &scope).count(), 1);

    let toggle_highlight = app.one_by_class("toggle-highlight");
    click_node(&mut app, toggle_highlight);
    let classes_after_highlight = app.classes(base).to_vec();
    assert!(classes_after_highlight.iter().any(|c| c == "highlighted"), "{classes_after_highlight:?}");
    assert!(classes_after_highlight.iter().any(|c| c == "active"), "{classes_after_highlight:?}");

    let toggle_color = app.one_by_class("toggle-color");
    click_node(&mut app, toggle_color);
    assert_eq!(
        app.attr(styled, "style"),
        Some("padding: 4px; color: #fff; background-color: red")
    );
    let out = click_node(&mut app, toggle_color);
    assert_eq!(
        app.attr(styled, "style"),
        Some("padding: 4px; background-color: red"),
        "null style directive value is omitted"
    );
    assert!(
        out.commands.iter().any(|c| matches!(c, DomCommand::SetAttr { key, .. } if key == "style")),
        "style updates via SET_ATTR"
    );

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}

const INLINE_KEY_CHILD: &str = r#"
<script>
    package demo;
    int n = $state(0);
</script>
<button class="child-btn" onclick={() -> n++}>{n}</button>
"#;

const INLINE_KEY_PARENT: &str = r#"
<script>
    package demo;
    int id = $state(1);
</script>
<div class="key-host">
    <button class="next-key" onclick={() -> id++}>Next</button>
    {#key id}
        <KeyChild />
    {/key}
</div>
"#;

#[test]
fn inline_fixture_key_block_remounts_and_resets_inner_state() {
    let mut app = E2eProject::inline("KeyParent", INLINE_KEY_PARENT)
        .with_inline_component("KeyChild", INLINE_KEY_CHILD)
        .entry("KeyParent")
        .mount()
        .expect("mount key fixture");

    let initial_child = app.one_by_class("child-btn");
    assert_eq!(app.text_content(initial_child), "0");
    assert_eq!(app.registered_count(), 2, "parent + child handlers");

    let out_inner = click_node(&mut app, initial_child);
    assert_eq!(app.text_content(initial_child), "1");
    assert_eq!(out_inner.registered_count, 2);

    let next = app.one_by_class("next-key");
    let out_next = click_node(&mut app, next);
    let new_child = app.one_by_class("child-btn");
    assert_ne!(new_child, initial_child, "key change creates a new child DOM subtree");
    assert_eq!(app.text_content(new_child), "0", "child internal state reset on remount");
    assert_eq!(out_next.registered_count, 2, "old child handler disposed before new mount");
    assert!(
        out_next.commands.iter().any(|c| matches!(c, DomCommand::RemoveNode { .. })),
        "old keyed branch DOM removed"
    );
    assert!(!app.all_node_ids().contains(&initial_child), "old child node gone");

    click_node(&mut app, new_child);
    assert_eq!(app.text_content(new_child), "1");

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}

const INLINE_EACH_ELSE_FIXTURE: &str = r#"
<script>
    package demo;
    import java.util.List;
    List<String> items = $state(List.of());
    void fill() { items = List.of("alpha", "beta"); }
    void clear() { items = List.of(); }
</script>
<div class="each-host">
    <button class="fill" onclick={fill}>Fill</button>
    <button class="clear" onclick={clear}>Clear</button>
    {#each items as item, i (item)}
        <p class="item">{i}: {item}</p>
    {:else}
        <p class="empty">No items</p>
    {/each}
</div>
"#;

#[test]
fn inline_fixture_each_else_toggles_empty_and_items() {
    let mut app = mount_inline("EachElse", INLINE_EACH_ELSE_FIXTURE).expect("mount each else fixture");

    app.one_by_tag_and_text("p", "No items");
    assert!(app.find_by_class("item").is_empty());
    assert_eq!(app.registered_count(), 2);

    let fill = app.one_by_class("fill");
    let out_fill = click_node(&mut app, fill);
    assert!(app.find_by_class("empty").is_empty(), "else branch removed when items appear");
    let items = app.find_by_class("item");
    assert_eq!(items.len(), 2);
    let texts: Vec<String> = items.iter().map(|&id| app.text_content(id)).collect();
    assert_eq!(texts, vec!["0: alpha", "1: beta"]);
    assert!(
        out_fill.commands.iter().any(|c| matches!(c, DomCommand::RemoveNode { .. })),
        "else DOM removed"
    );
    assert_eq!(app.registered_count(), 2);

    let clear = app.one_by_class("clear");
    let out_clear = click_node(&mut app, clear);
    assert!(app.find_by_class("item").is_empty(), "items removed on empty transition");
    app.one_by_tag_and_text("p", "No items");
    assert!(
        out_clear.commands.iter().any(|c| matches!(c, DomCommand::RemoveNode { .. })),
        "item DOM removed"
    );
    assert_eq!(app.registered_count(), 2);

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}

const STRESS_DATA_JAVA: &str = r#"
package demo;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
public final class StressData {
    public static final int COUNT = 1000;
    private StressData() {}
    public static List<String> initial() {
        List<String> out = new ArrayList<>(COUNT);
        for (int i = 0; i < COUNT; i++) out.add("item-" + i);
        return out;
    }
    public static List<String> reversed(List<String> in) {
        List<String> out = new ArrayList<>(in);
        Collections.reverse(out);
        return out;
    }
    public static List<String> shuffled(List<String> in) {
        List<String> out = new ArrayList<>(in);
        int n = out.size();
        for (int i = 0; i < n; i++) {
            int j = (i * 37 + 11) % n;
            String tmp = out.get(i);
            out.set(i, out.get(j));
            out.set(j, tmp);
        }
        return out;
    }
    public static List<String> inserted(List<String> in) {
        List<String> out = new ArrayList<>(in);
        for (int i = 0; i < 100; i++) {
            out.add((i * 97) % (out.size() + 1), "inserted-" + i);
        }
        return out;
    }
    public static List<String> deleted(List<String> in) {
        List<String> out = new ArrayList<>(in);
        for (int i = out.size() - 1; i >= 0; i--) {
            if (i % 7 == 3) out.remove(i);
        }
        return out;
    }
    public static List<String> empty() {
        return new ArrayList<>();
    }
}
"#;

const INLINE_EACH_1000_STRESS_FIXTURE: &str = r#"
<script>
    package demo;
    import java.util.List;
    List<String> items = $state(StressData.initial());
    void reverseItems() { items = StressData.reversed(items); }
    void shuffleItems() { items = StressData.shuffled(items); }
    void insertItems() { items = StressData.inserted(items); }
    void deleteItems() { items = StressData.deleted(items); }
    void clearItems() { items = StressData.empty(); }
</script>
<div class="stress-host">
    <button class="reverse" onclick={reverseItems}>Reverse</button>
    <button class="shuffle" onclick={shuffleItems}>Shuffle</button>
    <button class="insert" onclick={insertItems}>Insert</button>
    <button class="delete" onclick={deleteItems}>Delete</button>
    <button class="clear" onclick={clearItems}>Clear</button>
    {#each items as item (item)}
        <span class="item">{item}</span>
    {/each}
</div>
"#;

#[test]
fn inline_fixture_each_1000_item_reconciliation_in_dom_arena() {
    let mut app = E2eProject::inline("EachStress", INLINE_EACH_1000_STRESS_FIXTURE)
        .with_java("demo/StressData.java", STRESS_DATA_JAVA)
        .entry("EachStress")
        .mount()
        .expect("1,000-item #each stress fixture should compile and mount");

    let mut expected: Vec<String> = (0..1000).map(|i| format!("item-{i}")).collect();
    assert_eq!(app.registered_count(), 5, "five stress control buttons");
    assert_eq!(app.find_by_class("item").len(), 1000);
    assert_eq!(item_texts(&app), expected, "initial 1,000-item order in DomArena");

    // 1. Reverse: every row reused, exactly 999 INSERT_BEFORE commands in DomArena order.
    let reverse_btn = app.one_by_class("reverse");
    let reverse_out = click_node(&mut app, reverse_btn);
    expected.reverse();
    assert_eq!(item_texts(&app), expected, "reversed order in DomArena");
    assert_eq!(
        reverse_out
            .commands
            .iter()
            .filter(|c| matches!(c, DomCommand::InsertBefore { .. }))
            .count(),
        999,
        "1,000-row reversal emits 999 INSERT_BEFORE moves"
    );
    assert_eq!(
        reverse_out.commands.len(),
        999,
        "reverse emits only INSERT_BEFORE commands (no remounts/removals)"
    );

    // 2. Deterministic shuffle: reuses all rows and matches exact DomArena order.
    let shuffle_btn = app.one_by_class("shuffle");
    let shuffle_out = click_node(&mut app, shuffle_btn);
    let n = expected.len();
    for i in 0..n {
        let j = (i * 37 + 11) % n;
        expected.swap(i, j);
    }
    assert_eq!(item_texts(&app), expected, "shuffled order in DomArena");
    let shuffle_moves = shuffle_out
        .commands
        .iter()
        .filter(|c| matches!(c, DomCommand::InsertBefore { .. }))
        .count();
    assert!(shuffle_moves > 0 && shuffle_moves <= 1000, "bounded shuffle moves: {shuffle_moves}");
    assert!(!shuffle_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::CreateElement { .. } | DomCommand::RemoveNode { .. })));

    // 3. Insert 100 new keyed rows: exactly 100 INSERT_BEFORE + 100 CREATE_ELEMENT.
    let insert_btn = app.one_by_class("insert");
    let insert_out = click_node(&mut app, insert_btn);
    for i in 0..100 {
        let pos = (i * 97) % (expected.len() + 1);
        expected.insert(pos, format!("inserted-{i}"));
    }
    assert_eq!(item_texts(&app), expected, "inserted order in DomArena");
    assert_eq!(
        insert_out
            .commands
            .iter()
            .filter(|c| matches!(c, DomCommand::InsertBefore { .. }))
            .count(),
        100,
        "100 new rows emit 100 INSERT_BEFORE"
    );
    assert_eq!(
        insert_out
            .commands
            .iter()
            .filter(|c| matches!(c, DomCommand::CreateElement { .. }))
            .count(),
        100,
        "only the 100 new rows are created"
    );
    assert!(!insert_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::RemoveNode { .. })));

    // 4. Delete deterministic subset: keeps relative order, zero moves, one REMOVE_NODE each.
    let delete_btn = app.one_by_class("delete");
    let delete_out = click_node(&mut app, delete_btn);
    let before_delete = expected.len();
    expected = expected
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % 7 != 3)
        .map(|(_, item)| item)
        .collect();
    let deleted = before_delete - expected.len();
    assert!(deleted > 0);
    assert_eq!(item_texts(&app), expected, "deleted subset order in DomArena");
    assert!(!delete_out
        .commands
        .iter()
        .any(|c| matches!(c, DomCommand::InsertBefore { .. })));
    assert_eq!(
        delete_out
            .commands
            .iter()
            .filter(|c| matches!(c, DomCommand::RemoveNode { .. }))
            .count(),
        deleted,
        "one REMOVE_NODE per deleted key"
    );

    // 5. Clear all: every remaining row removed cleanly from DomArena.
    let remaining = expected.len();
    let clear_btn = app.one_by_class("clear");
    let clear_out = click_node(&mut app, clear_btn);
    expected.clear();
    assert!(app.find_by_class("item").is_empty(), "all item DOM removed");
    assert_eq!(
        clear_out
            .commands
            .iter()
            .filter(|c| matches!(c, DomCommand::RemoveNode { .. }))
            .count(),
        remaining,
        "clear removes every remaining row"
    );

    let dispose_out = app.dispose().expect("dispose stress fixture");
    assert_eq!(dispose_out.registered_count, 0, "no leaked handlers");
    assert!(app.arena().root_children().is_empty());
}

fn item_texts(app: &E2eSession) -> Vec<String> {
    app.find_by_class("item")
        .into_iter()
        .map(|id| app.text_content(id))
        .collect()
}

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

const SNIPPET_TASK_JAVA: &str = r#"
package demo;
public record Task(int id, String title, boolean done) {}
"#;

const SNIPPET_LIST_VIEW_JUI: &str = r#"
<script>
    package demo;
    import java.util.List;
    Snippet2<Task, Integer> row = $prop();
    Snippet0 header = $prop(null);
    List<Task> items = $prop();
</script>

<div class="listview">
    {@render header?.()}
    {#each items as item, i (item.id())}
        {@const var indexText = "row-" + i}
        {@render row(item, i)}
    {/each}
</div>
"#;

const SNIPPET_CARD_JUI: &str = r#"
<script>
    package demo;
    Snippet0 header = $prop(null);
</script>

<div class="card">
    {@render header?.()}
    <div class="card-content"><slot /></div>
</div>
"#;

const SNIPPET_APP_JUI: &str = r#"
<script>
    package demo;
    import java.util.ArrayList;
    import java.util.List;

    List<Task> tasks = $state(List.of(
        new Task(1, "alpha", false),
        new Task(2, "beta", false)
    ));
    List<Task> emptyTasks = $state(List.of());
    int revision = $state(0);

    void renameFirst() {
        revision++;
        var next = new ArrayList<>(tasks);
        next.set(0, new Task(1, "alpha-" + revision, false));
        tasks = next;
    }

    void prependTask() {
        var next = new ArrayList<Task>();
        next.add(new Task(99, "new", false));
        next.addAll(tasks);
        tasks = next;
    }
</script>

{#snippet row(Task task, int idx)}
    {@const var label = task.title().toUpperCase()}
    <div class="row">
        <span class="label">{label}</span>
        <span class="idx">{idx}</span>
    </div>
{/snippet}

<div class="controls">
    <button class="rename" onclick={renameFirst}>Rename first</button>
    <button class="prepend" onclick={prependTask}>Prepend</button>
</div>

<ListView items={tasks} row={row}>
    {#snippet header()}
        <h2 class="list-header">Tasks</h2>
    {/snippet}
</ListView>

<ListView items={emptyTasks} row={row} />

<Card>
    {#snippet header()}
        <h3 class="card-header">Card Header</h3>
    {/snippet}
    <p class="card-body">Body</p>
</Card>

<section class="each-labels">
    {#each tasks as task, i (task.id())}
        {@const var eachLabel = task.title().toUpperCase()}
        <span class="each-label">{eachLabel}</span>
    {/each}
</section>
"#;

#[test]
fn inline_fixture_typed_snippets_render_and_const_blocks() {
    let mut app = E2eProject::inline("App", SNIPPET_APP_JUI)
        .with_inline_component("ListView", SNIPPET_LIST_VIEW_JUI)
        .with_inline_component("Card", SNIPPET_CARD_JUI)
        .with_java("demo/Task.java", SNIPPET_TASK_JAVA)
        .entry("App")
        .mount()
        .expect("typed snippet/render/const E2E should compile and mount");

    // Optional header via `{@render header?.()}` renders once; second ListView has null header.
    assert_eq!(app.find_by_class("list-header").len(), 1);
    assert_eq!(
        app.text_content(app.one_by_class("list-header")),
        "Tasks"
    );

    // Implicit component snippets: Card receives both `.header(...)` and `.children(...)`.
    assert_eq!(
        app.text_content(app.one_by_class("card-header")),
        "Card Header"
    );
    assert_eq!(app.text_content(app.one_by_class("card-body")), "Body");

    // Snippet2<Task, Integer> renders both task and index, plus `{@const}` label inside snippet.
    let rows_initial = app.find_by_class("row");
    assert_eq!(rows_initial.len(), 2);
    let texts_initial: Vec<String> = rows_initial
        .iter()
        .map(|&id| app.text_content(id))
        .collect();
    assert_eq!(texts_initial, vec!["ALPHA0", "BETA1"]);

    let each_labels_initial: Vec<String> = app
        .find_by_class("each-label")
        .iter()
        .map(|&id| app.text_content(id))
        .collect();
    assert_eq!(each_labels_initial, vec!["ALPHA", "BETA"]);

    // Reactive update to `item` inside `{#each}` updates snippet DOM in place without remounting.
    let rename_btn = app.one_by_class("rename");
    let out_rename = click_node(&mut app, rename_btn);
    let rows_after_rename = app.find_by_class("row");
    assert_eq!(
        rows_after_rename, rows_initial,
        "same snippet row DOM nodes reused on item update (no remount)"
    );
    assert_eq!(app.text_content(rows_after_rename[0]), "ALPHA-10");
    assert_eq!(app.text_content(rows_after_rename[1]), "BETA1");
    assert!(
        !out_rename
            .commands
            .iter()
            .any(|c| matches!(c, DomCommand::RemoveNode { .. } | DomCommand::CreateElement { .. })),
        "in-place reactive update emits no create/remove DOM commands: {:?}",
        out_rename.commands
    );

    let each_labels_after: Vec<String> = app
        .find_by_class("each-label")
        .iter()
        .map(|&id| app.text_content(id))
        .collect();
    assert_eq!(each_labels_after, vec!["ALPHA-1", "BETA"]);

    // Reactive update to `i` (index) reuses keyed entries and updates snippet args in place.
    let old_row_ids = app.find_by_class("row");
    let prepend_btn = app.one_by_class("prepend");
    let out_prepend = click_node(&mut app, prepend_btn);
    let rows_after_prepend = app.find_by_class("row");
    assert_eq!(rows_after_prepend.len(), 3);
    assert!(
        old_row_ids
            .iter()
            .all(|id| rows_after_prepend.contains(id)),
        "existing keyed snippet rows reused on prepend: old={old_row_ids:?} new={rows_after_prepend:?}"
    );
    assert_eq!(
        app.text_content(rows_after_prepend[0]),
        "NEW0"
    );
    // Find old alpha row (key 1) and check its index arg updated 0 -> 1.
    let alpha_row = rows_after_prepend
        .iter()
        .copied()
        .find(|&id| {
            app.text_content(app.one_descendant_by_class(id, "label")) == "ALPHA-1"
        })
        .expect("alpha row still present");
    assert_eq!(
        app.text_content(app.one_descendant_by_class(alpha_row, "idx")),
        "1",
        "snippet index argument updated reactively in place"
    );
    let beta_row = rows_after_prepend
        .iter()
        .copied()
        .find(|&id| app.text_content(id) == "BETA2")
        .expect("beta row updated index 1 -> 2 in place");
    assert!(old_row_ids.contains(&beta_row));
    assert!(
        old_row_ids.contains(&alpha_row),
        "existing snippet row DOM node reused on index update"
    );
    assert!(
        out_prepend
            .commands
            .iter()
            .any(|c| matches!(c, DomCommand::InsertBefore { .. } | DomCommand::CreateElement { .. })),
        "prepend creates/moves new row"
    );

    let dispose_out = app.dispose().expect("dispose");
    assert_eq!(dispose_out.registered_count, 0);
    assert!(app.arena().root_children().is_empty());
}

const INLINE_BIND_DIRECTIVES_FIXTURE: &str = r#"
<script>
    package demo;

    String draft = $state("hello");
    int qty = $state(1);
    double price = $state(1.5);
    boolean done = $state(false);
    String choice = $state("a");
    String bio = $state("bio");
    String combo = $state("");
    String log = $state("");

    void clearDraft() {
        draft = "";
    }

    void flipDone() {
        done = !done;
    }
</script>

<div class="form">
    <input class="draft" bind:value={draft} />
    <input class="qty" bind:value={qty} />
    <input class="price" bind:value={price} />
    <input class="done" type="checkbox" bind:checked={done} />
    <input class="combo" bind:value={combo} oninput={(e) -> log = e.value()} />
    <select class="pick" bind:value={choice}>
        <option value="a">Alpha</option>
        <option value="b">Beta</option>
    </select>
    <textarea class="bio" bind:value={bio}></textarea>
    <button class="clear" onclick={clearDraft}>Clear</button>
    <button class="flip" onclick={flipDone}>Flip</button>
    <p class="draft-out">{draft}</p>
    <p class="qty-out">{qty}</p>
    <p class="price-out">{price}</p>
    <p class="done-out">{done}</p>
    <p class="choice-out">{choice}</p>
    <p class="bio-out">{bio}</p>
    <p class="combo-out">{combo}:{log}</p>
</div>
"#;

#[test]
fn inline_fixture_bind_value_checked_composition_and_primitive_conversion() {
    let mut app = mount_inline("BindDirectives", INLINE_BIND_DIRECTIVES_FIXTURE)
        .expect("mount bind directives fixture");

    let draft_input = app.one_by_class("draft");
    assert_eq!(app.attr(draft_input, "value"), Some("hello"));
    let qty_input = app.one_by_class("qty");
    assert_eq!(app.attr(qty_input, "value"), Some("1"));
    let price_input = app.one_by_class("price");
    assert_eq!(app.attr(price_input, "value"), Some("1.5"));
    let done_input = app.one_by_class("done");
    assert_eq!(app.attr(done_input, "checked"), Some("false"));
    let combo_input = app.one_by_class("combo");
    assert_eq!(app.attr(combo_input, "value"), Some(""));

    // String bind:value updates state on EVENT_INPUT.
    let draft_cb = app
        .callback(draft_input, EVENT_INPUT)
        .expect("bound input has onInput callback");
    let out = app.input(draft_cb, "world").expect("dispatch INPUT");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, key, value }
            if *node_id == draft_input && key == "value" && value == "world"
    )));
    assert_eq!(app.attr(draft_input, "value"), Some("world"));
    assert_eq!(app.text_content(app.one_by_class("draft-out")), "world");

    // Programmatic draft = "" reflects back into the native input value.
    let clear_btn = app.one_by_class("clear");
    click_node(&mut app, clear_btn);
    assert_eq!(app.attr(draft_input, "value"), Some(""));
    assert_eq!(app.text_content(app.one_by_class("draft-out")), "");

    // int bind:value parses valid numbers and tolerates empty/partial text.
    let qty_cb = app
        .callback(qty_input, EVENT_INPUT)
        .expect("qty input has onInput callback");
    let out = app.input(qty_cb, "42").expect("dispatch valid int INPUT");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { value, .. } if value == "42"
    )));
    assert_eq!(app.text_content(app.one_by_class("qty-out")), "42");
    app.input(qty_cb, "").expect("empty transient edit must not throw");
    assert_eq!(app.text_content(app.one_by_class("qty-out")), "42");
    app.input(qty_cb, "-").expect("partial '-' edit must not throw");
    assert_eq!(app.text_content(app.one_by_class("qty-out")), "42");
    app.input(qty_cb, "7").expect("next valid int edit");
    assert_eq!(app.text_content(app.one_by_class("qty-out")), "7");
    assert_eq!(app.attr(qty_input, "value"), Some("7"));

    // double bind:value uses safe parsing too.
    let price_cb = app
        .callback(price_input, EVENT_INPUT)
        .expect("price input has onInput callback");
    app.input(price_cb, "2.75").expect("valid double INPUT");
    assert_eq!(app.text_content(app.one_by_class("price-out")), "2.75");
    app.input(price_cb, "-").expect("partial double edit must not throw");
    assert_eq!(app.text_content(app.one_by_class("price-out")), "2.75");

    // bind:checked round-trips boolean state and reflects programmatic flips back.
    let done_cb = app
        .callback(done_input, EVENT_CHANGE)
        .expect("bound checkbox has onChange callback");
    let out = app.change(done_cb, "true").expect("dispatch CHANGE true");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, key, value }
            if *node_id == done_input && key == "checked" && value == "true"
    )));
    assert_eq!(app.attr(done_input, "checked"), Some("true"));
    assert_eq!(app.text_content(app.one_by_class("done-out")), "true");
    app.change(done_cb, "false").expect("dispatch CHANGE false");
    assert_eq!(app.attr(done_input, "checked"), Some("false"));
    assert_eq!(app.text_content(app.one_by_class("done-out")), "false");
    let flip_btn = app.one_by_class("flip");
    click_node(&mut app, flip_btn);
    assert_eq!(app.attr(done_input, "checked"), Some("true"));
    assert_eq!(app.text_content(app.one_by_class("done-out")), "true");

    // Composed bind:value + explicit oninput updates binding first, then user handler.
    let combo_cb = app
        .callback(combo_input, EVENT_INPUT)
        .expect("combo input has onInput callback");
    let out = app.input(combo_cb, "typed").expect("dispatch composed INPUT");
    assert_eq!(app.text_content(app.one_by_class("combo-out")), "typed:typed");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, value, .. }
            if *node_id == combo_input && value == "typed"
    )));

    // select bind:value wires onChange.
    let select = app.one_by_class("pick");
    assert_eq!(app.attr(select, "value"), Some("a"));
    let select_cb = app
        .callback(select, EVENT_CHANGE)
        .expect("bound select has onChange callback");
    let out = app.change(select_cb, "b").expect("dispatch select CHANGE");
    assert!(out.commands.iter().any(|c| matches!(
        c,
        DomCommand::SetAttr { node_id, key, value }
            if *node_id == select && key == "value" && value == "b"
    )));
    assert_eq!(app.attr(select, "value"), Some("b"));
    assert_eq!(app.text_content(app.one_by_class("choice-out")), "b");

    // textarea bind:value wires onInput.
    let bio = app.one_by_class("bio");
    assert_eq!(app.attr(bio, "value"), Some("bio"));
    let bio_cb = app
        .callback(bio, EVENT_INPUT)
        .expect("bound textarea has onInput callback");
    app.input(bio_cb, "line1\nline2").expect("multiline textarea INPUT");
    assert_eq!(app.attr(bio, "value"), Some("line1\nline2"));
    assert_eq!(app.text_content(app.one_by_class("bio-out")), "line1\nline2");

    // 8 bound inputs (draft, qty, price, done, combo, select, bio) = 7 handlers; clear/flip = 2.
    assert_eq!(app.registered_count(), 9);

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}

const BINDABLE_COUNTER_CHILD: &str = r#"
<script>
    package demo;

    int value = $bindable(0);

    void inc() {
        value++;
    }
</script>

<div class="counter">
    <p class="child-count">{value}</p>
    <button class="child-inc" onclick={inc}>Inc</button>
</div>
"#;

const BINDABLE_PARENT: &str = r#"
<script>
    package demo;

    int count = $state(5);

    void bumpParent() {
        count += 10;
    }
</script>

<div class="bind-parent">
    <p class="parent-count">{count}</p>
    <button class="bump-parent" onclick={bumpParent}>Bump</button>
    <div class="bound-wrap">
        <CounterInput bind:value={count} />
    </div>
    <div class="unbound-wrap">
        <CounterInput />
    </div>
</div>
"#;

#[test]
fn inline_fixture_bindable_props_bound_and_unbound_round_trip() {
    let mut app = E2eProject::inline("BindParent", BINDABLE_PARENT)
        .with_inline_component("CounterInput", BINDABLE_COUNTER_CHILD)
        .entry("BindParent")
        .mount()
        .expect("mount bindable props fixture");

    let bound_wrap = app.one_by_class("bound-wrap");
    let unbound_wrap = app.one_by_class("unbound-wrap");
    let bound_count = app.one_descendant_by_class(bound_wrap, "child-count");
    let unbound_count = app.one_descendant_by_class(unbound_wrap, "child-count");
    let bound_inc = app.one_descendant_by_class(bound_wrap, "child-inc");
    let unbound_inc = app.one_descendant_by_class(unbound_wrap, "child-inc");
    let parent_count = app.one_by_class("parent-count");

    assert_eq!(app.text_content(parent_count), "5");
    assert_eq!(app.text_content(bound_count), "5", "bound child sees parent value");
    assert_eq!(app.text_content(unbound_count), "0", "unbound child uses $bindable(0) default");

    // Child mutation with value++ flows reactively to parent state.
    click_node(&mut app, bound_inc);
    assert_eq!(app.text_content(bound_count), "6");
    assert_eq!(app.text_content(parent_count), "6");
    assert_eq!(app.text_content(unbound_count), "0", "unbound child isolated from parent");

    // Unbound child uses and mutates its local binding default.
    click_node(&mut app, unbound_inc);
    assert_eq!(app.text_content(unbound_count), "1");
    assert_eq!(app.text_content(parent_count), "6");

    // Parent state updates flow into bound child and leave unbound child untouched.
    let bump = app.one_by_class("bump-parent");
    click_node(&mut app, bump);
    assert_eq!(app.text_content(parent_count), "16");
    assert_eq!(app.text_content(bound_count), "16");
    assert_eq!(app.text_content(unbound_count), "1");

    // 3 buttons: parent bump + bound child inc + unbound child inc.
    assert_eq!(app.registered_count(), 3);
    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
}

const BIND_THIS_FIXTURE: &str = r#"
<script>
    package demo;

    boolean show = $state(true);
    Element stateEl = $state(null);
    Element plainEl;
    String plainStatus = $state("none");

    void toggle() {
        show = !show;
    }

    void checkPlain() {
        plainStatus = plainEl == null ? "none" : "mounted";
    }
</script>

<div class="ref-host">
    <button class="toggle" onclick={toggle}>Toggle</button>
    <button class="check-plain" onclick={checkPlain}>Check plain</button>
    <p class="state-ref">{stateEl != null ? "mounted" : "none"}</p>
    <p class="plain-ref">{plainStatus}</p>
    {#if show}
        <div class="state-target" bind:this={stateEl}>State target</div>
        <div class="plain-target" bind:this={plainEl}>Plain target</div>
    {/if}
</div>
"#;

#[test]
fn inline_fixture_bind_this_populates_on_mount_and_nulls_on_unmount() {
    let mut app = mount_inline("BindThis", BIND_THIS_FIXTURE).expect("mount bind:this fixture");

    assert_eq!(app.find_by_class("state-target").len(), 1);
    assert_eq!(app.find_by_class("plain-target").len(), 1);
    assert_eq!(app.text_content(app.one_by_class("state-ref")), "mounted");

    let check_btn = app.one_by_class("check-plain");
    click_node(&mut app, check_btn);
    assert_eq!(app.text_content(app.one_by_class("plain-ref")), "mounted");

    // Unmount the {#if} branch: cleanup resets both $state and plain Element refs to null.
    let toggle = app.one_by_class("toggle");
    click_node(&mut app, toggle);
    assert!(app.find_by_class("state-target").is_empty());
    assert!(app.find_by_class("plain-target").is_empty());
    assert_eq!(
        app.text_content(app.one_by_class("state-ref")),
        "none",
        "$state bind:this target reset on unmount"
    );
    click_node(&mut app, check_btn);
    assert_eq!(
        app.text_content(app.one_by_class("plain-ref")),
        "none",
        "plain field bind:this target reset on unmount"
    );

    // Remounting populates both references again.
    click_node(&mut app, toggle);
    assert_eq!(app.text_content(app.one_by_class("state-ref")), "mounted");
    click_node(&mut app, check_btn);
    assert_eq!(app.text_content(app.one_by_class("plain-ref")), "mounted");

    app.dispose().expect("dispose");
    assert_eq!(app.registered_count(), 0);
    assert!(app.arena().root_children().is_empty());
}

const AWAIT_FIXTURE: &str = r#"
<script>
    package demo;
    import java.util.concurrent.CompletableFuture;

    CompletableFuture<String> current = $state(CompletableFuture.completedFuture("initial"));
    CompletableFuture<String> first;
    CompletableFuture<String> second;

    void startPending() {
        first = new CompletableFuture<>();
        current = first;
    }

    void switchFuture() {
        second = new CompletableFuture<>();
        current = second;
    }

    void completeFirst() {
        first.complete("stale");
    }

    void completeSecond() {
        second.complete("fresh");
    }

    void failFuture() {
        current = CompletableFuture.failedFuture(new IllegalStateException("boom"));
    }
</script>
<div>
    <button class="start" onclick={startPending}>Start</button>
    <button class="switch" onclick={switchFuture}>Switch</button>
    <button class="complete-first" onclick={completeFirst}>Complete first</button>
    <button class="complete-second" onclick={completeSecond}>Complete second</button>
    <button class="fail" onclick={failFuture}>Fail</button>
    {#await current}
        <p class="pending">Loading...</p>
    {:then value}
        <p class="result">{value}</p>
    {:catch err}
        <p class="error">Error: {err.getMessage()}</p>
    {/await}
</div>
"#;

#[test]
fn inline_fixture_await_completed_pending_stale_and_catch() {
    let mut app = mount_inline("AwaitApp", AWAIT_FIXTURE).expect("mount await fixture");

    // Already-completed future renders {:then} on initial mount without ever mounting {:pending}.
    assert_eq!(app.text_content(app.one_by_class("result")), "initial");
    assert!(app.find_by_class("pending").is_empty());
    assert!(
        !app.mount_commands().iter().any(|cmd| matches!(
            cmd,
            DomCommand::SetClass { class, .. } if class == "pending"
        )),
        "pending branch must never mount for already-completed future"
    );
    assert_eq!(app.registered_count(), 5, "only the 5 persistent buttons registered");

    // Pending future mounts {:pending}, then transitions to {:then}.
    let start = app.one_by_class("start");
    let out_start = click_node(&mut app, start);
    assert!(!out_start.commands.is_empty(), "pending branch mounted");
    assert_eq!(app.text_content(app.one_by_class("pending")), "Loading...");
    assert!(app.find_by_class("result").is_empty());

    // Switch to a newer future before the old one settles.
    let switch = app.one_by_class("switch");
    click_node(&mut app, switch);
    assert_eq!(app.find_by_class("pending").len(), 1);

    // Stale completion from superseded future is ignored.
    let complete_first = app.one_by_class("complete-first");
    let out_stale = click_node(&mut app, complete_first);
    assert!(
        !out_stale.commands.iter().any(|cmd| matches!(
            cmd,
            DomCommand::SetText { text, .. } if text == "stale"
        )),
        "stale completion must not render: {:?}",
        out_stale.commands
    );
    assert_eq!(app.find_by_class("pending").len(), 1, "still pending after stale");
    assert!(app.find_by_class("result").is_empty());

    // Fresh future completion transitions to {:then}.
    let complete_second = app.one_by_class("complete-second");
    click_node(&mut app, complete_second);
    assert!(app.find_by_class("pending").is_empty());
    assert_eq!(app.text_content(app.one_by_class("result")), "fresh");

    // Synchronously failed future renders {:catch} with unwrapped cause.
    let fail = app.one_by_class("fail");
    click_node(&mut app, fail);
    assert!(app.find_by_class("result").is_empty());
    assert_eq!(
        app.text_content(app.one_by_class("error")),
        "Error: boom"
    );

    let dispose = app.dispose().expect("dispose");
    assert_eq!(dispose.registered_count, 0);
    assert!(app.arena().root_children().is_empty());
}

const BOUNDARY_RISKY_VIEW: &str = r#"
<script>
    package demo;

    boolean failMount = $prop(false);
    boolean explode = $prop(false);

    Runnable riskyHandler() {
        if (Boolean.TRUE.equals(failMount)) {
            throw new IllegalStateException("mount boom");
        }
        return () -> {};
    }

    $effect(() -> {
        if (Boolean.TRUE.equals(explode)) {
            throw new IllegalStateException("effect boom");
        }
    });
</script>
<div class="risky">
    <button class="leak" onclick={() -> {}}>Leak</button>
    <button class="risky-action" onclick={riskyHandler()}>Risky</button>
    <p class="risky-text">risky ok</p>
</div>
"#;

const BOUNDARY_APP: &str = r#"
<script>
    package demo;

    String lastError = $state("none");
    boolean failMount = $state(true);
    boolean explode = $state(false);

    void onBoundaryError(Throwable err, Runnable reset) {
        lastError = err.getMessage();
    }

    void recoverMount() {
        failMount = false;
    }

    void triggerEffect() {
        explode = true;
    }

    void calm() {
        explode = false;
    }
</script>
<div class="boundary-host">
    <p class="last-error">{lastError}</p>
    <button class="recover-mount" onclick={recoverMount}>Recover mount</button>
    <button class="trigger" onclick={triggerEffect}>Trigger</button>
    <button class="calm" onclick={calm}>Calm</button>
    <jui:boundary onerror={(err, reset) -> onBoundaryError(err, reset)}>
        <RiskyView failMount={failMount} explode={explode} />
        {#snippet failed(Throwable err, Runnable reset)}
            <div class="boundary-failed">
                <p class="boundary-error">{err.getMessage()}</p>
                <button class="reset" onclick={reset}>Retry</button>
            </div>
        {/snippet}
    </jui:boundary>
</div>
"#;

#[test]
fn inline_fixture_boundary_catches_mount_and_effect_errors_disposes_and_resets() {
    let mut app = E2eProject::inline("App", BOUNDARY_APP)
        .with_inline_component("RiskyView", BOUNDARY_RISKY_VIEW)
        .entry("App")
        .mount()
        .expect("mount boundary fixture");

    // Constructor/mount exception caught: leaked node/listener removed, failed snippet rendered.
    assert!(app.find_by_class("risky").is_empty(), "failed primary subtree removed");
    assert!(app.find_by_class("leak").is_empty(), "leaked partial node removed");
    assert_eq!(app.text_content(app.one_by_class("last-error")), "mount boom");
    assert_eq!(app.text_content(app.one_by_class("boundary-error")), "mount boom");
    assert_eq!(
        app.registered_count(),
        4,
        "parent 3 buttons + failed reset; leaked primary listener disposed"
    );

    // Recover from mount error by clearing prop and clicking reset.
    let recover_mount = app.one_by_class("recover-mount");
    click_node(&mut app, recover_mount);
    let reset = app.one_by_class("reset");
    click_node(&mut app, reset);
    assert!(app.find_by_class("boundary-failed").is_empty(), "failed branch disposed");
    assert_eq!(app.find_by_class("risky").len(), 1, "primary remounted");
    assert_eq!(app.find_by_class("leak").len(), 1, "risky leak button present");
    assert_eq!(
        app.registered_count(),
        5,
        "parent 3 + risky leak + risky action listeners"
    );

    // Later reactive-effect exception is caught, disposes primary subtree/listeners.
    let trigger = app.one_by_class("trigger");
    let out_effect = click_node(&mut app, trigger);
    assert!(
        out_effect
            .commands
            .iter()
            .any(|cmd| matches!(cmd, DomCommand::RemoveNode { .. })),
        "failed primary nodes removed from DOM"
    );
    assert!(app.find_by_class("risky").is_empty(), "primary removed after effect error");
    assert!(app.find_by_class("leak").is_empty(), "leaked listener node removed");
    assert_eq!(app.text_content(app.one_by_class("last-error")), "effect boom");
    assert_eq!(app.text_content(app.one_by_class("boundary-error")), "effect boom");
    assert_eq!(
        app.registered_count(),
        4,
        "risky listeners disposed; failed reset registered"
    );

    // Calm effect, reset, then dispose everything.
    let calm = app.one_by_class("calm");
    click_node(&mut app, calm);
    let reset = app.one_by_class("reset");
    click_node(&mut app, reset);
    assert_eq!(app.find_by_class("risky").len(), 1, "recovered after effect error");
    let dispose = app.dispose().expect("dispose");
    assert_eq!(dispose.registered_count, 0);
    assert!(app.arena().root_children().is_empty());
}

const SUBSCRIBER_PROBE_JAVA: &str = r#"
package demo;

import java.util.concurrent.atomic.AtomicInteger;

public final class Probe {
    public static final AtomicInteger starts = new AtomicInteger();
    public static final AtomicInteger stops = new AtomicInteger();
    public static final AtomicInteger renders = new AtomicInteger();
    public static volatile Runnable update;

    private Probe() {}

    public static void fireUpdate() {
        Runnable u = update;
        if (u != null) {
            u.run();
        }
    }

    public static int nextRender() {
        return renders.incrementAndGet();
    }

    public static String status() {
        return starts.get() + "/" + stops.get();
    }
}
"#;

const SUBSCRIBER_APP: &str = r#"
<script>
    package demo;
    import dev.jui.signal.Signal;

    boolean show = $state(true);
    String status = $state("init");

    Runnable subscribe = Signal.createSubscriber(update -> {
        Probe.starts.incrementAndGet();
        Probe.update = update;
        return () -> Probe.stops.incrementAndGet();
    });

    void toggle() {
        show = !show;
    }

    void fireUpdate() {
        Probe.fireUpdate();
    }

    void refreshStatus() {
        status = Probe.status();
    }

    String track() {
        subscribe.run();
        return "render-" + Probe.nextRender();
    }
</script>
<div>
    <button class="toggle" onclick={toggle}>Toggle</button>
    <button class="fire" onclick={fireUpdate}>Fire update</button>
    <button class="status-btn" onclick={refreshStatus}>Status</button>
    <span class="status">{status}</span>
    {#if show}
        <p class="tracked">{track()}</p>
    {/if}
</div>
"#;

#[test]
fn inline_fixture_create_subscriber_lifecycle_inside_if() {
    let mut app = E2eProject::inline("App", SUBSCRIBER_APP)
        .with_java("demo/Probe.java", SUBSCRIBER_PROBE_JAVA)
        .entry("App")
        .mount()
        .expect("mount createSubscriber fixture");

    assert_eq!(app.text_content(app.one_by_class("tracked")), "render-1");
    let status_btn = app.one_by_class("status-btn");
    click_node(&mut app, status_btn);
    assert_eq!(app.text_content(app.one_by_class("status")), "1/0");

    // External update triggers tracked effect re-run without restarting subscription.
    let fire = app.one_by_class("fire");
    click_node(&mut app, fire);
    assert_eq!(app.text_content(app.one_by_class("tracked")), "render-2");
    click_node(&mut app, status_btn);
    assert_eq!(app.text_content(app.one_by_class("status")), "1/0");

    // Owning {#if} unmount disposes effect and stops subscription automatically.
    let toggle = app.one_by_class("toggle");
    click_node(&mut app, toggle);
    assert!(app.find_by_class("tracked").is_empty());
    click_node(&mut app, status_btn);
    assert_eq!(app.text_content(app.one_by_class("status")), "1/1");

    // Remounting {#if} restarts subscription on first tracked read.
    click_node(&mut app, toggle);
    assert_eq!(app.text_content(app.one_by_class("tracked")), "render-3");
    click_node(&mut app, status_btn);
    assert_eq!(app.text_content(app.one_by_class("status")), "2/1");
    click_node(&mut app, fire);
    assert_eq!(app.text_content(app.one_by_class("tracked")), "render-4");

    let dispose = app.dispose().expect("dispose");
    assert_eq!(dispose.registered_count, 0);
    assert!(app.arena().root_children().is_empty());
}


#[test]
fn workbench_example_full_pipeline_e2e_smoke() {
    let mut app = E2eProject::from_dir(support::repo_root().join("examples/workbench"))
        .entry("App")
        .mount()
        .expect("workbench E2E pipeline (.jui -> javac + jui.toml JARs -> runtime -> DomArena) should succeed");

    // ---- Initial mount: sidebar/main split, 520-row scrollable DataList, icons, context, async ----
    let root = app.one_by_class("workbench");
    assert_eq!(app.element(root).tag, "div");
    let data_list = app.one_by_class("data-list");
    let list_classes = app.classes(data_list);
    assert!(list_classes.iter().any(|c| c == "overflow-y-auto"));
    assert!(list_classes.iter().any(|c| c == "min-h-0"));
    assert_eq!(app.find_by_class("task-row").len(), 520);
    let first_row = app.find_by_class("task-row")[0];
    assert_eq!(
        app.text_content(app.one_descendant_by_class(first_row, "task-title")),
        "[ ] Task 001 work"
    );
    assert_eq!(app.text_content(app.one_by_class("visible-count")), "Showing 520 of 520");
    assert_eq!(app.text_content(app.one_by_class("search-state")), "Search: bound");
    assert_eq!(
        app.text_content(app.one_by_class("async-load-result")),
        "Workspace ready — 520 tasks"
    );
    assert_eq!(app.text_content(app.one_by_class("async-save-result")), "No saves yet");
    assert_eq!(app.text_content(app.one_by_class("theme-label")), "Theme: midnight");
    assert_eq!(app.text_content(app.one_by_class("saved-label")), "Last save: never");
    let svg_sources: Vec<Option<&str>> = app
        .find_by_tag("svg")
        .into_iter()
        .map(|id| app.attr(id, "src"))
        .collect();
    assert!(svg_sources.contains(&Some("icons/search.svg")));
    assert!(svg_sources.contains(&Some("icons/plus.svg")));
    assert!(svg_sources.contains(&Some("icons/trash.svg")));
    assert_eq!(app.text_content(app.one_by_class("risky-preview")), "Preview healthy");

    // ---- Search live filter via bind:value + bind:this + @render row snippet ----
    let search = app.one_by_class("search-input");
    assert_eq!(app.attr(search, "placeholder"), Some("Search tasks..."));
    let search_cb = app
        .callback(search, EVENT_INPUT)
        .expect("search input has onInput callback");
    let search_out = app.input(search_cb, "Task 519").expect("type search query");
    assert!(!search_out.commands.is_empty());
    assert_eq!(app.attr(search, "value"), Some("Task 519"));
    assert_eq!(app.find_by_class("task-row").len(), 1);
    assert_eq!(
        app.text_content(app.one_descendant_by_class(app.one_by_class("task-row"), "task-title")),
        "[ ] Task 519 idea"
    );
    assert_eq!(app.text_content(app.one_by_class("visible-count")), "Showing 1 of 520");

    // Empty search result renders {#each}{:else} branch + empty snippet with check icon.
    let no_match = app.input(search_cb, "no-such-task-xyz").expect("type unmatched query");
    assert!(no_match.commands.iter().any(|c| matches!(c, DomCommand::RemoveNode { .. })));
    assert!(app.find_by_class("task-row").is_empty());
    assert_eq!(app.text_content(app.one_by_class("empty-text")), "No matching tasks");
    assert!(app.find_by_tag("svg").iter().any(|&id| app.attr(id, "src") == Some("icons/check.svg")));
    assert_eq!(app.text_content(app.one_by_class("visible-count")), "Showing 0 of 520");

    let clear_search_btn = app.one_by_class("clear-search");
    click_node(&mut app, clear_search_btn);
    assert_eq!(app.attr(search, "value"), Some(""));
    assert_eq!(app.find_by_class("task-row").len(), 520);

    // ---- <select bind:value={filter}> filters done/open ----
    let select = app.one_by_class("filter-select");
    let select_cb = app
        .callback(select, EVENT_CHANGE)
        .expect("filter select has onChange callback");
    app.change(select_cb, "done").expect("select done filter");
    assert_eq!(app.attr(select, "value"), Some("done"));
    assert_eq!(app.find_by_class("task-row").len(), 130);
    assert_eq!(app.text_content(app.one_by_class("visible-count")), "Showing 130 of 520");
    assert!(app
        .find_by_class("task-row")
        .iter()
        .all(|&row| app.classes(row).iter().any(|c| c == "done")));
    app.change(select_cb, "all").expect("select all filter");
    assert_eq!(app.find_by_class("task-row").len(), 520);

    // ---- <input type="checkbox" bind:checked={compact}> toggles compact class ----
    let checkbox = app.one_by_class("compact-check");
    assert_eq!(app.attr(checkbox, "checked"), Some("false"));
    let check_cb = app
        .callback(checkbox, EVENT_CHANGE)
        .expect("checkbox has onChange callback");
    app.change(check_cb, "true").expect("check compact");
    assert_eq!(app.attr(checkbox, "checked"), Some("true"));
    assert!(app.classes(root).iter().any(|c| c == "compact"));
    let first_row_id = app.find_by_class("task-row")[0];
    assert!(app
        .classes(first_row_id)
        .iter()
        .any(|c| c == "compact-row"));
    app.change(check_cb, "false").expect("uncheck compact");
    assert!(!app.classes(root).iter().any(|c| c == "compact"));

    // ---- Multi-line <textarea bind:value={notes}> ----
    let textarea = app.one_by_class("notes-input");
    let notes_cb = app
        .callback(textarea, EVENT_INPUT)
        .expect("notes textarea has onInput callback");
    let multiline = "line one\nline two\nline three";
    app.input(notes_cb, multiline).expect("type multiline notes");
    assert_eq!(app.attr(textarea, "value"), Some(multiline));
    assert_eq!(app.text_content(app.one_by_class("notes-preview")), multiline);

    // ---- Row selection + keyed detail update ----
    let second_row = app.find_by_class("task-row")[1];
    let second_select = app.one_descendant_by_class(second_row, "task-select");
    click_node(&mut app, second_select);
    assert_eq!(app.text_content(app.one_by_class("selected-title")), "Task 002 personal");
    let second_row_id = app.find_by_class("task-row")[1];
    assert!(app
        .classes(second_row_id)
        .iter()
        .any(|c| c == "selected"));
    let open_dialog_btn = app.one_by_class("open-dialog");
    assert_eq!(app.attr(open_dialog_btn, "disabled"), Some("false"));

    // ---- Tabs component: bind:active + @const + @render tabLabel ----
    let tab_buttons = app.find_by_class("tab-btn");
    assert_eq!(tab_buttons.len(), 2);
    assert!(app.classes(tab_buttons[0]).iter().any(|c| c == "active"));
    click_node(&mut app, tab_buttons[1]);
    assert!(app.find_by_class("stats-panel").len() == 1);
    assert_eq!(app.text_content(app.one_by_class("stats-total")), "Total: 520");
    assert_eq!(app.text_content(app.one_by_class("stats-open")), "Open: 390");
    assert_eq!(app.text_content(app.one_by_class("stats-done")), "Done: 130");
    assert_eq!(app.text_content(app.one_by_class("stats-visible")), "Visible: 520");
    assert_eq!(app.text_content(app.one_by_class("stats-theme")), "Theme: midnight");
    assert_eq!(app.text_content(app.one_by_class("stats-revision")), "Revision: 1");
    assert_eq!(app.text_content(app.one_by_class("stats-mounts")), "Mounts: 1");
    assert!(app.find_by_class("task-row").is_empty(), "tasks view unmounted/suspended?");
    let tasks_tab = app.find_by_class("tab-btn")[0];
    click_node(&mut app, tasks_tab);
    assert_eq!(app.find_by_class("task-row").len(), 520);

    // ---- Dialog component: bind:open + content snippet + confirm/close ----
    let open_dialog = app.one_by_class("open-dialog");
    click_node(&mut app, open_dialog);
    assert_eq!(app.find_by_class("dialog").len(), 1);
    assert_eq!(app.text_content(app.one_by_class("dialog-title")), "Task 002 personal");
    assert_eq!(
        app.text_content(app.one_by_class("dialog-selection")),
        "Editing: Task 002 personal"
    );
    assert_eq!(app.text_content(app.one_by_class("dialog-notes")), "Notes for task 2");
    let dialog_confirm = app.one_by_class("dialog-confirm");
    click_node(&mut app, dialog_confirm);
    assert!(app.find_by_class("dialog").is_empty(), "confirm closes dialog");
    assert_eq!(app.text_content(app.one_by_class("selected-notes")), multiline);

    click_node(&mut app, open_dialog);
    assert_eq!(app.find_by_class("dialog").len(), 1);
    let root_key_cb = app
        .callback(root, EVENT_KEYDOWN)
        .expect("root has global onkeydown handler");
    app.keydown(root_key_cb, "escape").expect("press Escape");
    assert!(app.find_by_class("dialog").is_empty(), "Escape closes dialog");
    assert_eq!(app.text_content(app.one_by_class("shortcut-hint")), "Dialog closed (Escape)");

    // ---- Global shortcuts: Ctrl+K focuses/announces search, Tab cycles focus ----
    app.keydown(root_key_cb, "k|1|0|0|0").expect("press Ctrl+K");
    assert!(app
        .classes(app.one_by_class("search-input"))
        .iter()
        .any(|c| c == "search-focus"));
    assert_eq!(
        app.text_content(app.one_by_class("shortcut-hint")),
        "Search focused (Ctrl+K)"
    );
    app.keydown(root_key_cb, "tab|0|1|0|0").expect("press Shift+Tab");
    assert_eq!(
        app.text_content(app.one_by_class("shortcut-hint")),
        "Focus cycle backward"
    );
    app.keydown(root_key_cb, "escape").expect("Escape clears search focus when dialog closed");
    assert!(!app
        .classes(app.one_by_class("search-input"))
        .iter()
        .any(|c| c == "search-focus"));
    assert_eq!(
        app.text_content(app.one_by_class("shortcut-hint")),
        "Search focus cleared (Escape)"
    );

    // ---- Async save/load via {#await CompletableFuture} + external JSON JAR ----
    let save_btn = app.one_by_class("save-btn");
    click_node(&mut app, save_btn);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while app.find_by_class("async-save-result").is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.pump().expect("pump async save completion");
    }
    let save_text = app.text_content(app.one_by_class("async-save-result"));
    assert!(
        save_text.starts_with("Saved 520 tasks (") && save_text.contains("bytes, revision 2"),
        "unexpected save summary: {save_text}"
    );
    assert_eq!(app.text_content(app.one_by_class("saved-label")), "Last save: rev 2");
    let reload_btn = app.one_by_class("reload-btn");
    click_node(&mut app, reload_btn);
    assert_eq!(
        app.text_content(app.one_by_class("async-load-result")),
        "Reloaded 520 tasks (visible 520)"
    );

    // ---- Theme store via Context.set/Context.get + ReactiveMap + style: directive ----
    let theme_toggle = app.one_by_class("theme-toggle");
    click_node(&mut app, theme_toggle);
    assert!(app.classes(root).iter().any(|c| c == "light"));
    assert_eq!(app.text_content(app.one_by_class("theme-label")), "Theme: light");
    assert!(
        app.attr(app.one_by_class("theme-dot"), "style")
            .unwrap_or("")
            .contains("#f9e2af")
    );
    click_node(&mut app, theme_toggle);
    assert_eq!(app.text_content(app.one_by_class("theme-label")), "Theme: midnight");

    // ---- <jui:boundary> fault isolation + failed snippet reset ----
    let trigger_error = app.one_by_class("trigger-error");
    click_node(&mut app, trigger_error);
    assert!(app.find_by_class("risky-preview").is_empty());
    assert_eq!(app.find_by_class("boundary-failed").len(), 1);
    assert_eq!(
        app.text_content(app.one_by_class("boundary-error")),
        "Workbench preview exploded"
    );
    assert_eq!(
        app.text_content(app.one_by_class("boundary-last")),
        "Workbench preview exploded"
    );
    let boundary_reset = app.one_by_class("boundary-reset");
    click_node(&mut app, boundary_reset);
    assert!(app.find_by_class("boundary-failed").is_empty());
    assert_eq!(app.text_content(app.one_by_class("risky-preview")), "Preview healthy");

    // ---- ReactiveList mutations: toggle/add/remove/clear done ----
    let first_row = app.find_by_class("task-row")[0];
    let first_toggle = app.one_descendant_by_class(first_row, "task-toggle");
    click_node(&mut app, first_toggle);
    assert_eq!(
        app.text_content(app.one_descendant_by_class(app.find_by_class("task-row")[0], "task-title")),
        "[x] Task 001 work"
    );
    let add_task = app.one_by_class("add-task");
    click_node(&mut app, add_task);
    assert_eq!(app.find_by_class("task-row").len(), 521);
    assert_eq!(app.text_content(app.one_by_class("visible-count")), "Showing 521 of 521");
    assert_eq!(
        app.text_content(app.one_descendant_by_class(app.find_by_class("task-row")[0], "task-title")),
        "[ ] Task 521 new"
    );

    // Remove the newly added top task (also verifies selectedId reset when selected task removed).
    let added_row = app.find_by_class("task-row")[0];
    let added_remove = app.one_descendant_by_class(added_row, "task-remove");
    click_node(&mut app, added_remove);
    assert_eq!(app.find_by_class("task-row").len(), 520);
    assert_eq!(app.text_content(app.one_by_class("selected-title")), "No task selected");

    // Select a completed task (Task 001 was toggled to done above), then clear all done tasks.
    let done_row = app.find_by_class("task-row")[0];
    let done_select = app.one_descendant_by_class(done_row, "task-select");
    click_node(&mut app, done_select);
    assert_eq!(app.text_content(app.one_by_class("selected-title")), "Task 001 work");
    let clear_done = app.one_by_class("clear-done");
    click_node(&mut app, clear_done);
    // 130 originally done + Task 001 toggled to done = 131 cleared -> 389 remaining.
    assert_eq!(app.find_by_class("task-row").len(), 389);
    assert_eq!(app.text_content(app.one_by_class("visible-count")), "Showing 389 of 389");
    assert_eq!(app.text_content(app.one_by_class("selected-title")), "No task selected");
    assert_eq!(app.attr(app.one_by_class("clear-done"), "disabled"), Some("true"));

    // ---- Dispose: zero leaked handlers, cleared DOM, onDestroy ran ----
    let dispose = app.dispose().expect("dispose workbench root owner");
    assert_eq!(dispose.registered_count, 0, "EventRegistry leaked handlers");
    assert_eq!(app.refresh_registered_count().unwrap(), 0);
    assert!(app.arena().root_children().is_empty());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < deadline && !app.driver_stderr().contains("workbench:destroyed") {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        app.driver_stderr().contains("workbench:destroyed"),
        "expected onDestroy output, stderr:\n{}",
        app.driver_stderr()
    );
}
