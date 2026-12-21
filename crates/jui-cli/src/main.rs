use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use jui_compiler::{compile_file, CompileOutput};
use jui_lsp::manifest::{
    join_classpath, join_classpath_with_runtime, load_manifest, resolve_assets_dir,
    resolve_classpath,
};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let result = match args[0].as_str() {
        "compile" => cmd_compile(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "dev" => cmd_dev(&args[1..]),
        "lsp" => {
            jui_lsp::run_stdio();
            Ok(())
        }
        other => Err(format!(
            "Unknown subcommand `{other}`.\nRun `jui --help` for usage."
        )),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    println!(
        "\
jui - Compiler and runner for JUI (.jui) single-file Java GUI components

USAGE:
    jui compile <input_dir_or_file> --out <out_dir> [OPTIONS]
    jui run <dir_or_entry.jui> [OPTIONS]
    jui dev <dir_or_entry.jui> [OPTIONS]
    jui lsp                  Start the Language Server Protocol server over stdio

OPTIONS (jui.toml in the project directory is loaded automatically when present):
    --title <TITLE>          Window title (default: \"JUI App\" or [app].name)
    --width <PX>             Window width in pixels (default: 900 or [app].width)
    --height <PX>            Window height in pixels (default: 650 or [app].height)
    --runtime-cp <PATH>      Classpath for dev.jui runtime classes
    --cp <PATH[:PATH...]>    Project classpath entry/glob, repeatable (extends [java].classpath)
    --assets <DIR>           Static assets root directory (overrides [app].assets)
    --native-lib <PATH>      Path to libjui_gpui native shared library
    -h, --help               Print help"
    );
}

#[derive(Debug, PartialEq, Eq)]
struct CompileArgs {
    input: PathBuf,
    out_dir: PathBuf,
    cp: Vec<String>,
    assets: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
struct RunArgs {
    target: PathBuf,
    title: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    runtime_cp: Option<PathBuf>,
    native_lib: Option<PathBuf>,
    cp: Vec<String>,
    assets: Option<PathBuf>,
}

fn parse_compile_args(args: &[String]) -> Result<CompileArgs, String> {
    let mut input: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut cp: Vec<String> = Vec::new();
    let mut assets: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --out".to_string())?;
                out_dir = Some(PathBuf::from(val));
            }
            arg if arg.starts_with("--out=") => {
                out_dir = Some(PathBuf::from(&arg["--out=".len()..]));
            }
            "--cp" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --cp".to_string())?;
                cp.push(val.clone());
            }
            arg if arg.starts_with("--cp=") => {
                cp.push(arg["--cp=".len()..].to_string());
            }
            "--assets" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --assets".to_string())?;
                assets = Some(PathBuf::from(val));
            }
            arg if arg.starts_with("--assets=") => {
                assets = Some(PathBuf::from(&arg["--assets=".len()..]));
            }
            arg if arg.starts_with('-') => {
                return Err(format!("Unknown option `{arg}` for `jui compile`"));
            }
            pos => {
                if input.is_some() {
                    return Err(format!("Unexpected extra argument `{pos}`"));
                }
                input = Some(PathBuf::from(pos));
            }
        }
        i += 1;
    }

    let input = input.ok_or_else(|| "Usage: jui compile <input_dir_or_file> --out <out_dir>".to_string())?;
    let out_dir = out_dir.ok_or_else(|| "Missing required `--out <out_dir>` option".to_string())?;
    Ok(CompileArgs {
        input,
        out_dir,
        cp,
        assets,
    })
}

