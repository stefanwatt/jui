# JUI Shared Architecture & Interface Specification (v0.1 Prototype)

This document is the single source of truth shared across all crates and packages in `/home/stefan/Projects/jui`.

---

## 1. Repository Layout

```
/home/stefan/Projects/jui/
├── flake.nix                  # Nix dev shell (OpenJDK 25 + GPUI Linux deps)
├── Cargo.toml                 # Rust workspace
├── SPEC.md                    # This contract
├── tree-sitter-jui/           # Custom Tree-sitter grammar + Rust crate
├── crates/
│   ├── jui-gpui/              # Rust cdylib (libjui_gpui.so): GPUI host + retained DOM + styles + FFM C ABI
│   ├── jui-compiler/          # Rust compiler: .jui -> .java
│   └── jui-cli/               # Rust CLI: jui compile / jui run
├── java/
│   └── jui-runtime/           # Java 25 runtime (dev.jui.*)
└── examples/
    └── counter/
        ├── App.jui            # Interactive counter + todo list demo
        └── TodoRow.jui        # Child component demo with $prop()
```

---

## 2. Native C ABI (`crates/jui-gpui` <-> `java/jui-runtime`)

Library name: `jui_gpui` -> produces `libjui_gpui.so` on Linux (`libjui_gpui.dylib` on macOS, `jui_gpui.dll` on Windows).

### C Function Signatures

```c
// Invoked once on GPUI UI thread when the window is open and ready for initial mount.
typedef void (*JuiOnReadyCb)(void);

// Invoked on GPUI UI thread when a DOM event occurs.
// payload_ptr/payload_len is a UTF-8 string valid only for the duration of the callback.
typedef void (*JuiOnEventCb)(
    uint32_t callback_id,
    uint8_t  event_type,
    const uint8_t* payload_ptr,
    uint32_t payload_len
);

// Invoked on GPUI UI thread when a task scheduled via jui_dispatch_main runs.
typedef void (*JuiDispatchCb)(uint32_t task_id);

// Starts GPUI on the calling (main) thread and blocks until the app exits.
void jui_app_run(
    const uint8_t* title_ptr,
    uint32_t title_len,
    uint32_t width,
    uint32_t height,
    JuiOnReadyCb on_ready,
    JuiOnEventCb on_event,
    JuiDispatchCb on_dispatch
);

// Flushes a little-endian binary command buffer of DOM mutations.
// Copies/queues commands safely (never panics on re-entrancy) and schedules a GPUI redraw.
void jui_flush_commands(const uint8_t* buf_ptr, uint32_t buf_len);

// Thread-safe: schedules `on_dispatch(task_id)` to execute on the GPUI main UI thread.
void jui_dispatch_main(uint32_t task_id);

// Requests graceful shutdown of the GPUI application.
void jui_quit(void);
```

### Event Type Constants (`u8`)
- `1`: `EVENT_CLICK` (payload: `""`)
- `2`: `EVENT_INPUT` (payload: current UTF-8 text value of the input)
- `3`: `EVENT_KEYDOWN` (payload: structured key event `key|ctrl|shift|alt|meta`, e.g. `"k|1|0|0|0"` for `Ctrl+K`; legacy plain key names like `"enter"` are also accepted with modifiers `false`)
- `4`: `EVENT_FOCUS` (payload: `""`; emitted on focus transitions)
- `5`: `EVENT_BLUR` (payload: `""`; emitted on focus transitions)
- `6`: `EVENT_KEYUP` (payload: same structured `key|ctrl|shift|alt|meta` format as `EVENT_KEYDOWN`)
- `7`: `EVENT_CHANGE` (payload: `"true"`/`"false"` for checkboxes, or the selected option value for `<select>`)
- `8`: `EVENT_MOUSEENTER` (payload: `""`)
- `9`: `EVENT_MOUSELEAVE` (payload: `""`)
- `10`: `EVENT_MOUSEDOWN` (payload: `""`)
- `11`: `EVENT_MOUSEUP` (payload: `""`)

