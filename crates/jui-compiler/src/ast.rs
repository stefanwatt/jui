use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct CompileOutput {
    pub component_name: String,
    pub package_name: Option<String>,
    pub java_source: String,
    pub scope_class: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

impl CompileError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
            column: None,
        }
    }

    pub fn at(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: Some(line),
            column: Some(column),
        }
    }
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.line, self.column) {
            (Some(l), Some(c)) => write!(f, "line {}:{}: {}", l, c, self.message),
            (Some(l), None) => write!(f, "line {}: {}", l, self.message),
            _ => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for CompileError {}

// ---- Parsed .jui Document IR ----

#[derive(Debug, Clone)]
pub struct RawBlock {
    pub text: String,
    pub start_line: usize, // 1-based line in .jui file
}

#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub script: Option<RawBlock>,
    pub styles: Vec<RawBlock>,
    pub markup: Vec<MarkupNode>,
}

#[derive(Debug, Clone)]
pub enum MarkupNode {
    Element(ElementNode),
    Text {
        content: String,
        line: usize,
    },
    Interpolation {
        expr: String,
        line: usize,
    },
    IfBlock(IfBlockNode),
    EachBlock(EachBlockNode),
    AwaitBlock(AwaitBlockNode),
    KeyBlock(KeyBlockNode),
    SnippetBlock(SnippetBlockNode),
    RenderTag(RenderTagNode),
    ConstTag(ConstTagNode),
}