fn parse_run_args(args: &[String]) -> Result<RunArgs, String> {
    let mut target: Option<PathBuf> = None;
    let mut title: Option<String> = None;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut runtime_cp: Option<PathBuf> = None;
    let mut native_lib: Option<PathBuf> = None;
    let mut cp: Vec<String> = Vec::new();
    let mut assets: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--title" => {
                i += 1;
                title = Some(
                    args.get(i)
                        .ok_or_else(|| "Missing value for --title".to_string())?
                        .clone(),
                );
            }
            arg if arg.starts_with("--title=") => {
                title = Some(arg["--title=".len()..].to_string());
            }
            "--width" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --width".to_string())?;
                width = Some(
                    v.parse::<u32>()
                        .map_err(|_| format!("Invalid --width value `{v}`"))?,
                );
            }
            arg if arg.starts_with("--width=") => {
                let v = &arg["--width=".len()..];
                width = Some(
                    v.parse::<u32>()
                        .map_err(|_| format!("Invalid --width value `{v}`"))?,
                );
            }
            "--height" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --height".to_string())?;
                height = Some(
                    v.parse::<u32>()
                        .map_err(|_| format!("Invalid --height value `{v}`"))?,
                );
            }
            arg if arg.starts_with("--height=") => {
                let v = &arg["--height=".len()..];
                height = Some(
                    v.parse::<u32>()
                        .map_err(|_| format!("Invalid --height value `{v}`"))?,
                );
            }
            "--runtime-cp" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --runtime-cp".to_string())?;
                runtime_cp = Some(PathBuf::from(v));
            }
            arg if arg.starts_with("--runtime-cp=") => {
                runtime_cp = Some(PathBuf::from(&arg["--runtime-cp=".len()..]));
            }
            "--native-lib" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --native-lib".to_string())?;
                native_lib = Some(PathBuf::from(v));
            }
            arg if arg.starts_with("--native-lib=") => {
                native_lib = Some(PathBuf::from(&arg["--native-lib=".len()..]));
            }
            "--cp" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --cp".to_string())?;
                cp.push(v.clone());
            }
            arg if arg.starts_with("--cp=") => {
                cp.push(arg["--cp=".len()..].to_string());
            }
            "--assets" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "Missing value for --assets".to_string())?;
                assets = Some(PathBuf::from(v));
            }
            arg if arg.starts_with("--assets=") => {
                assets = Some(PathBuf::from(&arg["--assets=".len()..]));
            }
            arg if arg.starts_with('-') => {
                return Err(format!("Unknown option `{arg}` for `jui run`"));
            }
            pos => {
                if target.is_some() {
                    return Err(format!("Unexpected extra argument `{pos}`"));
                }
                target = Some(PathBuf::from(pos));
            }
        }
        i += 1;
    }

    let target = target.ok_or_else(|| "Usage: jui run <dir_or_entry.jui> [OPTIONS]".to_string())?;
    Ok(RunArgs {
        target,
        title,
        width,
        height,
        runtime_cp,
        native_lib,
        cp,
        assets,
    })
}

fn cmd_compile(raw_args: &[String]) -> Result<(), String> {
    let args = parse_compile_args(raw_args)?;
    let proj_dir = if args.input.is_file() {
        args.input
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    } else {
        args.input.clone()
    };
    // Validate jui.toml (if present) and resolve classpath/assets flags even though
    // `jui compile` emits generated Java source rather than invoking javac itself.
    let manifest = load_manifest(&proj_dir)?;
    let _classpath = resolve_classpath(&proj_dir, manifest.as_ref(), &args.cp)?;
    let _assets_dir = resolve_assets_dir(&proj_dir, manifest.as_ref(), args.assets.as_deref());

    let compiled = compile_input_to_dir(&args.input, &args.out_dir)?;
    for (src, out_path, _) in &compiled {
        println!("Compiled {} -> {}", src.display(), out_path.display());
    }
    Ok(())
}

