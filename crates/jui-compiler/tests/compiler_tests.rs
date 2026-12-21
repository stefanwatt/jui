use std::path::Path;

use jui_compiler::{compile_component, compile_file};
use jui_compiler::ast::RewriteEnv;
use jui_compiler::script::{box_java_type, rewrite_expression, rewrite_method};
use jui_compiler::style::scope_selector;

#[test]
fn compiles_example_app_jui() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/counter/App.jui");
    let out = compile_file(&path).expect("App.jui should compile cleanly");

    assert_eq!(out.component_name, "App");
    assert_eq!(out.package_name.as_deref(), Some("counter"));
    let scope = out.scope_class.as_ref().expect("App.jui has <style>");
    assert!(scope.starts_with("jui-"));
    assert_eq!(scope.len(), 10);

    let java = &out.java_source;
    // Package, class & imports
    assert!(java.contains("package counter;"));
    assert!(java.contains("public class App implements Component"));
    assert!(java.contains("import counter.components.TodoRow;"));
    assert!(java.contains("import counter.model.Task;"));
    assert!(java.contains("import java.util.List;"));
    assert!(java.contains("import java.util.ArrayList;"));
    assert!(java.contains("import dev.jui.dom.AnchorNode;"));

    // State & derived fields + constructors
    assert!(java.contains("private final State<Integer> count;"));
    assert!(java.contains("private final State<String> draft;"));
    assert!(java.contains("private final State<List<Task>> items;"));
    assert!(java.contains("int nextId = 4;"));
    assert!(java.contains("private final Derived<Integer> doubled;"));
    assert!(java.contains("private final Derived<Boolean> isEmpty;"));
    assert!(java.contains("public App() {"));
    assert!(java.contains("public App(Props props) {"));
    assert!(java.contains("this.count = Signal.<Integer>state(0);"));
    assert!(java.contains("this.doubled = Signal.<Integer>derived(() -> (this.count.get() * 2));"));
    assert!(java.contains("this.isEmpty = Signal.<Boolean>derived(() -> (this.items.get().isEmpty()));"));

    // Effect in mount
    assert!(java.contains("Signal.effect(() -> {"));
    assert!(java.contains("this.count.get()"));
    assert!(java.contains("this.doubled.get()"));

    // Methods rewritten properly
    assert!(java.contains("if (this.draft.get() == null || this.draft.get().isBlank()) return;"));
    assert!(java.contains("var next = new ArrayList<>(this.items.get());"));
    assert!(java.contains("next.add(new Task(nextId++, this.draft.get().trim(), false));"));
    assert!(java.contains("this.items.set(next);"));
    assert!(java.contains("this.draft.set(\"\");"));
    assert!(java.contains("for (Task task : this.items.get())"));
    assert!(java.contains("next.add(task.id() == id ? task.toggle() : task);"));
    assert!(java.contains("if (task.id() != id)"));

    // Event handlers
    assert!(java.contains(".onClick(() -> this.count.update(__v -> __v + 1));"));
    assert!(java.contains(".onClick(() -> this.count.update(__v -> __v - 1));"));
    assert!(java.contains(".onClick(() -> this.count.set(0));"));
    assert!(java.contains(".onClick(this::addItem);"));
    assert!(java.contains(".onInput((e) -> this.draft.set(e.value()));"));

    // Reactive value attribute and static placeholder
    assert!(java.contains(".setAttr(\"value\", String.valueOf(this.draft.get()))"));
    assert!(java.contains(".setAttr(\"placeholder\", \"Type a new task...\");"));

    // Control flow & child component
    assert!(java.contains("AnchorNode __anchor_"));
    assert!(java.contains("Dom.mountIf("));
    assert!(java.contains("() -> (this.isEmpty.get()),"));
    assert!(java.contains("Dom.mountEach("));
    assert!(java.contains("new TodoRow(new TodoRow.Props()"));
    assert!(java.contains(".index(() -> (__each_i.get()))"));
    assert!(java.contains(".task(() -> (__each_task.get()))"));
    assert!(java.contains(".onToggle(() -> toggleItem(__each_task.get().id()))"));
    assert!(java.contains(".onRemove(() -> removeItem(__each_task.get().id()))"));

    // Scoped styles
    assert!(java.contains("private static boolean __stylesRegistered = false;"));
    assert!(java.contains(&format!("Dom.registerCssRule(\".app-shell.{scope}\"")));
    assert!(java.contains(&format!("Dom.registerCssRule(\".btn.{scope}:hover\"")));
    assert!(java.contains(&format!("Dom.registerCssRule(\".btn-primary.{scope}:hover\"")));
    assert!(java.contains(&format!("app-shell {scope}")));

    // Source line mapping comments
    assert!(java.contains("// @src App.jui:"));
}