#[derive(Debug, Clone)]
pub struct ElementNode {
    pub tag_name: String,
    pub attributes: Vec<AttributeNode>,
    pub children: Vec<MarkupNode>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct AttributeNode {
    pub name: String,
    pub value: AttrValue,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum AttrValue {
    BoolTrue,
    Static(String),
    Expr(String),
}

#[derive(Debug, Clone)]
pub struct IfBlockNode {
    pub condition: String,
    pub line: usize,
    pub then_body: Vec<MarkupNode>,
    pub else_ifs: Vec<ElseIfBranch>,
    pub else_body: Option<Vec<MarkupNode>>,
}

#[derive(Debug, Clone)]
pub struct ElseIfBranch {
    pub condition: String,
    pub line: usize,
    pub body: Vec<MarkupNode>,
}

#[derive(Debug, Clone)]
pub struct EachBlockNode {
    pub iterable: String,
    pub binding: String,
    pub index: Option<String>,
    pub key: Option<String>,
    pub line: usize,
    pub body: Vec<MarkupNode>,
    pub else_body: Option<Vec<MarkupNode>>,
}

#[derive(Debug, Clone)]
pub struct AwaitBlockNode {
    pub future: String,
    pub line: usize,
    /// `None` when the pending branch is omitted (`{#await f then v}` / `{#await f catch e}`).
    pub pending_body: Option<Vec<MarkupNode>>,
    pub then_binding: Option<String>,
    pub then_body: Option<Vec<MarkupNode>>,
    pub catch_binding: Option<String>,
    pub catch_body: Option<Vec<MarkupNode>>,
}

#[derive(Debug, Clone)]
pub struct KeyBlockNode {
    pub expression: String,
    pub line: usize,
    pub body: Vec<MarkupNode>,
}

#[derive(Debug, Clone)]
pub struct SnippetParam {
    pub type_name: String,
    pub name: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct SnippetBlockNode {
    pub name: String,
    pub params: Vec<SnippetParam>,
    pub line: usize,
    pub body: Vec<MarkupNode>,
}

#[derive(Debug, Clone)]
pub struct RenderTagNode {
    pub callee: String,
    pub optional: bool,
    pub args: Vec<String>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct ConstTagNode {
    /// `var` or an explicit Java type.
    pub type_name: String,
    pub name: String,
    pub expr: String,
    pub line: usize,
}

// ---- Script IR ----

#[derive(Debug, Clone, Default)]
pub struct ScriptIr {
    pub package_name: Option<String>,
    pub imports: Vec<String>,
    pub states: Vec<StateField>,
    pub deriveds: Vec<DerivedField>,
    pub props: Vec<PropField>,
    pub bindables: Vec<BindableField>,
    pub effects: Vec<EffectStmt>,
    pub mount_stmts: Vec<MountStmt>,
    pub plain_fields: Vec<PlainMember>,
    pub methods: Vec<MethodDecl>,
    pub other_members: Vec<PlainMember>,
    pub method_names: HashSet<String>,
    pub prop_types: HashMap<String, String>,
}

impl ScriptIr {
    pub fn rewrite_env(&self) -> RewriteEnv {
        RewriteEnv {
            state_fields: self.states.iter().map(|s| s.name.clone()).collect(),
            derived_fields: self.deriveds.iter().map(|d| d.name.clone()).collect(),
            prop_fields: self.props.iter().map(|p| p.name.clone()).collect(),
            bindable_fields: self.bindables.iter().map(|b| b.name.clone()).collect(),
            each_vars: HashMap::new(),
            plain_renames: HashMap::new(),
            snippet_params: HashMap::new(),
            const_vars: HashMap::new(),
            snippet_vars: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StateField {
    pub name: String,
    pub java_type: String,
    pub boxed_type: String,
    pub init_expr: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct DerivedField {
    pub name: String,
    pub java_type: String,
    pub boxed_type: String,
    pub expr: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct PropField {
    pub name: String,
    pub java_type: String,
    pub boxed_type: String,
    pub default_expr: Option<String>,
    pub line: usize,
    /// True when this prop entry mirrors a `$bindable` field (for LSP prop validation/hover).
    pub bindable: bool,
}

#[derive(Debug, Clone)]
pub struct BindableField {
    pub name: String,
    pub java_type: String,
    pub boxed_type: String,
    pub default_expr: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    Effect,
    Pre,
    Root,
}

#[derive(Debug, Clone)]
pub struct EffectStmt {
    pub lambda_expr: String,
    pub line: usize,
    pub kind: EffectKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountStmtKind {
    Effect,
    Pre,
    Root,
    OnMount,
    OnDestroy,
    ContextSet,
}

#[derive(Debug, Clone)]
pub struct MountStmt {
    /// Raw Java call expression (without the trailing semicolon).
    pub source: String,
    pub line: usize,
    pub kind: MountStmtKind,
}

#[derive(Debug, Clone)]
pub struct MethodDecl {
    pub name: String,
    pub source: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct PlainMember {
    pub source: String,
    pub line: usize,
}

#[derive(Debug, Clone, Default)]
pub struct RewriteEnv {
    pub state_fields: HashSet<String>,
    pub derived_fields: HashSet<String>,
    pub prop_fields: HashSet<String>,
    pub bindable_fields: HashSet<String>,
    /// Active {#each} variables: jui_name -> generated Java Supplier variable name
    pub each_vars: HashMap<String, String>,
    /// Temporary plain-value renames (used for {#each} key lambdas where binding is plain T)
    pub plain_renames: HashMap<String, String>,
    /// Active snippet parameters: jui_name -> generated Java Supplier variable name (`__snip_x`)
    pub snippet_params: HashMap<String, String>,
    /// Active {@const} declarations: jui_name -> generated Java signal variable name (`__const_x`)
    pub const_vars: HashMap<String, String>,
    /// Declared snippets in template scope: snippet name -> generated Java snippet variable name
    pub snippet_vars: HashMap<String, String>,
}

impl RewriteEnv {
    pub fn clear_template_binding(&mut self, name: &str) {
        self.each_vars.remove(name);
        self.snippet_vars.remove(name);
        self.snippet_params.remove(name);
        self.const_vars.remove(name);
        self.plain_renames.remove(name);
    }

    pub fn bind_plain_var(&mut self, name: String, var: String) {
        self.clear_template_binding(&name);
        self.plain_renames.insert(name, var);
    }

    pub fn bind_each_var(&mut self, name: String, var: String) {
        self.clear_template_binding(&name);
        self.each_vars.insert(name, var);
    }

    pub fn bind_snippet_var(&mut self, name: String, var: String) {
        self.clear_template_binding(&name);
        self.snippet_vars.insert(name, var);
    }

    pub fn bind_snippet_param(&mut self, name: String, var: String) {
        self.clear_template_binding(&name);
        self.snippet_params.insert(name, var);
    }

    pub fn bind_const_var(&mut self, name: String, var: String) {
        self.clear_template_binding(&name);
        self.const_vars.insert(name, var);
    }

    pub fn has_template_binding(&self, name: &str) -> bool {
        self.each_vars.contains_key(name)
            || self.snippet_vars.contains_key(name)
            || self.snippet_params.contains_key(name)
            || self.const_vars.contains_key(name)
            || self.plain_renames.contains_key(name)
    }

    pub fn template_supplier_var(&self, name: &str) -> Option<&str> {
        self.each_vars
            .get(name)
            .or_else(|| self.snippet_params.get(name))
            .or_else(|| self.const_vars.get(name))
            .map(String::as_str)
    }
}

// ---- Style IR ----

#[derive(Debug, Clone)]
pub struct StyleIr {
    pub scope_class: Option<String>,
    pub rules: Vec<CssRule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssRule {
    pub selector: String,
    pub declarations: String,
}