fn cmd_run(raw_args: &[String]) -> Result<(), String> {
    let args = parse_run_args(raw_args)?;

    let (proj_dir, explicit_entry) = resolve_project_target(&args.target)?;
    let manifest = load_manifest(&proj_dir)?;
    let requested_entry = explicit_entry.or_else(|| {
        entry_component_from_manifest(manifest.as_ref().and_then(|m| m.app.entry.as_deref()))
    });
    let title = args
        .title
        .or_else(|| manifest.as_ref().and_then(|m| m.app.name.clone()))
        .unwrap_or_else(|| "JUI App".to_string());
    let width = args
        .width
        .or_else(|| manifest.as_ref().and_then(|m| m.app.width))
        .unwrap_or(900);
    let height = args
        .height
        .or_else(|| manifest.as_ref().and_then(|m| m.app.height))
        .unwrap_or(650);
    let project_cp = resolve_classpath(&proj_dir, manifest.as_ref(), &args.cp)?;
    let assets_dir = resolve_assets_dir(&proj_dir, manifest.as_ref(), args.assets.as_deref());

    let build_dir = proj_dir.join(".jui-build");
    let src_dir = build_dir.join("src");
    let classes_dir = build_dir.join("classes");

    // Clean previous generated sources so stale components don't linger
    if src_dir.exists() {
        fs::remove_dir_all(&src_dir)
            .map_err(|e| format!("Failed to clean {}: {e}", src_dir.display()))?;
    }
    fs::create_dir_all(&src_dir)
        .map_err(|e| format!("Failed to create {}: {e}", src_dir.display()))?;
    fs::create_dir_all(&classes_dir)
        .map_err(|e| format!("Failed to create {}: {e}", classes_dir.display()))?;

    // 1. Compile all .jui files in proj_dir and collect plain .java files
    let compiled = compile_input_to_dir(&proj_dir, &src_dir)?;
    if compiled.is_empty() {
        return Err(format!("No .jui files found in {}", proj_dir.display()));
    }
    let java_files = collect_java_files(&proj_dir)?;

    // Determine entry component
    let entry_output = select_entry_component(&compiled, requested_entry.as_deref())?;
    let entry_fqn = match &entry_output.package_name {
        Some(pkg) => format!("{pkg}.{}", entry_output.component_name),
        None => entry_output.component_name.clone(),
    };

    // 2. Emit JuiEntrypoint.java
    let entrypoint_path = src_dir.join("JuiEntrypoint.java");
    let entrypoint_src = format!(
        "// Generated by jui-cli\n\
public final class JuiEntrypoint {{\n\
    public static void main(String[] args) {{\n\
        dev.jui.App.run(\"{}\", {}, {}, {}::new);\n\
    }}\n\
}}\n",
        jui_compiler::codegen::escape_java_string(&title),
        width,
        height,
        entry_fqn
    );
    fs::write(&entrypoint_path, entrypoint_src)
        .map_err(|e| format!("Failed to write {}: {e}", entrypoint_path.display()))?;

    // 3. Locate runtime classpath and native library
    let runtime_cp = match args.runtime_cp {
        Some(p) => p,
        None => detect_runtime_cp(&proj_dir).ok_or_else(|| {
            "Could not auto-detect dev.jui runtime classes (java/jui-runtime/build/classes). \
             Pass `--runtime-cp <path>` explicitly."
                .to_string()
        })?,
    };
    let native_lib = args.native_lib.or_else(|| detect_native_lib(&proj_dir));
    let javac_cp = join_classpath_with_runtime(&runtime_cp, &project_cp)?;

    // 4. Invoke javac
    let javac = find_jdk_tool("javac");
    let mut javac_cmd = Command::new(&javac);
    javac_cmd
        .arg("-cp")
        .arg(&javac_cp)
        .arg("-d")
        .arg(&classes_dir);
    for (_, java_path, _) in &compiled {
        javac_cmd.arg(java_path);
    }
    for java_path in &java_files {
        javac_cmd.arg(java_path);
    }
    javac_cmd.arg(&entrypoint_path);

    let javac_out = javac_cmd
        .output()
        .map_err(|e| format!("Failed to invoke `{}`: {e}", javac.display()))?;

    if !javac_out.status.success() {
        let stderr = String::from_utf8_lossy(&javac_out.stderr);
        let stdout = String::from_utf8_lossy(&javac_out.stdout);
        let translated = translate_javac_diagnostics(&stderr);
        if !stdout.trim().is_empty() {
            eprintln!("{stdout}");
        }
        if !translated.trim().is_empty() {
            eprintln!("{translated}");
        }
        return Err(format!(
            "javac failed with exit code {}",
            javac_out.status.code().unwrap_or(1)
        ));
    }

    // 5. Invoke java
    let java = find_jdk_tool("java");
    let mut runtime_entries = vec![runtime_cp, classes_dir];
    runtime_entries.extend(project_cp.iter().cloned());
    let full_cp = join_classpath(&runtime_entries)?;

    let mut java_cmd = Command::new(&java);
    java_cmd.arg("--enable-native-access=ALL-UNNAMED");
    if let Some(lib) = &native_lib {
        java_cmd.arg(format!("-Djui.native.lib={}", lib.display()));
    }
    java_cmd
        .env("JUI_ASSETS_DIR", &assets_dir)
        .arg("-cp")
        .arg(&full_cp)
        .arg("JuiEntrypoint");

    let status = java_cmd
        .status()
        .map_err(|e| format!("Failed to invoke `{}`: {e}", java.display()))?;

    if !status.success() {
        return Err(format!(
            "JUI application exited with status {}",
            status.code().unwrap_or(1)
        ));
    }
    Ok(())
}