#[test]
fn compiles_example_todo_row_jui() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/counter/components/TodoRow.jui");
    let out = compile_file(&path).expect("TodoRow.jui should compile cleanly");

    assert_eq!(out.component_name, "TodoRow");
    assert_eq!(out.package_name.as_deref(), Some("counter.components"));
    let scope = out.scope_class.as_ref().expect("TodoRow.jui has <style>");
    let java = &out.java_source;

    assert!(java.contains("package counter.components;"));
    assert!(java.contains("import counter.model.Task;"));

    // Props builder overloads
    assert!(java.contains("public Props index(Supplier<Integer> supplier)"));
    assert!(java.contains("public Props index(Integer value)"));
    assert!(java.contains("public Props task(Supplier<Task> supplier)"));
    assert!(java.contains("public Props task(Task value)"));
    assert!(java.contains("public Props onToggle(Supplier<Runnable> supplier)"));
    assert!(java.contains("public Props onToggle(Runnable value)"));
    assert!(java.contains("public Props onRemove(Supplier<Runnable> supplier)"));
    assert!(java.contains("public Props onRemove(Runnable value)"));
    assert!(java.contains("public Props children(Slot children)"));

    // Required vs default prop initialization
    assert!(java.contains("Objects.requireNonNull(__props.index"));
    assert!(java.contains("Objects.requireNonNull(__props.task"));
    assert!(java.contains("if (__props.onToggle != null)"));
    assert!(java.contains("this.onToggle = () -> { return () -> {}; };"));
    assert!(java.contains("if (__props.onRemove != null)"));
    assert!(java.contains("this.onRemove = () -> { return () -> {}; };"));

    // Interpolations and Runnable prop onclick
    assert!(java.contains("this.task.get().statusBadge()"));
    assert!(java.contains("this.index.get() + 1"));
    assert!(java.contains("this.task.get().title()"));
    assert!(java.contains("Runnable __cb = this.onToggle.get(); if (__cb != null) __cb.run();"));
    assert!(java.contains("Runnable __cb = this.onRemove.get(); if (__cb != null) __cb.run();"));

    // Scoped CSS
    assert!(java.contains(&format!("Dom.registerCssRule(\".toggle-btn.{scope}:hover\"")));
    assert!(java.contains(&format!("Dom.registerCssRule(\".remove-btn.{scope}:hover\"")));
}

#[test]
fn rewriter_handles_shadowing_and_member_access() {
    let mut env = RewriteEnv::default();
    env.state_fields.insert("count".to_string());
    env.state_fields.insert("items".to_string());
    env.derived_fields.insert("doubled".to_string());
    env.prop_fields.insert("index".to_string());

    // Method parameter shadows state field, `this.count` still accesses state field
    let method = r#"
void test(int count) {
    int a = count + 1;
    int b = this.count + doubled + index;
    this.count += a;
    count++;
    foo.count();
    int c = obj.count;
    for (int items = 0; items < 5; items++) {
        System.out.println(items);
    }
    for (String x : items) {
        System.out.println(x);
    }
    try {
        int local = doubled;
        int doubled = 99;
        int after = doubled;
    } catch (Exception index) {
        System.out.println(index.getMessage());
    }
}
"#;
    let rewritten = rewrite_method(method, &env).expect("method rewrite succeeds");

    // Parameter `count` stays unrewritten
    assert!(rewritten.contains("int a = count + 1;"), "got:\n{rewritten}");
    assert!(rewritten.contains("count++;"), "got:\n{rewritten}");
    // Explicit `this.count` IS rewritten
    assert!(
        rewritten.contains("int b = this.count.get() + this.doubled.get() + this.index.get();"),
        "got:\n{rewritten}"
    );
    assert!(
        rewritten.contains("this.count.update(__v -> __v + (a));"),
        "got:\n{rewritten}"
    );
    // Method call name and field access after `.` NOT rewritten
    assert!(rewritten.contains("foo.count();"), "got:\n{rewritten}");
    assert!(rewritten.contains("int c = obj.count;"), "got:\n{rewritten}");
    // for-loop var shadows `items`
    assert!(rewritten.contains("System.out.println(items);"), "got:\n{rewritten}");
    // enhanced-for iterable IS rewritten
    assert!(rewritten.contains("for (String x : this.items.get())"), "got:\n{rewritten}");
    // local var `doubled` shadows AFTER its own initializer
    assert!(rewritten.contains("int local = this.doubled.get();"), "got:\n{rewritten}");
    assert!(rewritten.contains("int after = doubled;"), "got:\n{rewritten}");
    // catch parameter `index` shadows prop `index`
    assert!(rewritten.contains("index.getMessage()"), "got:\n{rewritten}");
}

#[test]
fn rewriter_handles_lambda_shadowing_and_compound_updates() {
    let mut env = RewriteEnv::default();
    env.state_fields.insert("x".to_string());
    env.state_fields.insert("y".to_string());

    assert_eq!(
        rewrite_expression("x = y + 1", &env).unwrap(),
        "this.x.set(this.y.get() + 1)"
    );
    assert_eq!(
        rewrite_expression("++x", &env).unwrap(),
        "this.x.update(__v -> __v + 1)"
    );
    assert_eq!(
        rewrite_expression("x--", &env).unwrap(),
        "this.x.update(__v -> __v - 1)"
    );
    assert_eq!(
        rewrite_expression("x *= y + 2", &env).unwrap(),
        "this.x.update(__v -> __v * (this.y.get() + 2))"
    );
    assert_eq!(
        rewrite_expression("(x) -> x + y", &env).unwrap(),
        "(x) -> x + this.y.get()"
    );
    assert_eq!(
        rewrite_expression("x -> x + y", &env).unwrap(),
        "x -> x + this.y.get()"
    );
}