### Focus & Keyboard Routing
- Focus state is a single `focused_node_id: Option<u32>`.
- Focusable elements are `input`, `textarea`, `button`, `select`, or any element with a non-negative `tabindex` attribute, unless `disabled` is present.
- `Tab` and `Shift+Tab` cycle focus in DOM tree pre-order (wrapping at the ends).
- Keyboard events dispatch from the focused node bubbling up to `ROOT_NODE_ID`; when nothing is focused, root/document listeners (or the first registered keyboard listener in pre-order) still receive global shortcuts such as `Ctrl+K` and `Escape`.
- `EVENT_FOCUS` / `EVENT_BLUR` fire when focus moves between nodes, and `:focus` CSS rules (or Tailwind `focus:` variants) apply to the focused node.

---

## 3. Binary Command Buffer Protocol (Little-Endian)

Java allocates monotonically increasing `u32` node IDs starting at `1`.
`node_id == 0` is reserved for the **virtual document root**.

Every command begins with a 1-byte opcode:

| Opcode | Name | Binary Payload (all integers little-endian) |
|--------|------|---------------------------------------------|
| `0x01` | `CREATE_ELEMENT` | `node_id: u32`, `tag_len: u16`, `tag_utf8: [u8; tag_len]` |
| `0x02` | `CREATE_TEXT` | `node_id: u32`, `text_len: u32`, `text_utf8: [u8; text_len]` |
| `0x03` | `REMOVE_NODE` | `node_id: u32` |
| `0x04` | `APPEND_CHILD` | `parent_id: u32`, `child_id: u32` |
| `0x05` | `INSERT_BEFORE` | `parent_id: u32`, `child_id: u32`, `anchor_id: u32` (`anchor_id == 0` => append at end) |
| `0x06` | `SET_TEXT` | `node_id: u32`, `text_len: u32`, `text_utf8: [u8; text_len]` |
| `0x07` | `SET_CLASS` | `node_id: u32`, `class_len: u32`, `class_utf8: [u8; class_len]` |
| `0x08` | `SET_ATTR` | `node_id: u32`, `key_len: u16`, `key_utf8: [u8; key_len]`, `val_len: u32`, `val_utf8: [u8; val_len]` |
| `0x09` | `REGISTER_EVENT` | `node_id: u32`, `event_type: u8`, `callback_id: u32` |
| `0x0A` | `UNREGISTER_EVENT` | `node_id: u32`, `event_type: u8` |
| `0x0B` | `REGISTER_CSS_RULE` | `selector_len: u16`, `selector_utf8: [u8; selector_len]`, `props_len: u32`, `props_utf8: [u8; props_len]` |
| `0x0C` | `CREATE_ANCHOR` | `node_id: u32` (creates a non-text structural anchor node; renders nothing and never interferes with adjacent text coalescing) |
| `0x0D` | `REMOVE_ATTR` | `node_id: u32`, `key_len: u16`, `key_utf8: [u8; key_len]` (removes `key`, lowercased, from the element's attributes) |
| `0x0E` | `CLEAR_CHILDREN` | `parent_id: u32` (removes all child subtrees of `parent_id` in one command) |
| `0x0F` | `CLEAR_CSS_RULES` | (no payload — clears all registered CSS rules; used by hot reload) |

### Supported Elements (v0.2)
- Layout / block containers: `div`, `section`, `main`, `header`, `footer`, `ul`, `li`, `p`, `h1`, `h2`, `h3`
- Inline text containers: `span`, `label`
- Interactive: `button`, `input` (single-line editable text input supporting `value`, `placeholder`, `type="checkbox"`, `checked`, `disabled`; `EVENT_INPUT`, `EVENT_CHANGE`, `EVENT_KEYDOWN`, `EVENT_KEYUP`, `EVENT_FOCUS`, `EVENT_BLUR`), `checkbox` (alias for checkbox input), `textarea` (multi-line editable text input supporting `value`, `placeholder`, `disabled`; Enter inserts newlines, Up/Down move lines with vertical scrolling), `select` with `option` children (click or Enter/Space opens an anchored dropdown, Up/Down/Enter/Escape navigate; selecting emits `EVENT_CHANGE` with the option value), `img` (`src` resolved via assets dir and rendered with `gpui::img`), `svg` (`src` resolved via assets dir and rendered with `gpui::svg().path(...)`, tinted with `text_color`)
- `disabled` on interactive elements (`button`, `input`, `textarea`, `select`) blocks click, input, change, and focus, and enables `:disabled` (and Tailwind `disabled:`) styling.
- Text inputs maintain per-node editing state (char-based cursor, selection anchor, horizontal scroll); controlled `SET_ATTR("value", ...)` echoes preserve cursor/selection, while external value changes clamp the cursor and clear the selection.
- Comment/marker anchor (optional): `comment` or `CREATE_ANCHOR` (`NodeKind::Anchor`, used as a `{#if}` / `{#each}` anchor; renders nothing in GPUI without affecting adjacent text coalescing).

### Styling Resolution (Tailwind Utilities + Scoped `<style>` CSS)
- Classes in `SET_CLASS` are whitespace-separated (e.g. `"flex flex-col gap-4 p-6 card jui-abc123"`).
- Rust applies styles in order:
  1. Default tag styles (e.g. `h1` bold/larger, `button` clickable cursor + default padding/bg/rounded, `input` border + padding + focus ring).
  2. Matching `REGISTER_CSS_RULE` entries (supports `.class`, `tag`, `tag.class`, `.a.b`, and `:hover` / `:focus` / `:disabled` pseudo-class variants!).
  3. Tailwind utility classes (flex, flex-col, flex-row, flex-1, shrink-0, min-h-0, min-w-0, items-center, justify-between, justify-center, gap-N, p-N, px-N, py-N, m-N, mx-N, my-N, w-full, h-full, text-sm/base/lg/xl/2xl, font-bold/semibold/medium, rounded/rounded-md/rounded-lg/rounded-xl, bg-*, text-*, border, border-*, cursor-pointer, overflow-hidden/auto/scroll, overflow-y-auto/scroll, overflow-x-auto/scroll, hover:*, focus:*, etc.).
  4. Inline `style` attribute (`SET_ATTR("style", "color:#fff;padding:8px;")`).
- Resolved styles are cached per node and invalidated by `css_rules_version` changes (`REGISTER_CSS_RULE` / `CLEAR_CSS_RULES`), `SET_CLASS`, `SET_ATTR("style"|"disabled")`, `REMOVE_ATTR`, and focus-state changes.
- Elements whose resolved style has `Overflow::Scroll` on Y/X are rendered as GPUI stateful scroll containers tracked by a per-node `ScrollHandle` (pruned when nodes are removed).

---

## 4. Tree-sitter Grammar Node Contract (`tree-sitter-jui`)

Root node: `document`
Top-level & nested children:
- `script_element`: children include `raw_text` (Java source inside `<script>...</script>`)
- `style_element`: children include `raw_text` (CSS source inside `<style>...</style>`)
- `element`:
  - `start_tag` (`tag_name`, zero or more `attribute`) + body nodes + `end_tag` (`tag_name`)
  - OR `self_closing_tag` (`tag_name`, zero or more `attribute`)
- `attribute`:
  - `attribute_name`
  - optional value: `quoted_attribute_value` (`attribute_value`) OR `expression` (`raw_expression`)
- `text`: raw static text between tags/expressions
- `interpolation`: `{` `raw_expression` `}`
- `if_block`:
  - `if_start` (`raw_expression`)
  - body nodes
  - zero or more `else_if_clause` (`raw_expression` + body nodes)
  - optional `else_clause` (body nodes)
  - `if_end`
- `each_block`:
  - `each_start`: fields `iterable` (`raw_expression`), `binding` (`identifier`), optional `index` (`identifier`), optional `key` (`raw_expression`)
  - body nodes
  - `each_end`
- `comment`: `<!-- ... -->`

Rust crate export:
- Crate name: `tree-sitter-jui` (Rust path `tree_sitter_jui`)
- Exports `pub const LANGUAGE: tree_sitter_language::LanguageFn` (compatible with `tree-sitter = "0.25"` / `tree-sitter-language = "0.1"`).

---

## 5. Java Runtime API (`java/jui-runtime`, package `dev.jui`)

### `dev.jui.signal`
- `public final class Signal`:
  - `public static <T> State<T> state(T initial)`
  - `public static <T> Derived<T> derived(Supplier<T> compute)`
  - `public static Effect effect(Runnable fn)`
  - `public static void batch(Runnable fn)`
  - `public static Owner createRoot(Consumer<Owner> fn)` / `public static Owner createChildOwner()`
  - `public static <T> T untracked(Supplier<T> fn)`
- `public final class State<T>`:
  - `public T get()`
  - `public void set(T value)`
  - `public T update(UnaryOperator<T> updater)` (returns new value)
- `public final class Derived<T>`:
  - `public T get()`
- `public final class Effect`:
  - `public void dispose()`
- `public final class Owner`:
  - `public void runWith(Runnable fn)`
  - `public void onCleanup(Runnable fn)`
  - `public void dispose()`

### `dev.jui.dom`
- `EventRegistry` constants: `EVENT_CLICK = 1`, `EVENT_INPUT = 2`, `EVENT_KEYDOWN = 3`, `EVENT_FOCUS = 4`, `EVENT_BLUR = 5`, `EVENT_KEYUP = 6`, `EVENT_CHANGE = 7`, `EVENT_MOUSEENTER = 8`, `EVENT_MOUSELEAVE = 9`, `EVENT_MOUSEDOWN = 10`, `EVENT_MOUSEUP = 11`.
- `public sealed class Node permits Element, TextNode, AnchorNode` (has `public int id()`, `public void remove()`)
- `public final class Element extends Node`:
  - `public Element setClass(String className)`
  - `public Element setAttr(String key, String value)` (if `value == null`, removes the attribute)
  - `public Element removeAttr(String key)`
  - `public void syncAttrFromNative(String key, String value)` (updates the Java-side diff cache after a native-side mutation such as `<input>` typing)
  - `public Element onClick(Runnable handler)`
  - `public Element onInput(Consumer<InputEvent> handler)`
  - `public Element onKeyDown(Consumer<KeyEvent> handler)`
  - `public Element onKeyUp(Consumer<KeyEvent> handler)`
  - `public Element onFocus(Runnable handler)`
  - `public Element onBlur(Runnable handler)`
  - `public Element onChange(Consumer<InputEvent> handler)`
  - `public Element onMouseEnter(Runnable handler)`
  - `public Element onMouseLeave(Runnable handler)`
  - `public Element onMouseDown(Runnable handler)`
  - `public Element onMouseUp(Runnable handler)`
  - `public Element appendChild(Node child)`
  - `public Element insertBefore(Node child, Node anchor)`
- `public final class TextNode extends Node`:
  - `public TextNode setText(String text)`
- `public final class AnchorNode extends Node` (non-text structural anchor created by `CREATE_ANCHOR`)
- `public record InputEvent(String value) {}`
- `public record KeyEvent(String key, boolean ctrl, boolean shift, boolean alt, boolean meta)` with convenience constructor `KeyEvent(String key)` (all modifiers `false`) and `KeyEvent.fromPayload(String)` accepting both structured `key|ctrl|shift|alt|meta` payloads and legacy plain key names.
- `public final class Dom`:
  - `public static Element root()` (returns virtual root element with `id == 0`)
  - `public static Element createElement(String tag)`
  - `public static TextNode createText(String text)`
  - `public static AnchorNode createAnchor()` (creates a non-text structural anchor via `CREATE_ANCHOR`)
  - `public static void registerCssRule(String selector, String declarations)`
  - `public static void clearCssRules()` (clears all registered CSS rules via `CLEAR_CSS_RULES`)
  - `public static void flush()`
  - `public static void mountIf(Element parent, Node anchor, Supplier<Boolean> condition, BiConsumer<Element, Node> thenBranch, BiConsumer<Element, Node> elseBranch)` (elseBranch may be null)
  - `public static <T> void mountEach(Element parent, Node anchor, Supplier<Iterable<T>> items, Function<T, Object> keyFn, EachItemMounter<T> factory)`
    - `@FunctionalInterface public interface EachItemMounter<T> { void mount(Element parent, Node anchor, Supplier<T> item, Supplier<Integer> index); }`

### `dev.jui.component`
- `@FunctionalInterface public interface Component { void mount(Element parent, Node anchor); default void mount(Element parent) { mount(parent, null); } }`
- `@FunctionalInterface public interface Slot { void mount(Element parent, Node anchor); }`

### `dev.jui`
- `public final class App`:
  - `public static void run(String title, int width, int height, Supplier<Component> rootFactory)`
  - `public static void dispatch(Runnable task)`
  - `public static void quit()`

---

## 6. Generated Java Codegen Convention (`crates/jui-compiler`)

Given `Foo.jui`, the compiler generates `Foo.java` (in package declared by optional `package ...;` or default package / configured package):
- Class `public class Foo implements Component`
- Required `$prop()` fields become constructor parameters (with optional-default `$prop(defaultExpr)` overloaded or builder/record-friendly constructors; for v0.1: `public Foo(Type1 p1, Type2 p2)` plus a zero-arg constructor when all props have defaults or there are no props).
- For child component instantiation `<TodoRow index={i} label={item} onRemove={() -> removeItem(i)} />`, the compiler emits `new TodoRow(() -> ..., () -> ..., () -> ...)` or passes plain values/suppliers cleanly (v0.1: `$prop()` fields are `Supplier<T>` getters or `State<T>` if reactive — specifically: **props are passed as `Supplier<T>` (or plain `T` wrapped in `() -> expr` by caller)** so child components stay fine-grained reactive when parent state changes! And for `Runnable` / `Consumer<...>` callback props, passing the lambda directly or via `Supplier<Runnable>` works seamlessly — let's standardize on:
  - In `TodoRow.java`, `int index = $prop();` generates field `private final Supplier<Integer> index;` and constructor parameter `Supplier<Integer> index`. Every read of `index` in `TodoRow` is rewritten to `this.index.get()`!
  - If a prop has a default (`Runnable onRemove = $prop(() -> {});`), the generated class provides both a full constructor and a convenient builder/helper or `Objects.requireNonNullElse(onRemove, () -> (() -> {}))` so omitted optional props pass `null` or use the default!
  - When a parent renders `<TodoRow index={i} label={item} onRemove={() -> removeItem(i)} />`, the compiler passes `() -> i, () -> item, () -> (() -> removeItem(i))` (using named-arg ordering resolved from sibling `.jui` files OR static `Props` builder class!).
  - **EVEN BETTER — Static Builder Pattern for Props!**
    Every generated component `TodoRow` includes a `public static class Props` with fluent setters.
    For every `$prop()` field `T name`, `Props` generates **both** overloads:
    - `public Props name(Supplier<BoxedT> supplier)` (reactive getter)
    - `public Props name(BoxedT value) { return name(() -> value); }` (direct value — also matches void lambdas like `Runnable` and method references `this::foo`!)
    When calling `<TodoRow index={i} label={item} onRemove={() -> removeItem(i)} />`:
    - If the attribute expression is a lambda (`... -> ...`) or method reference (`...::...`) or refers to a component method name, emit `.onRemove(() -> removeItem(i))` directly.
    - If the attribute is a string literal `label="Hello"`, emit `.label("Hello")`.
    - Otherwise (value/reactive expression like `{i}`, `{item}`, `{count * 2}`), emit `.index(() -> (i))` so updates stay fine-grained reactive!
    - If the component tag has child markup (`<Card><p>Hi</p></Card>`), emit `.children((parent, anchor) -> { ... })` matching `Slot`.
    **WHY THIS IS GENIUS:**
    1. Order of attributes in `<TodoRow label={item} index={i} />` DOES NOT MATTER!
    2. Optional props with defaults work automatically without overloading explosions!
    3. The compiler does **NOT** need to parse sibling `.jui` files to know parameter positions!
    4. `javac` type-checks every single prop name and type at compile time!
    5. `<slot />` simply adds `.children(slot)` to `Props`!
- Scoped `<style>`:
  - Compiler computes a short deterministic hash per component (e.g. `jui-a3f9c1`).
  - Registers all CSS rules in a `static { ... }` or once-per-app `ensureStyles()` method via `Dom.registerCssRule(...)`.
  - Appends the scope class `jui-a3f9c1` to every HTML element inside that component!
