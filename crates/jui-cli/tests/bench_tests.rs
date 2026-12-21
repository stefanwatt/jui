//! Repeatable performance baseline for the 1,000-row list workload and incremental rebuild path.
//!
//! Run through `./scripts/bench.sh` (or `cargo test -p jui-cli --test bench_tests -- --ignored --nocapture`).

mod support;

use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use jui_gpui::dom::{DomArena, NodeKind};
use jui_gpui::protocol::{decode_commands, EVENT_CLICK};
use jui_gpui::style::resolve_element_style_with_state;

use support::E2eProject;

const BENCH_ROW_JAVA: &str = r#"
package bench;

public record BenchRow(int id, String title, boolean done) {
    public BenchRow withTitle(String next) {
        return new BenchRow(id, next, done);
    }
}
"#;

const BENCH_APP_JUI: &str = r#"
<script>
    package bench;
    import java.util.ArrayList;
    import java.util.Collections;
    import java.util.List;

    List<BenchRow> rows = $state(new ReactiveList<>(seedRows(1000)));
    boolean flip = $state(false);
    String filter = $state("");
    int revision = $state(0);

    List<BenchRow> visible = $derived(computeVisible());

    List<BenchRow> seedRows(int count) {
        List<BenchRow> seed = new ArrayList<>(count);
        for (int i = 1; i <= count; i++) {
            seed.add(new BenchRow(i, "Row " + i, i % 2 == 0));
        }
        return seed;
    }

    List<BenchRow> computeVisible() {
        List<BenchRow> out = new ArrayList<>();
        boolean active = filter != null && !filter.isEmpty();
        for (BenchRow row : rows) {
            if (!active || row.title().contains(filter)) {
                out.add(row);
            }
        }
        return out;
    }

    void updateOne() {
        if (rows.size() <= 500) return;
        BenchRow row = rows.get(500);
        flip = !flip;
        String next = flip ? "Row 500 alpha" : "Row 500 bravo";
        rows.set(500, row.withTitle(next));
        revision = revision + 1;
    }

    void reverse() {
        List<BenchRow> next = new ArrayList<>(rows);
        Collections.reverse(next);
        rows.clear();
        rows.addAll(next);
        revision = revision + 1;
    }

    void toggleFilter() {
        filter = filter == null || filter.isEmpty() ? "Row 5" : "";
        revision = revision + 1;
    }

    void append() {
        int id = rows.size() + 1;
        rows.add(new BenchRow(id, "Row " + id + " appended", false));
        revision = revision + 1;
    }
</script>