#[test]
fn compiles_if_else_if_else_and_slot_and_nested_each() {
    let src = r#"
<script>
    package demo.ui;
    import java.util.List;

    int status = $state(0);
    List<List<String>> grid = $state(List.of());
</script>

<div class="wrapper">
    <slot />
    {#if status == 0}
        <p>Zero</p>
    {:else if status == 1}
        <p>One</p>
    {:else}
        <p>Other</p>
    {/if}

    {#each grid as row, i}
        <div class="row">
            {#each row as cell, i (cell)}
                <span>{i}: {cell}</span>
            {/each}
        </div>
    {/each}
</div>
"#;

    let out = compile_component("GridPanel", src).expect("should compile");
    assert_eq!(out.package_name.as_deref(), Some("demo.ui"));
    assert!(out.scope_class.is_none());

    let java = &out.java_source;
    assert!(java.contains("package demo.ui;"));
    assert!(java.contains("if (this.__children != null) {"));
    assert!(java.contains("this.__children.mount("));
    // Nested mountIf for else-if
    assert_eq!(java.matches("Dom.mountIf(").count(), 2);
    assert!(java.contains("() -> (this.status.get() == 0),"));
    assert!(java.contains("() -> (this.status.get() == 1),"));
    // Nested mountEach uses distinct index parameter names so Java compiles cleanly
    assert_eq!(java.matches("Dom.mountEach(").count(), 2);
    assert!(java.contains("__each_row"));
    assert!(java.contains("__each_i"));
    assert!(java.contains("__each_cell"));
    assert!(java.contains("__each_i_"));
}

#[test]
fn boxes_primitive_types_correctly() {
    assert_eq!(box_java_type("int"), "Integer");
    assert_eq!(box_java_type("boolean"), "Boolean");
    assert_eq!(box_java_type("double"), "Double");
    assert_eq!(box_java_type("float"), "Float");
    assert_eq!(box_java_type("long"), "Long");
    assert_eq!(box_java_type("char"), "Character");
    assert_eq!(box_java_type("byte"), "Byte");
    assert_eq!(box_java_type("short"), "Short");
    assert_eq!(box_java_type("String"), "String");
    assert_eq!(box_java_type("int[]"), "int[]");
    assert_eq!(box_java_type("List<String>"), "List<String>");
}

#[test]
fn scopes_css_selectors_accurately() {
    assert_eq!(scope_selector(".card", "jui-123456"), ".card.jui-123456");
    assert_eq!(
        scope_selector(".btn:hover", "jui-123456"),
        ".btn.jui-123456:hover"
    );
    assert_eq!(
        scope_selector("button:hover", "jui-123456"),
        "button.jui-123456:hover"
    );
    assert_eq!(
        scope_selector(".card > .title:hover", "jui-123456"),
        ".card.jui-123456 > .title.jui-123456:hover"
    );
}

#[test]
fn compiles_dynamic_class_onkeydown_event_handlers_and_component_children() {
    let src = r#"
<script>
    boolean active = $state(false);
    int clicks = $state(0);
    Runnable handler = () -> clicks++;

    void onEnter(KeyEvent e) {
        if ("enter".equals(e.key())) {
            clicks++;
        }
    }
</script>

<div class={active ? "box active" : "box"}>
    <input onkeydown={onEnter} />
    <button onclick={handler}>Bump</button>
    <button onclick={foo::bar}>Ref</button>
    <button onclick={foo.runnableField}>Field</button>
    <Card title="Hello">
        <p>Inside slot: {clicks}</p>
    </Card>
</div>

<style>
    .box { padding: 8px; }
    .active { color: #fff; }
</style>
"#;

    let out = compile_component("Panel", src).expect("should compile");
    let scope = out.scope_class.as_ref().expect("has style");
    let java = &out.java_source;

    assert!(java.contains(&format!(
        "Signal.renderEffect(() -> __el_1.setClass(String.valueOf(this.active.get() ? \"box active\" : \"box\") + \" {scope}\"));"
    )));
    assert!(java.contains(".onKeyDown(this::onEnter);"));
    assert!(java.contains(".onClick(handler);"));
    assert!(java.contains(".onClick(foo::bar);"));
    assert!(java.contains(".onClick(foo.runnableField);"));
    assert!(java.contains("new Card(new Card.Props()"));
    assert!(java.contains(".title(\"Hello\")"));
    assert!(java.contains(".children((__slot_p_"));
}

#[test]
fn compiles_effect_pre_and_root_and_render_effects() {
    let src = r#"
<script>
    int count = $state(0);

    $effect(() -> {
        System.out.println("user:" + count);
    });

    $effect.pre(() -> {
        System.out.println("pre:" + count);
    });

    $effect.root(() -> {
        $effect(() -> System.out.println("rooted:" + count));
    });

    void helper() {
        $effect.pre(() -> System.out.println("nested pre:" + count));
        $effect.root((dispose) -> {
            $effect(() -> System.out.println("nested root:" + count));
        });
    }
</script>

<div class={count > 0 ? "active" : "idle"} title={count}>
    <span>{count}</span>
</div>
"#;

    let out = compile_component("EffectPhases", src).expect("effect phases should compile");
    let java = &out.java_source;

    // Top-level script effects map to the correct runtime APIs.
    assert!(java.contains("Signal.effect(() -> {"), "missing user effect:\n{java}");
    assert!(java.contains("Signal.effectPre(() -> {"), "missing pre effect:\n{java}");
    assert!(java.contains("Signal.effectRoot(() -> {"), "missing root effect:\n{java}");
    assert!(java.contains("Signal.effectRoot((dispose) -> {"), "missing consumer root effect:\n{java}");
    assert!(!java.contains("$effect.pre"), "raw $effect.pre leaked into Java");
    assert!(!java.contains("$effect.root"), "raw $effect.root leaked into Java");

    // Nested method calls are rewritten too, with tracked state reads inside lambdas.
    assert!(
        java.contains("Signal.effectPre(() -> System.out.println(\"nested pre:\" + this.count.get()));"),
        "nested pre rewrite:\n{java}"
    );
    assert!(
        java.contains("Signal.effect(() -> System.out.println(\"nested root:\" + this.count.get()));"),
        "nested root inner effect rewrite:\n{java}"
    );

    // Template interpolations, dynamic attributes, and dynamic classes use RENDER phase.
    assert_eq!(
        java.matches("Signal.renderEffect(() -> ").count(),
        3,
        "expected 3 render effects (class, title, text):\n{java}"
    );
    assert!(java.contains(".setClass(String.valueOf("), "missing dynamic class binding:\n{java}");
    assert!(java.contains("\"active\" : \"idle\""), "missing dynamic class expression:\n{java}");
    assert!(java.contains(".setAttr(\"title\", String.valueOf("), "missing dynamic attr binding:\n{java}");
    assert!(java.contains(".setText(String.valueOf("), "missing interpolation binding:\n{java}");
}

#[test]
fn compiles_owner_isolation_context_lifecycle_and_reactive_collections() {
    let src = r#"
<script>
    package demo;
    import java.util.List;

    ContextKey<String> theme = Context.create("theme");
    String inherited = Context.get(theme);
    ReactiveList<String> items = $state(new ReactiveList<>(List.of("a")));
    int clicks = $state(0);

    onMount(() -> {
        clicks++;
        return () -> System.out.println("cleanup " + clicks);
    });

    Context.set(theme, "dark");

    onDestroy(() -> System.out.println("destroy " + inherited));

    $effect(() -> System.out.println("effect " + clicks));

    void addItem() {
        items.add("b");
    }
</script>

<div>
    <p>{inherited} {items.size()} {clicks}</p>
</div>
"#;

    let out = compile_component("Isolated", src).expect("lifecycle/context script should compile");
    let java = &out.java_source;

    // Runtime ergonomic imports.
    assert!(java.contains("import dev.jui.context.Context;"));
    assert!(java.contains("import dev.jui.context.ContextKey;"));
    assert!(java.contains("import dev.jui.component.Lifecycle;"));
    assert!(java.contains("import static dev.jui.component.Lifecycle.onMount;"));
    assert!(java.contains("import static dev.jui.component.Lifecycle.onDestroy;"));
    assert!(java.contains("import dev.jui.signal.Owner;"));
    assert!(java.contains("import dev.jui.signal.ReactiveList;"));
    assert!(java.contains("import dev.jui.signal.ReactiveMap;"));
    assert!(java.contains("import dev.jui.signal.ReactiveSet;"));

    // Component mount body wrapped in a dedicated child owner.
    assert!(java.contains("Owner __owner = Signal.createChildOwner();"), "missing child owner:\n{java}");
    assert!(java.contains("__owner.runWith(() -> {"), "missing runWith wrapper:\n{java}");

    // Top-level lifecycle/context statements emitted inside mount before markup, in source order.
    let pos = |needle: &str| {
        java.find(needle)
            .unwrap_or_else(|| panic!("missing `{needle}` in:\n{java}"))
    };
    let on_mount_pos = pos("onMount(() -> {");
    let context_set_pos = pos("Context.set(theme, \"dark\");");
    let on_destroy_pos = pos("onDestroy(() -> System.out.println(\"destroy \" + inherited));");
    let effect_pos = pos("Signal.effect(() -> System.out.println(\"effect \" + this.clicks.get()));");
    let markup_pos = pos("Dom.createElement(\"div\")");
    assert!(
        on_mount_pos < context_set_pos
            && context_set_pos < on_destroy_pos
            && on_destroy_pos < effect_pos
            && effect_pos < markup_pos,
        "expected source-order mount statements before markup:\n{java}"
    );

    // Reactive reads/writes inside lifecycle lambdas are rewritten.
    assert!(java.contains("this.clicks.update(__v -> __v + 1)"), "missing rewritten onMount update:\n{java}");
    assert!(java.contains("System.out.println(\"cleanup \" + this.clicks.get())"), "missing rewritten cleanup read:\n{java}");
    assert!(java.contains("this.items.get().add(\"b\")"), "missing reactive list mutation:\n{java}");
}

#[test]
fn compiles_class_style_directives_key_block_and_each_else() {
    let src = r#"
<script>
    package demo;
    import java.util.List;
    boolean active = $state(false);
    boolean hovered = $state(true);
    String color = $state(null);
    List<String> items = $state(List.of());
    int entityId = $state(1);
</script>

<div class="base card" class:active={active} class:hovered>
    <p style="padding: 4px" style:color={color} style:background-color="red">Text</p>
    {#key entityId}
        <span>keyed</span>
    {/key}
    {#each items as item, i (item)}
        <b>{i}: {item}</b>
    {:else}
        <em>empty</em>
    {/each}
    {#each items as item}
        <i>{item}</i>
    {/each}
</div>

<style>
    .card { padding: 8px; }
    .active { color: #fff; }
</style>
"#;

    let out = compile_component("Directives", src).expect("should compile");
    let scope = out.scope_class.as_ref().expect("has style");
    let java = &out.java_source;

    assert!(java.contains("__juiJoinClasses(Object... parts)"), "missing class helper:\n{java}");
    assert!(
        java.contains("Signal.renderEffect(() -> __el_1.setClass(__juiJoinClasses(\"base card\", \""),
        "missing combined class renderEffect:\n{java}"
    );
    assert!(java.contains(&format!("\"{scope}\"")));
    assert!(java.contains("\"active\" : null"), "missing class:active directive:\n{java}");
    assert!(java.contains("\"hovered\" : null"), "missing class:hovered shorthand:\n{java}");

    assert!(java.contains("__juiStyle(Object base, Object... pairs)"), "missing style helper:\n{java}");
    assert!(java.contains("__juiStyle(\"padding: 4px\", "), "missing combined style binding:\n{java}");
    assert!(java.contains("\"color\", (this.color.get())"), "missing style:color directive:\n{java}");
    assert!(java.contains("\"background-color\", (\"red\")"), "missing static style directive:\n{java}");
    assert!(java.contains(".removeAttr(\"style\")"), "empty style removes attr:\n{java}");

    assert!(java.contains("Dom.mountKey("), "missing mountKey:\n{java}");
    assert!(java.contains("() -> (this.entityId.get()),"), "missing key supplier:\n{java}");
    assert_eq!(java.matches("Dom.mountEach(").count(), 2, "two each blocks:\n{java}");
    assert!(java.contains("(__item_") && java.contains(") -> (__item_"), "explicit key lambda present:\n{java}");
    assert!(java.contains("(__ep_"), "each else lambda present:\n{java}");
    assert!(java.contains("},"), "else branch separated:\n{java}");
}

#[test]
fn reports_line_and_column_on_syntax_errors() {
    let bad_jui = "<div>\n  {#if x\n</div>";
    let err = compile_component("Broken", bad_jui).expect_err("should fail");
    assert!(err.line.is_some(), "expected line info in error: {err}");
    assert!(err.column.is_some(), "expected column info in error: {err}");

    let mismatched = "<div>\n  <span>hi</div>\n</div>";
    let err2 = compile_component("Mismatch", mismatched).expect_err("should fail");
    assert!(err2.line.is_some(), "expected line info: {err2}");
}

#[test]
fn compiles_onfocus_onblur_and_onkeyup_handlers() {
    let src = r#"
<script>
    int focused = $state(0);
    Runnable blurHandler = () -> focused--;
    Runnable onFocusProp = $prop();

    void handleFocus() {
        focused++;
    }

    void handleKeyUp(KeyEvent e) {
        if ("escape".equals(e.key())) {
            focused = 0;
        }
    }
</script>

<div onkeyup={handleKeyUp}>
    <button onfocus={handleFocus} onblur={blurHandler}>Go</button>
    <input onfocus={onFocusProp} onkeyup={handleKeyUp} />
    <button onfocus={() -> focused++}>Lambda</button>
</div>
"#;

    let out = compile_component("FocusPanel", src).expect("should compile");
    let java = &out.java_source;

    assert!(java.contains(".onFocus(this::handleFocus);"));
    assert!(java.contains(".onBlur(blurHandler);"));
    assert!(java.contains(".onKeyUp(this::handleKeyUp);"));
    assert!(java.contains(
        ".onFocus(() -> { Runnable __cb = this.onFocusProp.get(); if (__cb != null) __cb.run(); });"
    ));
    assert!(java.contains(".onKeyUp(handleKeyUp);") || java.contains(".onKeyUp(this::handleKeyUp);"));
    assert!(java.contains(".onFocus(() -> this.focused.update"));
}

#[test]
fn scopes_focus_pseudo_class_selectors() {
    assert_eq!(
        scope_selector(".btn:focus", "jui-abcdef"),
        ".btn.jui-abcdef:focus"
    );
    assert_eq!(
        scope_selector("input:focus", "jui-abcdef"),
        "input.jui-abcdef:focus"
    );
}

#[test]
fn compiles_typed_snippets_render_tags_and_const_tags() {
    let src = r#"
<script>
    package demo;
    import java.util.List;

    Snippet2<Task, Integer> rowProp = $prop();
    Snippet0 header = $prop(null);
    List<Task> items = $prop();
    int count = $state(0);
</script>

{#snippet row(Task task, int idx)}
    {@const var label = task.title().toUpperCase()}
    {@const int doubled = count * 2;}
    <div class="row">
        <span>{idx}</span>
        <span>{task.title()}</span>
        <span>{label}</span>
        <span>{doubled}</span>
    </div>
{/snippet}

<div>
    {@render header?.()}
    <ListView row={row} />
</div>

<Card>
    {#snippet header()}
        <h2>Header</h2>
    {/snippet}
    <p>Body</p>
</Card>

{#each items as item, i (item.id())}
    {@const var upper = item.title().toUpperCase()}
    {@render rowProp(item, i)}
    <p>{upper}</p>
{/each}
"#;
    let out = compile_component("SnippetDemo", src).expect("snippet syntax should compile");
    let java = &out.java_source;

    // Runtime imports for typed snippets.
    assert!(java.contains("import dev.jui.component.Snippet0;"), "{java}");
    assert!(java.contains("import dev.jui.component.Snippet2;"), "{java}");

    // Snippet block lambda with boxed primitive param + reactive param reads.
    assert!(
        java.contains("Snippet2<Task, Integer> __snippet_row = "),
        "missing snippet declaration:\n{java}"
    );
    assert!(java.contains("__snip_task.get().title()"), "param read not rewritten:\n{java}");
    assert!(java.contains("__snip_idx.get()"), "primitive param read not rewritten:\n{java}");

    // `{@const}` emits reactive derived and rewrites reads in the block.
    assert!(
        java.contains("var __const_label = Signal.derived(() -> (__snip_task.get().title().toUpperCase()));"),
        "missing var const:\n{java}"
    );
    assert!(
        java.contains("Derived<Integer> __const_doubled = Signal.derived(() -> (this.count.get() * 2));"),
        "missing typed const:\n{java}"
    );
    assert!(java.contains("__const_label.get()"), "const read not rewritten:\n{java}");
    assert!(java.contains("__const_doubled.get()"), "typed const read not rewritten:\n{java}");

    // Render tags: reactive callee, optional flag, thunked args, and no remount on arg updates.
    assert!(java.contains("Dom.mountRender("), "missing mountRender:\n{java}");
    assert!(java.contains("() -> (this.header.get()),"), "optional render callee:\n{java}");
    assert!(java.contains("true,"), "optional `?.` flag:\n{java}");
    assert!(java.contains("() -> (__each_item.get())"), "reactive arg thunk:\n{java}");
    assert!(java.contains("() -> (__each_i.get())"), "reactive index thunk:\n{java}");
    assert!(java.contains("false,"), "required render flag:\n{java}");

    // Top-level snippet is passable as a prop.
    assert!(java.contains(".row(() -> (__snippet_row))"), "snippet prop pass:\n{java}");

    // Implicit component snippet prop + regular body children.
    assert!(java.contains(".header((Element __sp_"), "implicit snippet prop:\n{java}");
    assert!(java.contains(".children((__slot_p_"), "body children slot:\n{java}");

    // Const inside {#each} uses each item supplier.
    assert!(
        java.contains("var __const_upper = Signal.derived(() -> (__each_item.get().title().toUpperCase()));"),
        "missing each const:\n{java}"
    );
}


#[test]
fn hoists_top_level_snippets_for_forward_prop_references() {
    let src = r#"
<script>
    package demo;
    import java.util.List;
    List<Task> items = $prop();
</script>
<ListView items={items} row={row} />
{#snippet row(Task task, Integer idx)}
    <span>{idx}: {task.title()}</span>
{/snippet}
"#;
    let out = compile_component("ForwardSnippet", src).expect("forward snippet ref should compile");
    let java = &out.java_source;
    let decl = java.find("Snippet2<Task, Integer> __snippet_row = ").expect("snippet hoisted");
    let usage = java.find(".row(() -> (__snippet_row))").expect("snippet prop usage");
    assert!(decl < usage, "snippet declaration must precede prop usage:\n{java}");
}

#[test]
fn compiles_bindable_rune_fields_props_overloads_and_rewrites() {
    let src = r#"
<script>
    package demo;
    String value = $bindable("hello");
    int qty = $bindable(0);
    String plainBindable = $bindable();

    void updateAll() {
        value = "next";
        value += "-";
        qty++;
        String copy = value;
    }
</script>

<div>{value}:{qty}:{copy}</div>
"#;

    let out = compile_component("BindableProps", src).expect("$bindable should compile");
    let java = &out.java_source;

    assert!(java.contains("import dev.jui.signal.Binding;"), "missing Binding import:\n{java}");
    assert!(java.contains("private final Binding<String> value;"), "missing bindable field:\n{java}");
    assert!(java.contains("private final Binding<Integer> qty;"), "missing bindable primitive field:\n{java}");
    assert!(java.contains("private Binding<String> value;"), "missing Props binding field:\n{java}");

    // Props builder overloads
    assert!(java.contains("public Props value(Binding<String> binding)"), "missing Binding overload:\n{java}");
    assert!(java.contains("public Props value(Supplier<String> supplier)"), "missing Supplier overload:\n{java}");
    assert!(java.contains("public Props value(String value)"), "missing value overload:\n{java}");
    assert!(java.contains("this.value__ro = supplier;"), "Supplier overload must record read-only supplier:\n{java}");
    assert!(java.contains("this.value__ro = () -> value;"), "value overload must record read-only supplier:\n{java}");
    assert!(java.contains("this.value = Binding.<String>fromReadOnly(__props.value__ro, () -> (\"hello\"));"), "constructor must wrap read-only supplier with default fallback:\n{java}");
    assert!(java.contains("public Props qty(Integer value)"), "missing boxed primitive value overload:\n{java}");

    // Constructor initializes omitted bindable from default (or null when no default)
    assert!(java.contains("this.value = Binding.<String>local(\"hello\");"), "missing default local binding:\n{java}");
    assert!(java.contains("this.qty = Binding.<Integer>local(0);"), "missing primitive default local binding:\n{java}");
    assert!(java.contains("this.plainBindable = Binding.<String>local(null);"), "missing null local binding:\n{java}");
    assert!(java.contains("if (__props.value != null)"), "missing bindable prop branch:\n{java}");

    // $bindable fields are readable and writable like $state.
    assert!(java.contains("this.value.set(\"next\");"), "missing bindable write:\n{java}");
    assert!(java.contains("this.value.update(__v -> __v + (\"-\"));"), "missing bindable compound update:\n{java}");
    assert!(java.contains("this.qty.update(__v -> __v + 1)"), "missing bindable ++ update:\n{java}");
    assert!(java.contains("String copy = this.value.get();"), "missing bindable read:\n{java}");
    assert!(java.contains("String.valueOf(this.value.get())"), "missing bindable interpolation read:\n{java}");
}

#[test]
fn compiles_bind_value_checked_this_and_component_bind_directives() {
    let src = r#"
<script>
    package demo;
    String draft = $state("");
    String value = $state("short");
    int qty = $state(1);
    long total = $state(2L);
    double ratio = $state(1.5);
    boolean done = $state(false);
    boolean checked = $state(true);
    Element el = $state(null);
    Element plain;
    String own = $bindable("own");
    String plainTarget = "";

    void onDraft(InputEvent e) {
        draft = e.value();
    }
</script>

<div>
    <input bind:value={draft} oninput={onDraft} />
    <input bind:value />
    <textarea bind:value={qty}></textarea>
    <select bind:value={total}></select>
    <input bind:value={ratio} />
    <input type="checkbox" bind:checked={done} />
    <input type="checkbox" bind:checked />
    <div class="bound-el" bind:this={el}></div>
    <span class="plain-el" bind:this={plain}></span>
    <MyInput bind:value={draft} />
    <MyInput bind:value={own} />
    <MyInput bind:value={plainTarget} />
    <MyInput bind:value />
</div>
"#;

    let out = compile_component("BindCodegen", src).expect("bind directives should compile");
    let java = &out.java_source;

    // bind:value syncs "value" via renderEffect and format null as ""
    assert!(java.contains("Signal.renderEffect(() -> {"), "missing value sync effect:\n{java}");
    assert!(java.contains("setAttr(\"value\","), "missing value setAttr:\n{java}");
    assert!(java.contains("== null ? \"\" : String.valueOf("), "null should format as empty string:\n{java}");

    // Primitive conversions from declared java_type
    assert!(java.contains("Dom.parseIntOrKeep("), "missing int safe parse:\n{java}");
    assert!(java.contains("Dom.parseLongOrKeep("), "missing long safe parse:\n{java}");
    assert!(java.contains("Dom.parseDoubleOrKeep("), "missing double safe parse:\n{java}");
    assert!(java.contains("this.qty.get()"), "int parse should keep current value:\n{java}");
    assert!(java.contains("this.draft.set("), "missing String binding setter:\n{java}");
    assert!(java.contains(".value()"), "missing event value read:\n{java}");

    // Explicit oninput is composed after updating the binding
    assert!(java.contains("java.util.function.Consumer<InputEvent> __user = (this::onDraft);"), "missing composed user handler:\n{java}");
    assert!(java.contains("__user.accept("), "composed handler must be invoked:\n{java}");

    // Shorthand `bind:value` targets field `value`
    assert!(java.contains("this.value.set(__jui_ev.value())"), "missing shorthand bind:value setter:\n{java}");

    // bind:checked syncs checked attr and parses boolean on CHANGE
    assert!(java.contains("setAttr(\"checked\", Boolean.TRUE.equals(this.done.get()) ? \"true\" : \"false\")"), "missing checked sync:\n{java}");
    assert!(java.contains("this.done.set(Boolean.parseBoolean(__jui_ev.value()))"), "missing checked boolean setter:\n{java}");
    assert!(java.contains("this.checked.set(Boolean.parseBoolean(__jui_ev.value()))"), "missing shorthand bind:checked:\n{java}");

    // input/textarea use onInput; select uses onChange
    assert!(java.matches(".onInput(").count() >= 3, "expected onInput handlers:\n{java}");
    assert!(java.matches(".onChange(").count() >= 3, "expected onChange handlers for select/checkbox:\n{java}");

    // bind:this assigns created element and resets to null in onCleanup
    assert!(java.contains("this.el.set(__el_"), "missing bind:this state assignment:\n{java}");
    assert!(java.contains("Signal.onCleanup(() -> { this.el.set(null); });"), "missing bind:this state cleanup:\n{java}");
    assert!(java.contains("plain = __el_"), "missing bind:this plain field assignment:\n{java}");
    assert!(java.contains("Signal.onCleanup(() -> { plain = null; });"), "missing bind:this plain cleanup:\n{java}");

    // Component bind: state -> Binding.ofState, bindable -> field, assignable -> Binding.of
    assert!(java.contains(".value(Binding.ofState(this.draft))"), "missing state component binding:\n{java}");
    assert!(java.contains(".value(this.own)"), "missing bindable component binding:\n{java}");
    assert!(java.contains(".value(Binding.of(() -> (plainTarget), __v -> plainTarget = __v))"), "missing generic component binding:\n{java}");
    assert!(java.contains(".value(Binding.ofState(this.value))"), "missing shorthand component binding:\n{java}");
}

#[test]
fn rejects_non_writable_bind_targets_at_compile_time() {
    let bad_expr = compile_component(
        "BadBindExpr",
        "<script>\nint count = $state(0);\n</script>\n<input bind:value={count + 1} />",
    )
    .expect_err("bind to non-lvalue expression must fail");
    assert!(
        bad_expr.message.contains("not a writable"),
        "unexpected error: {bad_expr}"
    );

    let bad_derived = compile_component(
        "BadBindDerived",
        "<script>\nint count = $state(0);\nint doubled = $derived(count * 2);\n</script>\n<input bind:value={doubled} />",
    )
    .expect_err("bind to $derived must fail");
    assert!(
        bad_derived.message.contains("read-only") && bad_derived.message.contains("$derived"),
        "unexpected error: {bad_derived}"
    );

    let bad_prop = compile_component(
        "BadBindProp",
        "<script>\nint count = $prop();\n</script>\n<input bind:value={count} />",
    )
    .expect_err("bind to $prop must fail");
    assert!(
        bad_prop.message.contains("read-only") && bad_prop.message.contains("$prop"),
        "unexpected error: {bad_prop}"
    );

    let bad_tag = compile_component(
        "BadBindTag",
        "<script>\nString draft = $state(\"\");\n</script>\n<div bind:value={draft}></div>",
    )
    .expect_err("bind:value on div must fail");
    assert!(
        bad_tag.message.contains("only supported on <input>"),
        "unexpected error: {bad_tag}"
    );

    let bad_checked = compile_component(
        "BadBindChecked",
        "<script>\nboolean done = $state(false);\n</script>\n<div bind:checked={done}></div>",
    )
    .expect_err("bind:checked on div must fail");
    assert!(
        bad_checked.message.contains("only supported on <input type=\\\"checkbox\\\">") || bad_checked.message.contains("bind:checked"),
        "unexpected error: {bad_checked}"
    );

    let bad_this = compile_component(
        "BadBindThis",
        "<script>\nElement el = $state(null);\n</script>\n<div bind:this={el + 1}></div>",
    )
    .expect_err("bind:this to expression must fail");
    assert!(
        bad_this.message.contains("not a writable"),
        "unexpected error: {bad_this}"
    );
}

#[test]
fn compiles_await_blocks_all_forms_and_rewrites_bindings() {
    let src = r#"
<script>
    package demo;
    import java.util.concurrent.CompletableFuture;
    CompletableFuture<String> future = $state(CompletableFuture.completedFuture("ok"));
</script>
<div>
    {#await future}
        <p class="pending">Loading...</p>
    {:then value}
        <p class="then">{value}</p>
    {:catch err}
        <p class="catch">{err.getMessage()}</p>
    {/await}
    {#await future then item}
        <p class="omit-pending">{item}</p>
    {:catch err}
        <p>{err.getMessage()}</p>
    {/await}
    {#await future}
        <p class="omit-catch">Loading...</p>
    {:then value}
        <p>{value}</p>
    {/await}
</div>
"#;
    let out = compile_component("AwaitDemo", src).expect("await blocks should compile");
    let java = &out.java_source;
    assert!(java.contains("import dev.jui.signal.Resource;"), "{java}");
    assert!(java.contains("import dev.jui.signal.ErrorHandler;"), "{java}");
    assert_eq!(java.matches("Dom.mountAwait(").count(), 3, "{java}");
    assert!(java.contains("() -> (this.future.get()),"), "{java}");
    assert!(java.contains("String.valueOf(__await_val_"), "then binding not rewritten:\n{java}");
    assert!(java.contains("__await_err_"), "catch binding not rewritten:\n{java}");
    assert!(java.contains(".getMessage()"), "catch expression not rewritten:\n{java}");

    let shorthand = r#"
<script>
    package demo;
    import java.util.concurrent.CompletableFuture;
    CompletableFuture<String> future = $state(CompletableFuture.completedFuture("ok"));
</script>
{#await future then item}
    <p>{item}</p>
{:catch err}
    <p>{err.getMessage()}</p>
{/await}
"#;
    let out = compile_component("AwaitShorthand", shorthand)
        .expect("shorthand await should compile");
    let java = &out.java_source;
    let idx = java.find("Dom.mountAwait(").expect("mountAwait call");
    let after_future = java[idx..]
        .find("() -> (this.future.get()),")
        .map(|p| &java[idx + p..])
        .expect("future supplier");
    assert_eq!(
        after_future.lines().nth(1).map(str::trim),
        Some("null,"),
        "shorthand `then` omits pending branch:\n{java}"
    );
}

#[test]
fn compiles_jui_boundary_onerror_and_failed_snippet() {
    let src = r#"
<script>
    package demo;
    int errors = $state(0);
    void onError(Throwable err, Runnable reset) {
        errors++;
    }
</script>
<jui:boundary onerror={(err, reset) -> onError(err, reset)}>
    <RiskyView />
    {#snippet failed(Throwable err, Runnable reset)}
        <div class="failed">
            <p>{err.getMessage()}</p>
            <button onclick={reset}>Retry</button>
        </div>
    {/snippet}
</jui:boundary>
"#;
    let out = compile_component("BoundaryDemo", src).expect("jui:boundary should compile");
    let java = &out.java_source;
    assert!(java.contains("Dom.mountBoundary("), "{java}");
    assert!(
        java.contains("Snippet2<Throwable, Runnable> __snippet_failed ="),
        "missing failed snippet declaration:\n{java}"
    );
    assert!(
        java.contains("(err, reset) -> onError(err, reset)"),
        "onerror lambda not preserved:\n{java}"
    );
    assert!(
        java.contains("Runnable __cb = __snip_reset.get();"),
        "failed snippet reset handler not rewritten to supplier:\n{java}"
    );
    assert!(
        java.contains("new RiskyView(new RiskyView.Props())"),
        "boundary primary child not mounted:\n{java}"
    );
}
