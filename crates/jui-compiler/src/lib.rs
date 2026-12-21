pub mod ast;
pub mod codegen;
pub mod parser;
pub mod script;
pub mod style;

pub use ast::{CompileError, CompileOutput};

use std::path::Path;

/// Compiles a `.jui` single-file component source into a standalone Java 25 class implementing
/// `dev.jui.component.Component`.
pub fn compile_component(component_name: &str, source: &str) -> Result<CompileOutput, CompileError> {
    validate_component_name(component_name)?;

    let doc = parser::parse_jui(source)?;

    let script_ir = match &doc.script {
        Some(raw) => script::parse_script(&raw.text, raw.start_line)?,
        None => ast::ScriptIr::default(),
    };

    let style_ir = style::parse_and_scope_styles(component_name, &doc.styles)?;

    let java_source = codegen::generate_java(component_name, &script_ir, &style_ir, &doc.markup)?;

    Ok(CompileOutput {
        component_name: component_name.to_string(),
        package_name: script_ir.package_name,
        java_source,
        scope_class: style_ir.scope_class,
    })
}

/// Compiles a `.jui` file from disk, deriving the Java class name from the file stem.
pub fn compile_file(path: &Path) -> Result<CompileOutput, CompileError> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| CompileError::new(format!("Invalid .jui file path: {}", path.display())))?;
    let source = std::fs::read_to_string(path).map_err(|e| {
        CompileError::new(format!("Failed to read {}: {e}", path.display()))
    })?;
    compile_component(stem, &source)
}

fn validate_component_name(name: &str) -> Result<(), CompileError> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(CompileError::new("Component name cannot be empty"));
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return Err(CompileError::new(format!(
            "Invalid Java component name `{name}`"
        )));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
        return Err(CompileError::new(format!(
            "Invalid Java component name `{name}`"
        )));
    }
    Ok(())
}