<div class="bench-root flex flex-col gap-1 p-2">
    <div class="bench-toolbar flex flex-row gap-2">
        <button class="btn-update" onclick={updateOne}>Update one</button>
        <button class="btn-reverse" onclick={reverse}>Reverse</button>
        <button class="btn-filter" onclick={toggleFilter}>Filter</button>
        <button class="btn-append" onclick={append}>Append</button>
        <span class="bench-revision">{revision}</span>
    </div>
    <div class="bench-list flex flex-col gap-1 overflow-y-auto min-h-0">
        {#each visible as row, i (row.id())}
            {@const var label = row.title()}
            <div class="bench-row flex flex-row items-center justify-between">
                <span class="bench-title">{label}</span>
                <span class="bench-index">{i}</span>
            </div>
        {/each}
    </div>
</div>

<style>
    .bench-root {
        background-color: #11111b;
        color: #cdd6f4;
    }
    .bench-row {
        background-color: #181825;
        border-radius: 6px;
        border-color: #313244;
        border-width: 1px;
    }
    .bench-title {
        color: #cdd6f4;
    }
    .bench-index {
        color: #6c7086;
    }
</style>
"#;

fn median(values: &mut [u64]) -> u64 {
    assert!(!values.is_empty());
    values.sort_unstable();
    values[values.len() / 2]
}

fn apply_batches_timed(
    arena: &mut DomArena,
    batches: &[Vec<u8>],
) -> Result<(u64, u64, usize, usize), String> {
    let mut decode_ns = 0u64;
    let mut apply_ns = 0u64;
    let mut bytes = 0usize;
    let mut command_count = 0usize;
    for (idx, batch) in batches.iter().enumerate() {
        bytes += batch.len();
        let started = Instant::now();
        let decoded = decode_commands(batch)
            .map_err(|e| format!("failed to decode bench batch #{idx}: {e}"))?;
        decode_ns += started.elapsed().as_nanos() as u64;
        command_count += decoded.len();
        let started = Instant::now();
        for cmd in decoded {
            arena.apply_command(cmd);
        }
        apply_ns += started.elapsed().as_nanos() as u64;
    }
    Ok((decode_ns, apply_ns, bytes, command_count))
}

fn collect_element_ids(arena: &DomArena) -> Vec<u32> {
    fn walk(arena: &DomArena, id: u32, out: &mut Vec<u32>) {
        if let Some(node) = arena.get(id) {
            if let NodeKind::Element(el) = &node.kind {
                out.push(id);
                for &child in &el.children {
                    walk(arena, child, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    for &id in arena.root_children() {
        walk(arena, id, &mut out);
    }
    out
}

fn uncached_style_resolution_ns(arena: &DomArena, ids: &[u32]) -> u64 {
    let started = Instant::now();
    for &id in ids {
        if let Some(node) = arena.get(id) {
            if let NodeKind::Element(el) = &node.kind {
                let resolved = resolve_element_style_with_state(
                    &el.tag,
                    &el.classes,
                    el.attrs.get("style").map(String::as_str),
                    arena.css_rules(),
                    false,
                    arena.is_disabled(id),
                );
                black_box(resolved);
            }
        }
    }
    started.elapsed().as_nanos() as u64
}

fn cached_style_frame_ns(arena: &mut DomArena, ids: &[u32]) -> u64 {
    let started = Instant::now();
    for &id in ids {
        let resolved = arena.resolve_node_style(id, false);
        black_box(resolved);
    }
    started.elapsed().as_nanos() as u64
}

fn jdk_tool(name: &str) -> PathBuf {
    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        let candidate = PathBuf::from(java_home).join("bin").join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

fn collect_java_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_java_files(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("java") {
                out.push(path);
            }
        }
    }
}

#[test]
#[ignore = "performance benchmark; run via ./scripts/bench.sh"]
fn benchmark_1000_row_list_baseline() {
    let mut app = E2eProject::inline("App", BENCH_APP_JUI)
        .with_java("bench/BenchRow.java", BENCH_ROW_JAVA)
        .entry("App")
        .mount()
        .expect("mount 1000-row benchmark fixture");

    assert_eq!(app.find_by_class("bench-row").len(), 1000);

    // ---- Initial mount on 1,000 rows ----
    let mount_batches = app.mount_batches().to_vec();
    let mut shadow = DomArena::new();
    let (mount_decode_ns, mount_apply_ns, mount_bytes, mount_commands) =
        apply_batches_timed(&mut shadow, &mount_batches).expect("apply mount commands");
    let mount_java_ns = app.mount_java_nanos();
    let element_ids = collect_element_ids(&shadow);
    let mount_style_uncached_ns = uncached_style_resolution_ns(&shadow, &element_ids);
    let mount_style_cached_frame_ns = cached_style_frame_ns(&mut shadow, &element_ids);

    println!(
        "BENCH mount rows=1000 java_ns={mount_java_ns} buffer_bytes={mount_bytes} commands={mount_commands} decode_ns={mount_decode_ns} apply_ns={mount_apply_ns} style_uncached_ns={mount_style_uncached_ns} style_cached_frame_ns={mount_style_cached_frame_ns} elements={}",
        element_ids.len()
    );

    // ---- Single-row update on 1,000 rows ----
    let update_cb = app
        .callback(app.one_by_class("btn-update"), EVENT_CLICK)
        .expect("update button callback");
    for _ in 0..2 {
        let out = app.click(update_cb).expect("warmup single-row update");
        apply_batches_timed(&mut shadow, &out.batches).expect("sync shadow after update warmup");
    }
    let mut update_java = Vec::new();
    let mut update_bytes = Vec::new();
    let mut update_apply = Vec::new();
    let mut update_decode = Vec::new();
    let mut update_style = Vec::new();
    for _ in 0..7 {
        let out = app.click(update_cb).expect("single-row update");
        let (decode_ns, apply_ns, bytes, _cmds) =
            apply_batches_timed(&mut shadow, &out.batches).expect("apply update commands");
        let style_ns = cached_style_frame_ns(&mut shadow, &element_ids);
        update_java.push(out.java_nanos);
        update_bytes.push(bytes as u64);
        update_apply.push(apply_ns);
        update_decode.push(decode_ns);
        update_style.push(style_ns);
    }
    println!(
        "BENCH update_one java_ns={} buffer_bytes={} apply_ns={} decode_ns={} style_cached_frame_ns={}",
        median(&mut update_java),
        median(&mut update_bytes),
        median(&mut update_apply),
        median(&mut update_decode),
        median(&mut update_style)
    );

    // ---- List reverse on 1,000 rows ----
    let reverse_cb = app
        .callback(app.one_by_class("btn-reverse"), EVENT_CLICK)
        .expect("reverse button callback");
    let warm = app.click(reverse_cb).expect("warmup reverse");
    apply_batches_timed(&mut shadow, &warm.batches).expect("sync shadow after reverse warmup");
    let mut reverse_java = Vec::new();
    let mut reverse_bytes = Vec::new();
    let mut reverse_apply = Vec::new();
    let mut reverse_decode = Vec::new();
    let mut reverse_commands = Vec::new();
    for _ in 0..4 {
        let out = app.click(reverse_cb).expect("reverse rows");
        let (decode_ns, apply_ns, bytes, cmds) =
            apply_batches_timed(&mut shadow, &out.batches).expect("apply reverse commands");
        reverse_java.push(out.java_nanos);
        reverse_bytes.push(bytes as u64);
        reverse_apply.push(apply_ns);
        reverse_decode.push(decode_ns);
        reverse_commands.push(cmds as u64);
    }
    println!(
        "BENCH reverse java_ns={} buffer_bytes={} commands={} apply_ns={} decode_ns={}",
        median(&mut reverse_java),
        median(&mut reverse_bytes),
        median(&mut reverse_commands),
        median(&mut reverse_apply),
        median(&mut reverse_decode)
    );

    // ---- List filter on 1,000 rows (Row 5 -> 111 rows, then clear -> 1,000) ----
    let filter_cb = app
        .callback(app.one_by_class("btn-filter"), EVENT_CLICK)
        .expect("filter button callback");
    // Warm up both directions.
    let warm = app.click(filter_cb).expect("warmup filter apply");
    apply_batches_timed(&mut shadow, &warm.batches).expect("sync shadow after filter warmup");
    assert_eq!(app.find_by_class("bench-row").len(), 111);
    let warm = app.click(filter_cb).expect("warmup filter clear");
    apply_batches_timed(&mut shadow, &warm.batches).expect("sync shadow after filter clear warmup");
    assert_eq!(app.find_by_class("bench-row").len(), 1000);

    let mut filter_apply_java = Vec::new();
    let mut filter_apply_bytes = Vec::new();
    let mut filter_apply_apply = Vec::new();
    let mut filter_clear_java = Vec::new();
    let mut filter_clear_bytes = Vec::new();
    let mut filter_clear_apply = Vec::new();
    for _ in 0..2 {
        let out = app.click(filter_cb).expect("apply filter");
        assert_eq!(app.find_by_class("bench-row").len(), 111);
        let (_decode_ns, apply_ns, bytes, _cmds) =
            apply_batches_timed(&mut shadow, &out.batches).expect("apply filter commands");
        filter_apply_java.push(out.java_nanos);
        filter_apply_bytes.push(bytes as u64);
        filter_apply_apply.push(apply_ns);

        let out = app.click(filter_cb).expect("clear filter");
        assert_eq!(app.find_by_class("bench-row").len(), 1000);
        let (_decode_ns, apply_ns, bytes, _cmds) =
            apply_batches_timed(&mut shadow, &out.batches).expect("apply filter-clear commands");
        filter_clear_java.push(out.java_nanos);
        filter_clear_bytes.push(bytes as u64);
        filter_clear_apply.push(apply_ns);
    }
    println!(
        "BENCH filter_apply java_ns={} buffer_bytes={} apply_ns={}",
        median(&mut filter_apply_java),
        median(&mut filter_apply_bytes),
        median(&mut filter_apply_apply)
    );
    println!(
        "BENCH filter_clear java_ns={} buffer_bytes={} apply_ns={}",
        median(&mut filter_clear_java),
        median(&mut filter_clear_bytes),
        median(&mut filter_clear_apply)
    );

    // ---- Append one row to 1,000-row list ----
    let append_cb = app
        .callback(app.one_by_class("btn-append"), EVENT_CLICK)
        .expect("append button callback");
    for _ in 0..2 {
        let out = app.click(append_cb).expect("warmup append");
        apply_batches_timed(&mut shadow, &out.batches).expect("sync shadow after append warmup");
    }
    let mut append_java = Vec::new();
    let mut append_bytes = Vec::new();
    let mut append_apply = Vec::new();
    for _ in 0..5 {
        let out = app.click(append_cb).expect("append row");
        let (_decode_ns, apply_ns, bytes, _cmds) =
            apply_batches_timed(&mut shadow, &out.batches).expect("apply append commands");
        append_java.push(out.java_nanos);
        append_bytes.push(bytes as u64);
        append_apply.push(apply_ns);
    }
    println!(
        "BENCH append java_ns={} buffer_bytes={} apply_ns={}",
        median(&mut append_java),
        median(&mut append_bytes),
        median(&mut append_apply)
    );

    let dispose = app.dispose().expect("dispose benchmark session");
    assert_eq!(dispose.registered_count, 0);

    // ---- Incremental rebuild latency: `jui compile` + `javac` on examples/workbench ----
    let root = support::repo_root();
    let workbench = root.join("examples/workbench");
    let runtime_classes = root.join("java/jui-runtime/build/classes");
    let jar = workbench.join("libs/workbench-json.jar");
    assert!(
        runtime_classes.is_dir(),
        "runtime classes missing at {}; run ./scripts/verify.sh or compile the Java runtime first",
        runtime_classes.display()
    );
    let mut model_sources = Vec::new();
    collect_java_files(&workbench.join("model"), &mut model_sources);
    let temp_root = std::env::temp_dir().join(format!("jui-bench-rebuild-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);
    fs::create_dir_all(&temp_root).unwrap();

    let jui_bin = env!("CARGO_BIN_EXE_jui");
    let javac = jdk_tool("javac");
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut compile_ms = Vec::new();
    let mut javac_ms = Vec::new();
    let mut total_ms = Vec::new();

    for iter in 0..5 {
        let gen_dir = temp_root.join(format!("gen-{iter}"));
        let classes_dir = temp_root.join(format!("classes-{iter}"));
        let started = Instant::now();
        let output = Command::new(jui_bin)
            .arg("compile")
            .arg(&workbench)
            .arg("--out")
            .arg(&gen_dir)
            .output()
            .expect("run jui compile");
        let compile_elapsed = started.elapsed();
        assert!(
            output.status.success(),
            "jui compile failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        let mut java_sources = Vec::new();
        collect_java_files(&gen_dir, &mut java_sources);
        java_sources.extend(model_sources.iter().cloned());
        fs::create_dir_all(&classes_dir).unwrap();
        let cp = format!("{}{sep}{}", runtime_classes.display(), jar.display());
        let started = Instant::now();
        let output = Command::new(&javac)
            .arg("--release")
            .arg("25")
            .arg("-cp")
            .arg(&cp)
            .arg("-d")
            .arg(&classes_dir)
            .args(&java_sources)
            .output()
            .expect("run javac");
        let javac_elapsed = started.elapsed();
        assert!(
            output.status.success(),
            "javac failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        if iter != 0 {
            let compile_us = compile_elapsed.as_micros() as u64;
            let javac_us = javac_elapsed.as_micros() as u64;
            compile_ms.push(compile_us);
            javac_ms.push(javac_us);
            total_ms.push(compile_us + javac_us);
        }
    }
    println!(
        "BENCH rebuild compile_us={} javac_us={} total_us={}",
        median(&mut compile_ms),
        median(&mut javac_ms),
        median(&mut total_ms)
    );
    let _ = fs::remove_dir_all(&temp_root);
}
