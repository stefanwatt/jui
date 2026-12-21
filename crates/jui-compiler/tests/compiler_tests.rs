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