fn cmd_dev(raw_args: &[String]) -> Result<(), String> {
    let args = parse_run_args(raw_args)?;

    let (proj_dir, explicit_entry) = resolve_project_target(&args.target)?;
    let manifest = load_manifest(&proj_dir)?;
    let requested_entry = explicit_entry.or_else(|| {
        entry_component_from_manifest(manifest.as_ref().and_then(|m| m.app.entry.as_deref()))
    });
    let title = args
        .title
        .or_else(|| manifest.as_ref().and_then(|m| m.app.name.clone()))
        .unwrap_or_else(|| "JUI App".to_string());
    let width = args
        .width
        .or_else(|| manifest.as_ref().and_then(|m| m.app.width))
        .unwrap_or(900);
    let height = args
        .height
        .or_else(|| manifest.as_ref().and_then(|m| m.app.height))
        .unwrap_or(650);
    let project_cp = resolve_classpath(&proj_dir, manifest.as_ref(), &args.cp)?;
    let assets_dir = resolve_assets_dir(&proj_dir, manifest.as_ref(), args.assets.as_deref());

    let runtime_cp = match args.runtime_cp {
        Some(p) => p,
        None => detect_runtime_cp(&proj_dir).ok_or_else(|| {
            "Could not auto-detect dev.jui runtime classes (java/jui-runtime/build/classes). \
             Pass `--runtime-cp <path>` explicitly."
                .to_string()
        })?,
    };
    let native_lib = args.native_lib.or_else(|| detect_native_lib(&proj_dir));

    let dev_build_root = proj_dir.join(".jui-build").join("dev");
    if dev_build_root.exists() {
        let _ = fs::remove_dir_all(&dev_build_root);
    }
    fs::create_dir_all(&dev_build_root)
        .map_err(|e| format!("Failed to create {}: {e}", dev_build_root.display()))?;

    let mut generation: u64 = 1;
    let mut last_snapshot = snapshot_project_files(&proj_dir)?;
    let initial_build = build_dev_generation(
        &proj_dir,
        requested_entry.as_deref(),
        &runtime_cp,
        &project_cp,
        &dev_build_root,
        generation,
    );

    let java = find_jdk_tool("java");
    let mut java_cmd = Command::new(&java);
    java_cmd.arg("--enable-native-access=ALL-UNNAMED");
    if let Some(lib) = &native_lib {
        java_cmd.arg(format!("-Djui.native.lib={}", lib.display()));
    }
    let mut dev_cp_entries = vec![runtime_cp.clone()];
    dev_cp_entries.extend(project_cp.iter().cloned());
    let dev_cp = join_classpath(&dev_cp_entries)?;
    java_cmd
        .env("JUI_ASSETS_DIR", &assets_dir)
        .arg("-cp")
        .arg(&dev_cp)
        .arg("dev.jui.DevRunner")
        .arg(&title)
        .arg(width.to_string())
        .arg(height.to_string());

    match &initial_build {
        Ok((classes_dir, entry_fqn)) => {
            java_cmd.arg(classes_dir).arg(entry_fqn);
        }
        Err(err) => {
            eprintln!("[jui dev] initial build error:\n{err}");
            java_cmd.arg("--error").arg(encode_base64(err.as_bytes()));
        }
    }

    java_cmd.stdin(Stdio::piped());

    let mut child = java_cmd
        .spawn()
        .map_err(|e| format!("Failed to launch `{}`: {e}", java.display()))?;
    let mut child_stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open stdin pipe to DevRunner".to_string())?;

    println!(
        "[jui dev] watching {} for .jui/.java changes (close window or Ctrl+C to exit)",
        proj_dir.display()
    );

    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| format!("Failed polling DevRunner process: {e}"))?
        {
            if !status.success() {
                return Err(format!(
                    "JUI dev process exited with status {}",
                    status.code().unwrap_or(1)
                ));
            }
            return Ok(());
        }

        thread::sleep(Duration::from_millis(150));

        let next_snapshot = match snapshot_project_files(&proj_dir) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if next_snapshot == last_snapshot {
            continue;
        }
        last_snapshot = next_snapshot;

        // Small debounce so rapid multi-file saves settle into one rebuild.
        thread::sleep(Duration::from_millis(40));
        if let Ok(settled) = snapshot_project_files(&proj_dir) {
            last_snapshot = settled;
        }

        generation += 1;
        println!("[jui dev] change detected — rebuilding (gen #{generation})...");

        let command_line = match build_dev_generation(
            &proj_dir,
            requested_entry.as_deref(),
            &runtime_cp,
            &project_cp,
            &dev_build_root,
            generation,
        ) {
            Ok((classes_dir, entry_fqn)) => {
                prune_old_generations(&dev_build_root, generation);
                format!("RELOAD\t{}\t{}\n", classes_dir.display(), entry_fqn)
            }
            Err(err) => {
                eprintln!("[jui dev] build failed:\n{err}");
                format!("ERROR\t{}\n", encode_base64(err.as_bytes()))
            }
        };

        if child_stdin.write_all(command_line.as_bytes()).is_err() || child_stdin.flush().is_err() {
            // Child process closed stdin / exited.
            let _ = child.wait();
            return Ok(());
        }
    }
}

fn resolve_project_target(target: &Path) -> Result<(PathBuf, Option<String>), String> {
    if target.is_file() {
        let stem = target
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Invalid entry file `{}`", target.display()))?
            .to_string();
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        Ok((parent, Some(stem)))
    } else if target.is_dir() {
        Ok((target.to_path_buf(), None))
    } else {
        Err(format!("Target `{}` does not exist", target.display()))
    }
}

fn entry_component_from_manifest(entry: Option<&str>) -> Option<String> {
    let entry = entry?.trim();
    if entry.is_empty() {
        return None;
    }
    Path::new(entry)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn build_dev_generation(
    proj_dir: &Path,
    requested_entry: Option<&str>,
    runtime_cp: &Path,
    project_cp: &[PathBuf],
    dev_build_root: &Path,
    generation: u64,
) -> Result<(PathBuf, String), String> {
    let gen_dir = dev_build_root.join(format!("gen-{generation}"));
    let src_dir = gen_dir.join("src");
    let classes_dir = gen_dir.join("classes");

    fs::create_dir_all(&src_dir)
        .map_err(|e| format!("Failed to create {}: {e}", src_dir.display()))?;
    fs::create_dir_all(&classes_dir)
        .map_err(|e| format!("Failed to create {}: {e}", classes_dir.display()))?;

    let compiled = compile_input_to_dir(proj_dir, &src_dir)?;
    if compiled.is_empty() {
        return Err(format!("No .jui files found in {}", proj_dir.display()));
    }
    let java_files = collect_java_files(proj_dir)?;

    let entry_output = select_entry_component(&compiled, requested_entry)?;
    let entry_fqn = match &entry_output.package_name {
        Some(pkg) => format!("{pkg}.{}", entry_output.component_name),
        None => entry_output.component_name.clone(),
    };

    let javac_cp = join_classpath_with_runtime(runtime_cp, project_cp)?;
    let javac = find_jdk_tool("javac");
    let mut javac_cmd = Command::new(&javac);
    javac_cmd
        .arg("-cp")
        .arg(&javac_cp)
        .arg("-d")
        .arg(&classes_dir);
    for (_, java_path, _) in &compiled {
        javac_cmd.arg(java_path);
    }
    for java_path in &java_files {
        javac_cmd.arg(java_path);
    }

    let javac_out = javac_cmd
        .output()
        .map_err(|e| format!("Failed to invoke `{}`: {e}", javac.display()))?;

    if !javac_out.status.success() {
        let stderr = String::from_utf8_lossy(&javac_out.stderr);
        let stdout = String::from_utf8_lossy(&javac_out.stdout);
        let mut msg = String::new();
        if !stdout.trim().is_empty() {
            msg.push_str(stdout.trim());
            msg.push('\n');
        }
        let translated = translate_javac_diagnostics(&stderr);
        if !translated.trim().is_empty() {
            msg.push_str(translated.trim());
        }
        if msg.is_empty() {
            msg = format!(
                "javac failed with exit code {}",
                javac_out.status.code().unwrap_or(1)
            );
        }
        return Err(msg);
    }

    Ok((classes_dir, entry_fqn))
}

fn prune_old_generations(dev_build_root: &Path, current_gen: u64) {
    if current_gen <= 3 {
        return;
    }
    let prune_before = current_gen - 3;
    if let Ok(entries) = fs::read_dir(dev_build_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                if let Some(num_str) = name.strip_prefix("gen-") {
                    if let Ok(n) = num_str.parse::<u64>() {
                        if n <= prune_before {
                            let _ = fs::remove_dir_all(&path);
                        }
                    }
                }
            }
        }
    }
}

/// Content-hashed snapshot of all `.jui` and `.java` files under `proj_dir` (immune to atomic rename-on-save).
fn snapshot_project_files(proj_dir: &Path) -> Result<BTreeMap<PathBuf, u64>, String> {
    let files = collect_files_by_extensions(proj_dir, &["jui", "java"])?;
    let mut map = BTreeMap::new();
    for path in files {
        if let Ok(bytes) = fs::read(&path) {
            map.insert(path, fnv1a_64(&bytes));
        }
    }
    Ok(map)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() { input[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn select_entry_component<'a>(
    compiled: &'a [(PathBuf, PathBuf, CompileOutput)],
    requested: Option<&str>,
) -> Result<&'a CompileOutput, String> {
    if let Some(name) = requested {
        return compiled
            .iter()
            .find(|(_, _, out)| out.component_name == name)
            .map(|(_, _, out)| out)
            .ok_or_else(|| format!("Entry component `{name}` not found"));
    }
    if let Some((_, _, app)) = compiled.iter().find(|(_, _, out)| out.component_name == "App") {
        return Ok(app);
    }
    if compiled.len() == 1 {
        return Ok(&compiled[0].2);
    }
    Err("Could not determine entry component: no `App.jui` found. Specify an entry file like `jui run path/to/Main.jui`.".to_string())
}

fn compile_input_to_dir(
    input: &Path,
    out_dir: &Path,
) -> Result<Vec<(PathBuf, PathBuf, CompileOutput)>, String> {
    let files = collect_jui_files(input)?;
    if files.is_empty() {
        return Err(format!("No .jui files found in {}", input.display()));
    }

    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create output dir {}: {e}", out_dir.display()))?;

    let mut results = Vec::with_capacity(files.len());
    for file in files {
        let output = compile_file(&file)
            .map_err(|e| format!("{}: {e}", file.display()))?;

        let mut dest_dir = out_dir.to_path_buf();
        if let Some(pkg) = &output.package_name {
            for seg in pkg.split('.') {
                dest_dir.push(seg);
            }
            fs::create_dir_all(&dest_dir)
                .map_err(|e| format!("Failed to create {}: {e}", dest_dir.display()))?;
        }

        let out_path = dest_dir.join(format!("{}.java", output.component_name));
        fs::write(&out_path, &output.java_source)
            .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;
        results.push((file, out_path, output));
    }

    Ok(results)
}

fn collect_jui_files(input: &Path) -> Result<Vec<PathBuf>, String> {
    if input.is_file() {
        return Ok(vec![input.to_path_buf()]);
    }
    collect_files_by_extensions(input, &["jui"])
}

fn collect_java_files(input: &Path) -> Result<Vec<PathBuf>, String> {
    if input.is_file() {
        return if input.extension().and_then(|e| e.to_str()) == Some("java") {
            Ok(vec![input.to_path_buf()])
        } else {
            Ok(Vec::new())
        };
    }
    collect_files_by_extensions(input, &["java"])
}

fn collect_files_by_extensions(input: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>, String> {
    if input.is_file() {
        let matches = input
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| extensions.contains(&ext));
        return Ok(if matches { vec![input.to_path_buf()] } else { Vec::new() });
    }
    if !input.is_dir() {
        return Err(format!("Input path `{}` does not exist", input.display()));
    }

    let mut files = Vec::new();
    collect_files_rec(input, extensions, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect_files_rec(dir: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read dir entry: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, ".jui-build" | "target" | ".git" | "node_modules") {
                continue;
            }
            collect_files_rec(&path, extensions, out)?;
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn find_jdk_tool(tool: &str) -> PathBuf {
    let exe_name = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_string()
    };

    if let Ok(java_home) = env::var("JAVA_HOME") {
        let candidate = PathBuf::from(java_home).join("bin").join(&exe_name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe_name)
}

fn detect_runtime_cp(proj_dir: &Path) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(abs) = proj_dir.canonicalize() {
        roots.push(abs);
    }
    if let Ok(cwd) = env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(p) = exe.parent() {
            roots.push(p.to_path_buf());
        }
    }

    for start in roots {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cur {
            let candidate = dir.join("java/jui-runtime/build/classes");
            if candidate.is_dir() {
                return Some(candidate);
            }
            cur = dir.parent();
        }
    }
    None
}

fn detect_native_lib(proj_dir: &Path) -> Option<PathBuf> {
    let lib_name = if cfg!(target_os = "macos") {
        "libjui_gpui.dylib"
    } else if cfg!(windows) {
        "jui_gpui.dll"
    } else {
        "libjui_gpui.so"
    };

    let rel_candidates = [
        format!("target/release/{lib_name}"),
        format!("target/debug/{lib_name}"),
        format!("crates/jui-gpui/target/release/{lib_name}"),
        format!("crates/jui-gpui/target/debug/{lib_name}"),
    ];

    let mut roots = Vec::new();
    if let Ok(abs) = proj_dir.canonicalize() {
        roots.push(abs);
    }
    if let Ok(cwd) = env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(p) = exe.parent() {
            roots.push(p.to_path_buf());
        }
    }

    for start in roots {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cur {
            for rel in &rel_candidates {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            cur = dir.parent();
        }
    }
    None
}

/// Translates `javac` stderr lines referencing generated `.java:<line>:` files using
/// nearest preceding `// @src <Component>.jui:<jui_line>` annotations.
fn translate_javac_diagnostics(stderr: &str) -> String {
    let mut cache: HashMap<String, Vec<String>> = HashMap::new();
    let mut out = String::with_capacity(stderr.len());

    for line in stderr.lines() {
        if let Some(translated) = translate_single_javac_line(line, &mut cache) {
            out.push_str(&translated);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn translate_single_javac_line(
    line: &str,
    cache: &mut HashMap<String, Vec<String>>,
) -> Option<String> {
    let java_idx = line.find(".java:")?;
    let file_path = &line[..java_idx + ".java".len()];
    let after_file = &line[java_idx + ".java:".len()..];
    let colon_after_line = after_file.find(':')?;
    let line_num: usize = after_file[..colon_after_line].trim().parse().ok()?;
    let rest = &after_file[colon_after_line + 1..];

    let lines = if let Some(cached) = cache.get(file_path) {
        cached
    } else {
        let content = fs::read_to_string(file_path).ok()?;
        let split: Vec<String> = content.lines().map(|s| s.to_string()).collect();
        cache.insert(file_path.to_string(), split);
        cache.get(file_path)?
    };

    let src_ref = find_nearest_src_comment(lines, line_num)?;
    let java_basename = Path::new(file_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(file_path);
    Some(format!("{src_ref} (generated {java_basename}:{line_num}):{rest}"))
}

fn find_nearest_src_comment(lines: &[String], java_line_1based: usize) -> Option<String> {
    if lines.is_empty() || java_line_1based == 0 {
        return None;
    }
    let idx = (java_line_1based - 1).min(lines.len() - 1);
    for i in (0..=idx).rev() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("// @src ") {
            let loc = rest.trim();
            if !loc.is_empty() {
                return Some(loc.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compile_args() {
        let args: Vec<String> = vec![
            "examples/counter",
            "--out",
            "/tmp/out",
            "--cp",
            "libs/a.jar",
            "--cp=libs/b.jar",
            "--assets",
            "static",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let parsed = parse_compile_args(&args).unwrap();
        assert_eq!(parsed.input, PathBuf::from("examples/counter"));
        assert_eq!(parsed.out_dir, PathBuf::from("/tmp/out"));
        assert_eq!(parsed.cp, vec!["libs/a.jar".to_string(), "libs/b.jar".to_string()]);
        assert_eq!(parsed.assets, Some(PathBuf::from("static")));
    }

    #[test]
    fn parses_run_args() {
        let args: Vec<String> = vec![
            "examples/counter",
            "--title",
            "Demo",
            "--width",
            "1024",
            "--height",
            "768",
            "--runtime-cp",
            "/cp",
            "--native-lib",
            "/lib/libjui_gpui.so",
            "--cp",
            "libs/a.jar",
            "--assets=public",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let parsed = parse_run_args(&args).unwrap();
        assert_eq!(parsed.target, PathBuf::from("examples/counter"));
        assert_eq!(parsed.title.as_deref(), Some("Demo"));
        assert_eq!(parsed.width, Some(1024));
        assert_eq!(parsed.height, Some(768));
        assert_eq!(parsed.runtime_cp, Some(PathBuf::from("/cp")));
        assert_eq!(parsed.native_lib, Some(PathBuf::from("/lib/libjui_gpui.so")));
        assert_eq!(parsed.cp, vec!["libs/a.jar".to_string()]);
        assert_eq!(parsed.assets, Some(PathBuf::from("public")));
    }

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!(
            "jui-cli-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn zero_config_examples_counter_compiles_without_manifest() {
        let counter = repo_root().join("examples/counter");
        assert!(
            jui_lsp::manifest::load_manifest(&counter).unwrap().is_none(),
            "examples/counter should remain zero-config"
        );
        assert!(entry_component_from_manifest(None).is_none());
        assert!(resolve_classpath(&counter, None, &[]).unwrap().is_empty());
        assert_eq!(
            resolve_assets_dir(&counter, None, None),
            counter
        );

        let out = unique_temp_dir("counter-compile");
        let compiled = compile_input_to_dir(&counter, &out).unwrap();
        assert!(compiled.iter().any(|(_, _, o)| o.component_name == "App"));
        assert!(compiled
            .iter()
            .any(|(_, _, o)| o.component_name == "TodoRow"));
        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn manifest_jar_project_builds_dev_generation() {
        let runtime_cp = repo_root().join("java/jui-runtime/build/classes");
        if !runtime_cp.is_dir() {
            // Skip if runtime classes haven't been built in this environment.
            return;
        }

        let dir = unique_temp_dir("jar-build");
        fs::create_dir_all(dir.join("libs")).unwrap();
        fs::create_dir_all(dir.join("ext-src/extlib")).unwrap();
        fs::create_dir_all(dir.join("ext-classes")).unwrap();
        fs::write(
            dir.join("ext-src/extlib/Greeter.java"),
            "package extlib;\npublic final class Greeter {\n    public static String greet() { return \"hi\"; }\n}\n",
        )
        .unwrap();

        let javac = find_jdk_tool("javac");
        let compiled_ext = Command::new(&javac)
            .arg("-d")
            .arg(dir.join("ext-classes"))
            .arg(dir.join("ext-src/extlib/Greeter.java"))
            .output()
            .unwrap();
        assert!(compiled_ext.status.success(), "javac ext lib failed");
        let jar_bin = javac.parent().unwrap().join("jar");
        let jarred = Command::new(&jar_bin)
            .arg("--create")
            .arg("--file")
            .arg(dir.join("libs/greeter.jar"))
            .arg("-C")
            .arg(dir.join("ext-classes"))
            .arg(".")
            .output()
            .unwrap();
        assert!(jarred.status.success(), "jar creation failed");

        fs::write(
            dir.join("jui.toml"),
            "[app]\nname = \"Jar App\"\nentry = \"App.jui\"\nwidth = 1024\nheight = 720\nassets = \"static\"\n\n[java]\nclasspath = [\"libs/*.jar\"]\n",
        )
        .unwrap();
        fs::write(
            dir.join("App.jui"),
            "<script>\npackage jarapp;\nimport extlib.Greeter;\nString msg = $state(Greeter.greet());\n</script>\n<div>{msg}</div>\n",
        )
        .unwrap();

        let manifest = jui_lsp::manifest::load_manifest(&dir).unwrap().unwrap();
        assert_eq!(manifest.app.name.as_deref(), Some("Jar App"));
        assert_eq!(manifest.app.width, Some(1024));
        assert_eq!(manifest.app.height, Some(720));
        let entry = entry_component_from_manifest(manifest.app.entry.as_deref());
        assert_eq!(entry.as_deref(), Some("App"));
        let project_cp = resolve_classpath(&dir, Some(&manifest), &[]).unwrap();
        assert_eq!(project_cp, vec![dir.join("libs/greeter.jar")]);
        assert_eq!(
            resolve_assets_dir(&dir, Some(&manifest), None),
            dir.join("static")
        );

        let build_root = dir.join(".jui-build/dev");
        fs::create_dir_all(&build_root).unwrap();
        let built = build_dev_generation(
            &dir,
            entry.as_deref(),
            &runtime_cp,
            &project_cp,
            &build_root,
            1,
        );
        assert!(built.is_ok(), "dev generation build failed: {built:?}");
        let (classes_dir, fqn) = built.unwrap();
        assert_eq!(fqn, "jarapp.App");
        assert!(classes_dir.join("jarapp/App.class").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn translates_javac_src_comments() {
        let tmp = env::temp_dir().join("jui_cli_src_map_test.java");
        fs::write(
            &tmp,
            "// @src App.jui:1\npublic class App {\n    // @src App.jui:18\n    void f() { unknownVar(); }\n}\n",
        )
        .unwrap();

        let stderr = format!("{}:4: error: cannot find symbol\n", tmp.display());
        let translated = translate_javac_diagnostics(&stderr);
        let _ = fs::remove_file(&tmp);

        assert!(
            translated.contains("App.jui:18 (generated jui_cli_src_map_test.java:4): error: cannot find symbol"),
            "got: {translated}"
        );
    }

    #[test]
    fn encodes_base64_correctly() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"App.jui:12: error\nline 2"), "QXBwLmp1aToxMjogZXJyb3IKbGluZSAy");
    }

    #[test]
    fn snapshot_detects_content_changes() {
        let dir = env::temp_dir().join("jui_cli_snapshot_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("model")).unwrap();
        let file = dir.join("App.jui");
        let java_file = dir.join("model/Task.java");
        fs::write(&file, "<div>v1</div>").unwrap();
        fs::write(&java_file, "public record Task(int id) {}").unwrap();

        let s1 = snapshot_project_files(&dir).unwrap();
        let s2 = snapshot_project_files(&dir).unwrap();
        assert_eq!(s1, s2);

        fs::write(&file, "<div>v2</div>").unwrap();
        let s3 = snapshot_project_files(&dir).unwrap();
        assert_ne!(s1, s3);

        fs::write(&java_file, "public record Task(int id, String title) {}").unwrap();
        let s4 = snapshot_project_files(&dir).unwrap();
        assert_ne!(s3, s4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collects_java_files_and_skips_build_dirs() {
        let dir = env::temp_dir().join("jui_cli_collect_java_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("model")).unwrap();
        fs::create_dir_all(dir.join(".jui-build/src")).unwrap();
        fs::create_dir_all(dir.join("target/classes")).unwrap();
        fs::create_dir_all(dir.join(".git/hooks")).unwrap();
        fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();

        let task_java = dir.join("model/Task.java");
        let root_java = dir.join("Helper.java");
        fs::write(&task_java, "package model; public record Task() {}").unwrap();
        fs::write(&root_java, "public class Helper {}").unwrap();
        fs::write(dir.join("App.jui"), "<div />").unwrap();
        fs::write(dir.join(".jui-build/src/App.java"), "class App {}").unwrap();
        fs::write(dir.join("target/classes/Ignored.java"), "class Ignored {}").unwrap();
        fs::write(dir.join(".git/hooks/Ignored.java"), "class Ignored {}").unwrap();
        fs::write(dir.join("node_modules/pkg/Ignored.java"), "class Ignored {}").unwrap();

        let found = collect_java_files(&dir).unwrap();
        assert_eq!(found, vec![root_java, task_java]);

        let _ = fs::remove_dir_all(&dir);
    }
}
