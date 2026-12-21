use std::collections::HashSet;

use crate::ast::{
    AttrValue, AwaitBlockNode, CompileError, ConstTagNode, EachBlockNode, ElementNode,
    IfBlockNode, KeyBlockNode, MarkupNode, RenderTagNode, RewriteEnv, ScriptIr, SnippetBlockNode,
    StyleIr,
};
use crate::script::{box_java_type, is_lambda_or_method_ref, rewrite_expression, rewrite_method};

const RUNTIME_IMPORTS: &[&str] = &[
    "import dev.jui.component.Component;",
    "import dev.jui.component.Lifecycle;",
    "import dev.jui.component.MountHandle;",
    "import dev.jui.component.Slot;",
    "import dev.jui.component.Snippet0;",
    "import dev.jui.component.Snippet1;",
    "import dev.jui.component.Snippet2;",
    "import dev.jui.component.Snippet3;",
    "import dev.jui.component.Snippet4;",
    "import static dev.jui.component.Lifecycle.onDestroy;",
    "import static dev.jui.component.Lifecycle.onMount;",
    "import dev.jui.context.Context;",
    "import dev.jui.context.ContextKey;",
    "import dev.jui.dom.AnchorNode;",
    "import dev.jui.dom.Dom;",
    "import dev.jui.dom.Element;",
    "import dev.jui.dom.InputEvent;",
    "import dev.jui.dom.KeyEvent;",
    "import dev.jui.dom.Node;",
    "import dev.jui.dom.TextNode;",
    "import dev.jui.signal.Binding;",
    "import dev.jui.signal.Derived;",
    "import dev.jui.signal.ErrorHandler;",
    "import dev.jui.signal.Owner;",
    "import dev.jui.signal.ReactiveList;",
    "import dev.jui.signal.ReactiveMap;",
    "import dev.jui.signal.ReactiveSet;",
    "import dev.jui.signal.Resource;",
    "import dev.jui.signal.Signal;",
    "import dev.jui.signal.State;",
    "import java.util.Objects;",
    "import java.util.function.Supplier;",
];

pub fn generate_java(
    component_name: &str,
    script: &ScriptIr,
    style: &StyleIr,
    markup: &[MarkupNode],
) -> Result<String, CompileError> {
    let mut gen = CodeGenerator {
        component_name: component_name.to_string(),
        src_file: format!("{component_name}.jui"),
        script,
        style,
        out: String::with_capacity(4096),
        indent: 0,
        next_id: 1,
        used_lambda_params: HashSet::new(),
        needs_join_classes: false,
        needs_join_style: false,
    };
    gen.emit_file(markup)?;
    Ok(gen.out)
}

struct CodeGenerator<'a> {
    component_name: String,
    src_file: String,
    script: &'a ScriptIr,
    style: &'a StyleIr,
    out: String,
    indent: usize,
    next_id: usize,
    used_lambda_params: HashSet<String>,
    needs_join_classes: bool,
    needs_join_style: bool,
}

impl<'a> CodeGenerator<'a> {
    fn next_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn alloc_name(&mut self, base: &str) -> String {
        if self.used_lambda_params.insert(base.to_string()) {
            base.to_string()
        } else {
            let id = self.next_id();
            let unique = format!("{base}_{id}");
            self.used_lambda_params.insert(unique.clone());
            unique
        }
    }

    fn alloc_each_param(&mut self, name: &str) -> String {
        let base = format!("__each_{name}");
        if !self.used_lambda_params.contains(&base) {
            self.used_lambda_params.insert(base.clone());
            base
        } else {
            let id = self.next_id();
            let unique = format!("__each_{name}_{id}");
            self.used_lambda_params.insert(unique.clone());
            unique
        }
    }

    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn blank(&mut self) {
        self.out.push('\n');
    }

    fn src_comment(&mut self, line: usize) {
        let file = self.src_file.clone();
        self.line(&format!("// @src {file}:{line}"));
    }

    fn emit_file(&mut self, markup: &[MarkupNode]) -> Result<(), CompileError> {
        if let Some(pkg) = &self.script.package_name {
            self.line(&format!("package {pkg};"));
            self.blank();
        }

        let mut emitted_imports = HashSet::new();
        for imp in RUNTIME_IMPORTS {
            self.line(imp);
            emitted_imports.insert((*imp).to_string());
        }
        for imp in &self.script.imports {
            let trimmed = imp.trim();
            if !trimmed.is_empty() && emitted_imports.insert(trimmed.to_string()) {
                self.line(trimmed);
            }
        }
        self.blank();

        self.src_comment(1);
        let class_name = self.component_name.clone();
        self.line(&format!("public class {class_name} implements Component {{"));
        self.indent += 1;

        // Style registration
        if !self.style.rules.is_empty() {
            self.emit_style_registration();
            self.blank();
        }

        // Static Props builder
        self.emit_props_builder();
        self.blank();

        // Component fields
        let has_children_prop = self.has_explicit_children_prop();
        if !has_children_prop {
            self.line("private final Slot __children;");
        }
        for prop in &self.script.props {
            self.src_comment(prop.line);
            self.line(&format!(
                "private final Supplier<{}> {};",
                prop.boxed_type, prop.name
            ));
        }
        for bindable in &self.script.bindables {
            self.src_comment(bindable.line);
            self.line(&format!(
                "private final Binding<{}> {};",
                bindable.boxed_type, bindable.name
            ));
        }
        for state in &self.script.states {
            self.src_comment(state.line);
            self.line(&format!(
                "private final State<{}> {};",
                state.boxed_type, state.name
            ));
        }
        for derived in &self.script.deriveds {
            self.src_comment(derived.line);
            self.line(&format!(
                "private final Derived<{}> {};",
                derived.boxed_type, derived.name
            ));
        }
        for plain in &self.script.plain_fields {
            self.src_comment(plain.line);
            for l in plain.source.lines() {
                self.line(l.trim());
            }
        }
        self.blank();

        // Constructors
        let mut env = self.script.rewrite_env();
        self.emit_constructors(&env)?;
        self.blank();

        // User methods
        for method in &self.script.methods {
            self.src_comment(method.line);
            let rewritten = rewrite_method(&method.source, &env)?;
            self.emit_indented_block(&rewritten);
            self.blank();
        }

        // Other top-level members (nested records/classes/etc.)
        for member in &self.script.other_members {
            self.src_comment(member.line);
            self.emit_indented_block(&member.source);
            self.blank();
        }

        // mount(Element __parent, Node __anchor)
        self.line("@Override");
        self.line("public void mount(Element __parent, Node __anchor) {");
        self.indent += 1;
        self.line("Owner __owner = Signal.createChildOwner();");
        self.line("__owner.runWith(() -> {");
        self.indent += 1;

        if !self.style.rules.is_empty() {
            self.line("__registerStyles();");
        }

        for stmt in &self.script.mount_stmts {
            self.src_comment(stmt.line);
            let rewritten = rewrite_expression(&stmt.source, &env)?;
            self.emit_indented_block(&format!("{rewritten};"));
        }

        // Bind implicit `children` slot so `{@render children?.()}` works without declaring a `$prop`.
        if !self.has_explicit_children_prop()
            && !env.state_fields.contains("children")
            && !env.derived_fields.contains("children")
            && !env.prop_fields.contains("children")
        {
            env.bind_snippet_var("children".to_string(), "this.__children".to_string());
        }

        // Hoist top-level snippet declarations so they are visible anywhere in the template
        // scope (including component props like `<List row={row} />` declared before the snippet).
        for node in markup {
            if let MarkupNode::SnippetBlock(snippet) = node {
                let var = self.emit_snippet_declaration(snippet, "__parent", Some("__anchor"), &env)?;
                env.bind_snippet_var(snippet.name.clone(), var);
            }
        }
        for node in markup {
            if matches!(node, MarkupNode::SnippetBlock(_)) {
                continue;
            }
            self.emit_markup_node(node, "__parent", Some("__anchor"), &mut env)?;
        }

        self.indent -= 1;
        self.line("});");
        self.indent -= 1;
        self.line("}");

        self.emit_runtime_helpers();

        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    fn emit_runtime_helpers(&mut self) {
        if self.needs_join_classes {
            self.blank();
            self.line("private static String __juiJoinClasses(Object... parts) {");
            self.indent += 1;
            self.line("java.util.LinkedHashSet<String> out = new java.util.LinkedHashSet<>();");
            self.line("for (Object part : parts) {");
            self.indent += 1;
            self.line("if (part == null) continue;");
            self.line("String text = String.valueOf(part).trim();");
            self.line("if (text.isEmpty()) continue;");
            self.line("for (String token : text.split(\"\\\\s+\")) {");
            self.indent += 1;
            self.line("if (!token.isEmpty()) out.add(token);");
            self.indent -= 1;
            self.line("}");
            self.indent -= 1;
            self.line("}");
            self.line("return String.join(\" \", out);");
            self.indent -= 1;
            self.line("}");
        }
        if self.needs_join_style {
            self.blank();
            self.line("private static String __juiStyle(Object base, Object... pairs) {");
            self.indent += 1;
            self.line("StringBuilder sb = new StringBuilder();");
            self.line("if (base != null) {");
            self.indent += 1;
            self.line("String b = String.valueOf(base).trim();");
            self.line("while (b.endsWith(\";\")) b = b.substring(0, b.length() - 1).trim();");
            self.line("if (!b.isEmpty()) sb.append(b);");
            self.indent -= 1;
            self.line("}");
            self.line("for (int i = 0; i + 1 < pairs.length; i += 2) {");
            self.indent += 1;
            self.line("Object value = pairs[i + 1];");
            self.line("if (value == null) continue;");
            self.line("String s = String.valueOf(value);");
            self.line("if (s.isEmpty()) continue;");
            self.line("if (sb.length() > 0) sb.append(\"; \");");
            self.line("sb.append(pairs[i]).append(\": \").append(s);");
            self.indent -= 1;
            self.line("}");
            self.line("return sb.toString();");
            self.indent -= 1;
            self.line("}");
        }
    }

    fn emit_style_registration(&mut self) {
        self.line("private static boolean __stylesRegistered = false;");
        self.blank();
        self.line("private static void __registerStyles() {");
        self.indent += 1;
        self.line("if (__stylesRegistered) return;");
        self.line("__stylesRegistered = true;");
        for rule in &self.style.rules {
            self.line(&format!(
                "Dom.registerCssRule(\"{}\", \"{}\");",
                escape_java_string(&rule.selector),
                escape_java_string(&rule.declarations)
            ));
        }
        self.indent -= 1;
        self.line("}");
    }

    fn has_explicit_children_prop(&self) -> bool {
        self.script.props.iter().any(|p| p.name == "children")
            || self.script.bindables.iter().any(|b| b.name == "children")
    }

    fn emit_props_builder(&mut self) {
        let has_children_prop = self.has_explicit_children_prop();
        self.line("public static class Props {");
        self.indent += 1;

        for prop in &self.script.props {
            self.line(&format!(
                "private Supplier<{}> {};",
                prop.boxed_type, prop.name
            ));
        }
        for bindable in &self.script.bindables {
            self.line(&format!(
                "private Binding<{}> {};",
                bindable.boxed_type, bindable.name
            ));
            self.line(&format!(
                "private Supplier<{}> {}__ro;",
                bindable.boxed_type, bindable.name
            ));
        }
        if !has_children_prop {
            self.line("private Slot children;");
        }

        for prop in &self.script.props {
            self.blank();
            self.line(&format!(
                "public Props {}(Supplier<{}> supplier) {{",
                prop.name, prop.boxed_type
            ));
            self.indent += 1;
            self.line(&format!("this.{} = supplier;", prop.name));
            self.line("return this;");
            self.indent -= 1;
            self.line("}");

            // Avoid erasure collision if a prop's own type is Supplier<...>
            if !is_supplier_type(&prop.boxed_type) {
                self.blank();
                self.line(&format!(
                    "public Props {}({} value) {{",
                    prop.name, prop.boxed_type
                ));
                self.indent += 1;
                self.line(&format!("this.{} = () -> value;", prop.name));
                self.line("return this;");
                self.indent -= 1;
                self.line("}");
            }
        }

        for bindable in &self.script.bindables {
            self.blank();
            self.line(&format!(
                "public Props {}(Binding<{}> binding) {{",
                bindable.name, bindable.boxed_type
            ));
            self.indent += 1;
            self.line(&format!("this.{} = binding;", bindable.name));
            self.line(&format!("this.{}__ro = null;", bindable.name));
            self.line("return this;");
            self.indent -= 1;
            self.line("}");

            self.blank();
            self.line(&format!(
                "public Props {}(Supplier<{}> supplier) {{",
                bindable.name, bindable.boxed_type
            ));
            self.indent += 1;
            self.line(&format!("this.{} = null;", bindable.name));
            self.line(&format!("this.{}__ro = supplier;", bindable.name));
            self.line("return this;");
            self.indent -= 1;
            self.line("}");

            if !is_supplier_type(&bindable.boxed_type)
                && !is_binding_type(&bindable.boxed_type)
            {
                self.blank();
                self.line(&format!(
                    "public Props {}({} value) {{",
                    bindable.name, bindable.boxed_type
                ));
                self.indent += 1;
                self.line(&format!("this.{} = null;", bindable.name));
                self.line(&format!("this.{}__ro = () -> value;", bindable.name));
                self.line("return this;");
                self.indent -= 1;
                self.line("}");
            }
        }

        if !has_children_prop {
            self.blank();
            self.line("public Props children(Slot children) {");
            self.indent += 1;
            self.line("this.children = children;");
            self.line("return this;");
            self.indent -= 1;
            self.line("}");
        }

        self.indent -= 1;
        self.line("}");
    }

    fn emit_constructors(&mut self, env: &RewriteEnv) -> Result<(), CompileError> {
        let class_name = self.component_name.clone();
        self.line(&format!("public {class_name}() {{"));
        self.indent += 1;
        self.line("this(new Props());");
        self.indent -= 1;
        self.line("}");
        self.blank();

        self.line(&format!("public {class_name}(Props props) {{"));
        self.indent += 1;
        self.line("Props __props = props != null ? props : new Props();");
        if !self.has_explicit_children_prop() {
            self.line("this.__children = __props.children;");
        }

        // 1. Initialize props
        for prop in &self.script.props {
            self.src_comment(prop.line);
            if let Some(default_expr) = &prop.default_expr {
                let rewritten = rewrite_expression(default_expr, env)?;
                self.line(&format!("if (__props.{} != null) {{", prop.name));
                self.indent += 1;
                self.line(&format!("this.{} = __props.{};", prop.name, prop.name));
                self.indent -= 1;
                self.line("} else {");
                self.indent += 1;
                self.line(&format!(
                    "this.{} = () -> {{ return {rewritten}; }};",
                    prop.name
                ));
                self.indent -= 1;
                self.line("}");
            } else {
                self.line(&format!(
                    "this.{} = Objects.requireNonNull(__props.{}, \"Missing required prop: {}\");",
                    prop.name, prop.name, prop.name
                ));
            }
        }

        // 1b. Initialize bindable props
        for bindable in &self.script.bindables {
            self.src_comment(bindable.line);
            let fallback_expr = if let Some(default_expr) = &bindable.default_expr {
                rewrite_expression(default_expr, env)?
            } else {
                "null".to_string()
            };
            self.line(&format!("if (__props.{} != null) {{", bindable.name));
            self.indent += 1;
            self.line(&format!("this.{} = __props.{};", bindable.name, bindable.name));
            self.indent -= 1;
            self.line(&format!("}} else if (__props.{}__ro != null) {{", bindable.name));
            self.indent += 1;
            self.line(&format!(
                "this.{} = Binding.<{}>fromReadOnly(__props.{}__ro, () -> ({fallback_expr}));",
                bindable.name, bindable.boxed_type, bindable.name
            ));
            self.indent -= 1;
            self.line("} else {");
            self.indent += 1;
            self.line(&format!(
                "this.{} = Binding.<{}>local({fallback_expr});",
                bindable.name, bindable.boxed_type
            ));
            self.indent -= 1;
            self.line("}");
        }

        // 2. Initialize states
        for state in &self.script.states {
            self.src_comment(state.line);
            let rewritten = rewrite_expression(&state.init_expr, env)?;
            self.line(&format!(
                "this.{} = Signal.<{}>state({rewritten});",
                state.name, state.boxed_type
            ));
        }

        // 3. Initialize deriveds
        for derived in &self.script.deriveds {
            self.src_comment(derived.line);
            let rewritten = rewrite_expression(&derived.expr, env)?;
            self.line(&format!(
                "this.{} = Signal.<{}>derived(() -> ({rewritten}));",
                derived.name, derived.boxed_type
            ));
        }

        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    fn emit_markup_list(
        &mut self,
        nodes: &[MarkupNode],
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        for node in nodes {
            self.emit_markup_node(node, parent, anchor, env)?;
        }
        Ok(())
    }

    fn emit_attach(&mut self, parent: &str, child_var: &str, anchor: Option<&str>) {
        match anchor {
            Some(a) => self.line(&format!("{parent}.insertBefore({child_var}, {a});")),
            None => self.line(&format!("{parent}.appendChild({child_var});")),
        }
    }

    fn emit_markup_node(
        &mut self,
        node: &MarkupNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        match node {
            MarkupNode::Text { content, line } => {
                self.src_comment(*line);
                let id = self.next_id();
                let var = format!("__txt_{id}");
                self.line(&format!(
                    "TextNode {var} = Dom.createText(\"{}\");",
                    escape_java_string(content)
                ));
                self.emit_attach(parent, &var, anchor);
            }
            MarkupNode::Interpolation { expr, line } => {
                self.src_comment(*line);
                let id = self.next_id();
                let var = format!("__txt_{id}");
                let rewritten = rewrite_expression(expr, env)?;
                self.line(&format!("TextNode {var} = Dom.createText(\"\");"));
                self.emit_attach(parent, &var, anchor);
                self.line(&format!(
                    "Signal.renderEffect(() -> {var}.setText(String.valueOf({rewritten})));"
                ));
            }
            MarkupNode::Element(el) => {
                if el.tag_name == "jui:boundary" {
                    self.emit_boundary(el, parent, anchor, env)?;
                } else if el.tag_name == "slot" {
                    self.emit_slot(el, parent, anchor, env)?;
                } else if is_component_tag(&el.tag_name) {
                    self.emit_component_element(el, parent, anchor, env)?;
                } else {
                    self.emit_html_element(el, parent, anchor, env)?;
                }
            }
            MarkupNode::IfBlock(if_node) => {
                self.emit_if_block(if_node, parent, anchor, env)?;
            }
            MarkupNode::EachBlock(each_node) => {
                self.emit_each_block(each_node, parent, anchor, env)?;
            }
            MarkupNode::AwaitBlock(await_node) => {
                self.emit_await_block(await_node, parent, anchor, env)?;
            }
            MarkupNode::KeyBlock(key_node) => {
                self.emit_key_block(key_node, parent, anchor, env)?;
            }
            MarkupNode::SnippetBlock(snippet) => {
                let var = self.emit_snippet_declaration(snippet, parent, anchor, env)?;
                env.snippet_vars.insert(snippet.name.clone(), var);
            }
            MarkupNode::RenderTag(render) => {
                self.emit_render_tag(render, parent, anchor, env)?;
            }
            MarkupNode::ConstTag(const_tag) => {
                self.emit_const_tag(const_tag, env)?;
            }
        }
        Ok(())
    }

    fn emit_snippet_declaration(
        &mut self,
        snippet: &SnippetBlockNode,
        _parent: &str,
        _anchor: Option<&str>,
        env: &RewriteEnv,
    ) -> Result<String, CompileError> {
        if snippet.params.len() > 4 {
            return Err(CompileError::at(
                snippet.line,
                1,
                format!(
                    "Snippet `{}` has {} parameters; JUI supports up to 4 snippet parameters",
                    snippet.name,
                    snippet.params.len()
                ),
            ));
        }
        self.src_comment(snippet.line);
        let id = self.next_id();
        let var = self.alloc_name(&format!("__snippet_{}", snippet.name));
        let p_var = self.alloc_name(&format!("__sp_{id}"));
        let a_var = self.alloc_name(&format!("__sa_{id}"));
        let mut supplier_vars = Vec::with_capacity(snippet.params.len());
        for param in &snippet.params {
            supplier_vars.push(self.alloc_name(&format!("__snip_{}", param.name)));
        }

        let snippet_type = if snippet.params.is_empty() {
            "Snippet0".to_string()
        } else {
            let boxed_args: Vec<String> = snippet
                .params
                .iter()
                .map(|p| box_java_type(&p.type_name))
                .collect();
            format!("Snippet{}<{}>", snippet.params.len(), boxed_args.join(", "))
        };

        let mut lambda_params = format!("{p_var}, {a_var}");
        for sup in &supplier_vars {
            lambda_params.push_str(", ");
            lambda_params.push_str(sup);
        }

        self.line(&format!(
            "{snippet_type} {var} = ({lambda_params}) -> {{"
        ));
        self.indent += 1;
        let mut body_env = env.clone();
        for (param, sup) in snippet.params.iter().zip(supplier_vars.iter()) {
            body_env.bind_snippet_param(param.name.clone(), sup.clone());
        }
        let body_res = self.emit_markup_list(&snippet.body, &p_var, Some(&a_var), &mut body_env);
        body_res?;
        self.indent -= 1;
        self.line("};");
        Ok(var)
    }

    fn emit_render_tag(
        &mut self,
        render: &RenderTagNode,
        parent: &str,
        anchor: Option<&str>,
        env: &RewriteEnv,
    ) -> Result<(), CompileError> {
        if render.args.len() > 4 {
            return Err(CompileError::at(
                render.line,
                1,
                format!(
                    "{{@render}} call has {} arguments; JUI supports up to 4 snippet arguments",
                    render.args.len()
                ),
            ));
        }
        self.src_comment(render.line);
        let id = self.next_id();
        let anchor_var = format!("__anchor_{id}");
        self.line(&format!("AnchorNode {anchor_var} = Dom.createAnchor();"));
        self.emit_attach(parent, &anchor_var, anchor);

        let callee_expr = rewrite_expression(&render.callee, env)?;
        let mut rewritten_args = Vec::with_capacity(render.args.len());
        for arg in &render.args {
            rewritten_args.push(rewrite_expression(arg, env)?);
        }

        let snip_var = format!("__snip_obj_{id}");
        let p_var = self.alloc_name(&format!("__rp_{id}"));
        let a_var = self.alloc_name(&format!("__ra_{id}"));
        let mount_call = if rewritten_args.is_empty() {
            format!("{snip_var}.mount({p_var}, {a_var})")
        } else {
            let thunks: Vec<String> = rewritten_args
                .iter()
                .map(|arg| format!("() -> ({arg})"))
                .collect();
            format!("{snip_var}.mount({p_var}, {a_var}, {})", thunks.join(", "))
        };

        self.line("Dom.mountRender(");
        self.indent += 1;
        self.line(&format!("{parent},"));
        self.line(&format!("{anchor_var},"));
        self.line(&format!("() -> ({callee_expr}),"));
        self.line(&format!("{},", if render.optional { "true" } else { "false" }));
        self.line(&format!(
            "({snip_var}, {p_var}, {a_var}) -> {mount_call}"
        ));
        self.indent -= 1;
        self.line(");");
        Ok(())
    }

    fn emit_const_tag(
        &mut self,
        const_tag: &ConstTagNode,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(const_tag.line);
        let expr = rewrite_expression(&const_tag.expr, env)?;
        let var = self.alloc_name(&format!("__const_{}", const_tag.name));
        let type_name = const_tag.type_name.trim();
        if type_name == "var" {
            self.line(&format!("var {var} = Signal.derived(() -> ({expr}));"));
        } else if type_name.is_empty() {
            return Err(CompileError::at(
                const_tag.line,
                1,
                "{@const} tag missing type or `var`",
            ));
        } else {
            let boxed = box_java_type(type_name);
            self.line(&format!(
                "Derived<{boxed}> {var} = Signal.derived(() -> ({expr}));"
            ));
        }
        env.bind_const_var(const_tag.name.clone(), var);
        Ok(())
    }

    fn emit_slot(
        &mut self,
        el: &ElementNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(el.line);
        let anchor_arg = anchor.unwrap_or("null");
        if self.has_explicit_children_prop() {
            let slot_var = format!("__slot_{}", self.next_id());
            self.line(&format!("Slot {slot_var} = this.children.get();"));
            self.line(&format!("if ({slot_var} != null) {{"));
            self.indent += 1;
            self.line(&format!("{slot_var}.mount({parent}, {anchor_arg});"));
            self.indent -= 1;
        } else {
            self.line("if (this.__children != null) {");
            self.indent += 1;
            self.line(&format!("this.__children.mount({parent}, {anchor_arg});"));
            self.indent -= 1;
        }
        if el.children.is_empty() {
            self.line("}");
        } else {
            self.line("} else {");
            self.indent += 1;
            let mut fallback_env = env.clone();
            self.emit_markup_list(&el.children, parent, anchor, &mut fallback_env)?;
            self.indent -= 1;
            self.line("}");
        }
        Ok(())
    }

    fn emit_html_element(
        &mut self,
        el: &ElementNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(el.line);
        let id = self.next_id();
        let var = format!("__el_{id}");
        self.line(&format!(
            "Element {var} = Dom.createElement(\"{}\");",
            escape_java_string(&el.tag_name)
        ));

        let scope_class = self.style.scope_class.clone();

        let mut base_class: Option<&crate::ast::AttributeNode> = None;
        let mut class_directives: Vec<(&crate::ast::AttributeNode, String)> = Vec::new();
        let mut base_style: Option<&crate::ast::AttributeNode> = None;
        let mut style_directives: Vec<(&crate::ast::AttributeNode, String)> = Vec::new();
        let mut other_attrs: Vec<&crate::ast::AttributeNode> = Vec::new();
        let mut bind_value: Option<(&crate::ast::AttributeNode, String)> = None;
        let mut bind_checked: Option<(&crate::ast::AttributeNode, String)> = None;
        let mut bind_this: Option<(&crate::ast::AttributeNode, String)> = None;

        for attr in &el.attributes {
            let lower_name = attr.name.to_ascii_lowercase();
            if let Some(directive) = attr.name.strip_prefix("bind:") {
                match directive {
                    "value" => {
                        let target = self.bind_directive_target(attr, "value")?;
                        bind_value = Some((attr, target));
                        continue;
                    }
                    "checked" => {
                        let target = self.bind_directive_target(attr, "checked")?;
                        bind_checked = Some((attr, target));
                        continue;
                    }
                    "this" => {
                        let target = match &attr.value {
                            AttrValue::Expr(expr) => expr.trim().to_string(),
                            AttrValue::Static(_) | AttrValue::BoolTrue => {
                                return Err(CompileError::at(
                                    attr.line,
                                    1,
                                    "`bind:this` expects a target expression `{...}`",
                                ));
                            }
                        };
                        bind_this = Some((attr, target));
                        continue;
                    }
                    other => {
                        return Err(CompileError::at(
                            attr.line,
                            1,
                            format!("Unknown bind directive `bind:{other}`"),
                        ));
                    }
                }
            }
            if lower_name == "class" {
                if base_class.is_none() {
                    base_class = Some(attr);
                }
                continue;
            }
            if let Some(name) = attr.name.strip_prefix("class:") {
                if !name.is_empty() {
                    class_directives.push((attr, name.to_string()));
                    continue;
                }
            }
            if lower_name == "style" {
                if base_style.is_none() {
                    base_style = Some(attr);
                }
                continue;
            }
            if let Some(prop) = attr.name.strip_prefix("style:") {
                if !prop.is_empty() {
                    style_directives.push((attr, prop.to_string()));
                    continue;
                }
            }
            other_attrs.push(attr);
        }

        let bound_event_lower: Option<&str> = if bind_value.is_some() {
            Some(if el.tag_name.eq_ignore_ascii_case("select") {
                "onchange"
            } else {
                "oninput"
            })
        } else if bind_checked.is_some() {
            Some("onchange")
        } else {
            None
        };
        let mut user_bound_event_attr: Option<&crate::ast::AttributeNode> = None;

        // ---- Class binding + `class:` directives + scope class ----
        if class_directives.is_empty() {
            if let Some(class_attr) = base_class {
                match &class_attr.value {
                    AttrValue::Static(val) => {
                        let combined = match &scope_class {
                            Some(sc) if !val.trim().is_empty() => format!("{} {sc}", val.trim()),
                            Some(sc) => sc.clone(),
                            None => val.clone(),
                        };
                        self.line(&format!(
                            "{var}.setClass(\"{}\");",
                            escape_java_string(&combined)
                        ));
                    }
                    AttrValue::BoolTrue => {
                        if let Some(sc) = &scope_class {
                            self.line(&format!("{var}.setClass(\"{}\");", escape_java_string(sc)));
                        }
                    }
                    AttrValue::Expr(expr) => {
                        let rewritten = rewrite_expression(expr, env)?;
                        match &scope_class {
                            Some(sc) => {
                                self.line(&format!(
                                    "Signal.renderEffect(() -> {var}.setClass(String.valueOf({rewritten}) + \" {}\"));",
                                    escape_java_string(sc)
                                ));
                            }
                            None => {
                                self.line(&format!(
                                    "Signal.renderEffect(() -> {var}.setClass(String.valueOf({rewritten})));"
                                ));
                            }
                        }
                    }
                }
            } else if let Some(sc) = &scope_class {
                self.line(&format!("{var}.setClass(\"{}\");", escape_java_string(sc)));
            }
        } else {
            self.needs_join_classes = true;
            let mut args: Vec<String> = Vec::new();
            match base_class.map(|a| &a.value) {
                None => args.push("null".to_string()),
                Some(AttrValue::Static(val)) => {
                    args.push(format!("\"{}\"", escape_java_string(val)));
                }
                Some(AttrValue::BoolTrue) => args.push("null".to_string()),
                Some(AttrValue::Expr(expr)) => {
                    args.push(rewrite_expression(expr, env)?);
                }
            }
            match &scope_class {
                Some(sc) => args.push(format!("\"{}\"", escape_java_string(sc))),
                None => args.push("null".to_string()),
            }
            for (attr, name) in &class_directives {
                let cond = match &attr.value {
                    AttrValue::Expr(expr) => rewrite_expression(expr, env)?,
                    AttrValue::BoolTrue => rewrite_expression(name, env)?,
                    AttrValue::Static(_) => {
                        return Err(CompileError::at(
                            attr.line,
                            1,
                            format!("`class:{name}` expects an expression `{{...}}` or shorthand identifier"),
                        ));
                    }
                };
                args.push(format!(
                    "({cond}) ? \"{}\" : null",
                    escape_java_string(name)
                ));
            }
            self.line(&format!(
                "Signal.renderEffect(() -> {var}.setClass(__juiJoinClasses({})));",
                args.join(", ")
            ));
        }

        // ---- Style binding + `style:` directives ----
        if style_directives.is_empty() {
            if let Some(style_attr) = base_style {
                match &style_attr.value {
                    AttrValue::BoolTrue => {
                        self.line(&format!(
                            "{var}.setAttr(\"style\", \"true\");"
                        ));
                    }
                    AttrValue::Static(val) => {
                        self.line(&format!(
                            "{var}.setAttr(\"style\", \"{}\");",
                            escape_java_string(val)
                        ));
                    }
                    AttrValue::Expr(expr) => {
                        let rewritten = rewrite_expression(expr, env)?;
                        self.line(&format!(
                            "Signal.renderEffect(() -> {var}.setAttr(\"style\", String.valueOf({rewritten})));"
                        ));
                    }
                }
            }
        } else {
            self.needs_join_style = true;
            let mut args: Vec<String> = Vec::new();
            match base_style.map(|a| &a.value) {
                None => args.push("null".to_string()),
                Some(AttrValue::Static(val)) => {
                    args.push(format!("\"{}\"", escape_java_string(val)));
                }
                Some(AttrValue::BoolTrue) => args.push("null".to_string()),
                Some(AttrValue::Expr(expr)) => {
                    args.push(rewrite_expression(expr, env)?);
                }
            }
            for (attr, prop) in &style_directives {
                let val = match &attr.value {
                    AttrValue::Expr(expr) => rewrite_expression(expr, env)?,
                    AttrValue::BoolTrue => rewrite_expression(prop, env)?,
                    AttrValue::Static(val) => format!("\"{}\"", escape_java_string(val)),
                };
                args.push(format!("\"{}\"", escape_java_string(prop)));
                args.push(format!("({val})"));
            }
            self.line("Signal.renderEffect(() -> {");
            self.indent += 1;
            self.line(&format!(
                "String __style_{id} = __juiStyle({});",
                args.join(", ")
            ));
            self.line(&format!("if (__style_{id}.isEmpty()) {{"));
            self.indent += 1;
            self.line(&format!("{var}.removeAttr(\"style\");"));
            self.indent -= 1;
            self.line("} else {");
            self.indent += 1;
            self.line(&format!("{var}.setAttr(\"style\", __style_{id});"));
            self.indent -= 1;
            self.line("}");
            self.indent -= 1;
            self.line("});");
        }

        for attr in other_attrs {
            let lower_name = attr.name.to_ascii_lowercase();
            if bound_event_lower == Some(lower_name.as_str()) {
                if user_bound_event_attr.is_none() {
                    user_bound_event_attr = Some(attr);
                }
                continue;
            }

            if lower_name == "onclick" {
                self.emit_runnable_handler(&var, "onClick", "onclick", &attr.value, env)?;
                continue;
            }
            if lower_name == "onfocus" {
                self.emit_runnable_handler(&var, "onFocus", "onfocus", &attr.value, env)?;
                continue;
            }
            if lower_name == "onblur" {
                self.emit_runnable_handler(&var, "onBlur", "onblur", &attr.value, env)?;
                continue;
            }
            if lower_name == "oninput" {
                self.emit_consumer_handler(&var, "onInput", &attr.value, env)?;
                continue;
            }
            if lower_name == "onkeydown" {
                self.emit_consumer_handler(&var, "onKeyDown", &attr.value, env)?;
                continue;
            }
            if lower_name == "onkeyup" {
                self.emit_consumer_handler(&var, "onKeyUp", &attr.value, env)?;
                continue;
            }
            if lower_name == "onchange" {
                self.emit_consumer_handler(&var, "onChange", &attr.value, env)?;
                continue;
            }
            if lower_name == "onmouseenter" {
                self.emit_runnable_handler(&var, "onMouseEnter", "onmouseenter", &attr.value, env)?;
                continue;
            }
            if lower_name == "onmouseleave" {
                self.emit_runnable_handler(&var, "onMouseLeave", "onmouseleave", &attr.value, env)?;
                continue;
            }
            if lower_name == "onmousedown" {
                self.emit_runnable_handler(&var, "onMouseDown", "onmousedown", &attr.value, env)?;
                continue;
            }
            if lower_name == "onmouseup" {
                self.emit_runnable_handler(&var, "onMouseUp", "onmouseup", &attr.value, env)?;
                continue;
            }

            match &attr.value {
                AttrValue::BoolTrue => {
                    self.line(&format!(
                        "{var}.setAttr(\"{}\", \"true\");",
                        escape_java_string(&attr.name)
                    ));
                }
                AttrValue::Static(val) => {
                    self.line(&format!(
                        "{var}.setAttr(\"{}\", \"{}\");",
                        escape_java_string(&attr.name),
                        escape_java_string(val)
                    ));
                }
                AttrValue::Expr(expr) => {
                    let rewritten = rewrite_expression(expr, env)?;
                    self.line(&format!(
                        "Signal.renderEffect(() -> {var}.setAttr(\"{}\", String.valueOf({rewritten})));",
                        escape_java_string(&attr.name)
                    ));
                }
            }
        }

        if let Some((attr, target)) = bind_value {
            let tag_lower = el.tag_name.to_ascii_lowercase();
            if !matches!(tag_lower.as_str(), "input" | "textarea" | "select") {
                return Err(CompileError::at(
                    attr.line,
                    1,
                    format!(
                        "`bind:value` is only supported on <input>, <textarea>, and <select>, not <{}>",
                        el.tag_name
                    ),
                ));
            }
            self.validate_bind_target(&target, "bind:value", attr.line, env)?;
            let getter = rewrite_expression(&target, env)?;
            let temp = format!("__bind_val_{}", self.next_id());
            self.line("Signal.renderEffect(() -> {");
            self.indent += 1;
            self.line(&format!("Object {temp} = {getter};"));
            self.line(&format!(
                "{var}.setAttr(\"value\", {temp} == null ? \"\" : String.valueOf({temp}));"
            ));
            self.indent -= 1;
            self.line("});");

            let param = self.fresh_param("jui_ev", env);
            let value_expr = format!("{param}.value()");
            let converted = self.bind_value_conversion(&target, &value_expr, &getter, env);
            let setter = self.target_assign(&target, &converted, env)?;
            let method = if tag_lower == "select" {
                "onChange"
            } else {
                "onInput"
            };
            self.emit_bind_consumer(&var, method, &param, &setter, user_bound_event_attr, env)?;
        }

        if let Some((attr, target)) = bind_checked {
            let tag_lower = el.tag_name.to_ascii_lowercase();
            if !matches!(tag_lower.as_str(), "input" | "checkbox") {
                return Err(CompileError::at(
                    attr.line,
                    1,
                    format!(
                        "`bind:checked` is only supported on <input type=\"checkbox\"> or <checkbox>, not <{}>",
                        el.tag_name
                    ),
                ));
            }
            self.validate_bind_target(&target, "bind:checked", attr.line, env)?;
            let getter = rewrite_expression(&target, env)?;
            self.line(&format!(
                "Signal.renderEffect(() -> {var}.setAttr(\"checked\", Boolean.TRUE.equals({getter}) ? \"true\" : \"false\"));"
            ));
            let param = self.fresh_param("jui_ev", env);
            let setter = self.target_assign(
                &target,
                &format!("Boolean.parseBoolean({param}.value())"),
                env,
            )?;
            self.emit_bind_consumer(
                &var,
                "onChange",
                &param,
                &setter,
                user_bound_event_attr,
                env,
            )?;
        }

        self.emit_attach(parent, &var, anchor);

        if !el.children.is_empty() {
            let mut child_env = env.clone();
            self.emit_markup_list(&el.children, &var, None, &mut child_env)?;
        }

        if let Some((attr, target)) = bind_this {
            self.validate_bind_target(&target, "bind:this", attr.line, env)?;
            let assign = self.target_assign(&target, &var, env)?;
            self.line(&format!("{assign};"));
            let reset = self.target_assign(&target, "null", env)?;
            self.line(&format!("Signal.onCleanup(() -> {{ {reset}; }});"));
        }
        Ok(())
    }

    fn bind_directive_target(
        &self,
        attr: &crate::ast::AttributeNode,
        shorthand: &str,
    ) -> Result<String, CompileError> {
        match &attr.value {
            AttrValue::BoolTrue => Ok(shorthand.to_string()),
            AttrValue::Expr(expr) => {
                let trimmed = expr.trim();
                if trimmed.is_empty() {
                    Err(CompileError::at(
                        attr.line,
                        1,
                        "Bind directive expects a non-empty target expression",
                    ))
                } else {
                    Ok(trimmed.to_string())
                }
            }
            AttrValue::Static(val) => Err(CompileError::at(
                attr.line,
                1,
                format!(
                    "`bind:{shorthand}` expects an expression `{{...}}` or shorthand identifier, not `\"{val}\"`"
                ),
            )),
        }
    }

    fn direct_field_name<'b>(&self, target: &'b str) -> Option<&'b str> {
        let trimmed = target.trim();
        let name = trimmed.strip_prefix("this.").unwrap_or(trimmed);
        if name.is_empty() || name.contains('.') {
            return None;
        }
        let mut chars = name.chars();
        let first = chars.next()?;
        if !(first.is_alphabetic() || first == '_' || first == '$') {
            return None;
        }
        if chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
            Some(name)
        } else {
            None
        }
    }

    fn is_read_only_field(&self, name: &str) -> Option<&'static str> {
        if self.script.deriveds.iter().any(|d| d.name == name) {
            Some("$derived")
        } else if self.script.props.iter().any(|p| p.name == name) {
            Some("$prop")
        } else {
            None
        }
    }

    fn validate_bind_target(
        &self,
        target: &str,
        directive: &str,
        line: usize,
        env: &RewriteEnv,
    ) -> Result<(), CompileError> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Err(CompileError::at(
                line,
                1,
                format!("`{directive}` expects a writable target expression"),
            ));
        }
        if !is_lvalue_expression(trimmed) {
            return Err(CompileError::at(
                line,
                1,
                format!(
                    "`{directive}` target `{trimmed}` is not a writable field or assignable expression"
                ),
            ));
        }
        if let Some(name) = self.direct_field_name(trimmed) {
            if !trimmed.starts_with("this.") && env.has_template_binding(name) {
                return Err(CompileError::at(
                    line,
                    1,
                    format!(
                        "`{directive}` target `{trimmed}` is read-only (template binding `{name}`); bind to a $state, $bindable, or assignable field instead"
                    ),
                ));
            }
            if let Some(kind) = self.is_read_only_field(name) {
                return Err(CompileError::at(
                    line,
                    1,
                    format!(
                        "`{directive}` target `{trimmed}` is read-only ({kind} field `{name}`); bind to a $state, $bindable, or assignable field instead"
                    ),
                ));
            }
            return Ok(());
        }
        Ok(())
    }

    fn bind_value_conversion(
        &self,
        target: &str,
        value_expr: &str,
        getter_expr: &str,
        env: &RewriteEnv,
    ) -> String {
        let trimmed = target.trim();
        let java_type = self
            .direct_field_name(trimmed)
            .filter(|name| trimmed.starts_with("this.") || !env.has_template_binding(name))
            .and_then(|name| {
                self.script
                    .states
                    .iter()
                    .find(|s| s.name == name)
                    .map(|s| s.java_type.as_str())
                    .or_else(|| {
                        self.script
                            .bindables
                            .iter()
                            .find(|b| b.name == name)
                            .map(|b| b.java_type.as_str())
                    })
            })
            .map(str::trim)
            .unwrap_or("String");
        match java_type {
            "int" | "Integer" => {
                format!("Dom.parseIntOrKeep({value_expr}, {getter_expr})")
            }
            "long" | "Long" => {
                format!("Dom.parseLongOrKeep({value_expr}, {getter_expr})")
            }
            "double" | "Double" => {
                format!("Dom.parseDoubleOrKeep({value_expr}, {getter_expr})")
            }
            "boolean" | "Boolean" => format!("Boolean.parseBoolean({value_expr})"),
            _ => value_expr.to_string(),
        }
    }

    fn fresh_param(&mut self, base: &str, env: &RewriteEnv) -> String {
        let mut candidate = format!("__{base}");
        while env.state_fields.contains(&candidate)
            || env.derived_fields.contains(&candidate)
            || env.prop_fields.contains(&candidate)
            || env.bindable_fields.contains(&candidate)
            || env.each_vars.contains_key(&candidate)
            || env.plain_renames.contains_key(&candidate)
        {
            let id = self.next_id();
            candidate = format!("__{base}_{id}");
        }
        candidate
    }

    fn consumer_handler_expr(
        &self,
        attr: &crate::ast::AttributeNode,
        env: &RewriteEnv,
    ) -> Result<String, CompileError> {
        let AttrValue::Expr(expr) = &attr.value else {
            return Err(CompileError::at(
                attr.line,
                1,
                "Event handler expects a `{...}` Java expression",
            ));
        };
        let trimmed = expr.trim();
        if let Some(sup_var) = env.template_supplier_var(trimmed) {
            Ok(format!(
                "__userEv -> {{ var __cb = {sup_var}.get(); if (__cb != null) __cb.accept(__userEv); }}"
            ))
        } else if !env.has_template_binding(trimmed) && self.script.method_names.contains(trimmed) {
            Ok(format!("this::{trimmed}"))
        } else if !env.has_template_binding(trimmed) && self.script.prop_types.contains_key(trimmed)
        {
            Ok(format!(
                "__userEv -> {{ var __cb = this.{trimmed}.get(); if (__cb != null) __cb.accept(__userEv); }}"
            ))
        } else {
            rewrite_expression(trimmed, env)
        }
    }

    fn emit_bind_consumer(
        &mut self,
        el_var: &str,
        method: &str,
        param: &str,
        setter: &str,
        user_attr: Option<&crate::ast::AttributeNode>,
        env: &RewriteEnv,
    ) -> Result<(), CompileError> {
        if let Some(user_attr) = user_attr {
            let user_expr = self.consumer_handler_expr(user_attr, env)?;
            self.line(&format!("{el_var}.{method}({param} -> {{"));
            self.indent += 1;
            self.line(&format!("{setter};"));
            self.line(&format!(
                "java.util.function.Consumer<InputEvent> __user = ({user_expr});"
            ));
            self.line(&format!("if (__user != null) {{ __user.accept({param}); }}"));
            self.indent -= 1;
            self.line("});");
        } else {
            self.line(&format!("{el_var}.{method}({param} -> {{"));
            self.indent += 1;
            self.line(&format!("{setter};"));
            self.indent -= 1;
            self.line("});");
        }
        Ok(())
    }

    fn target_assign(
        &self,
        target: &str,
        value_expr: &str,
        env: &RewriteEnv,
    ) -> Result<String, CompileError> {
        let trimmed = target.trim();
        if let Some(name) = self.direct_field_name(trimmed) {
            let refers_to_field = trimmed.starts_with("this.") || !env.has_template_binding(name);
            if refers_to_field
                && (self.script.states.iter().any(|s| s.name == name)
                    || self.script.bindables.iter().any(|b| b.name == name))
            {
                return Ok(format!("this.{name}.set({value_expr})"));
            }
            let lhs = if trimmed.starts_with("this.") {
                format!("this.{name}")
            } else {
                name.to_string()
            };
            return Ok(format!("{lhs} = {value_expr}"));
        }
        let placeholder = "__jui_bind_value_placeholder__";
        let rewritten =
            rewrite_expression(&format!("{} = {placeholder}", trimmed), env)?;
        Ok(rewritten.replace(placeholder, value_expr))
    }

    fn emit_runnable_handler(
        &mut self,
        el_var: &str,
        method: &str,
        attr_name: &str,
        value: &AttrValue,
        env: &RewriteEnv,
    ) -> Result<(), CompileError> {
        let AttrValue::Expr(expr) = value else {
            return Err(CompileError::new(format!(
                "Event handler `{attr_name}` expects a `{{...}}` Java expression"
            )));
        };
        let trimmed = expr.trim();

        if let Some(sup_var) = env.template_supplier_var(trimmed) {
            self.line(&format!(
                "{el_var}.{method}(() -> {{ Runnable __cb = {sup_var}.get(); if (__cb != null) __cb.run(); }});"
            ));
        } else if !env.has_template_binding(trimmed) && self.script.method_names.contains(trimmed) {
            self.line(&format!("{el_var}.{method}(this::{trimmed});"));
        } else if !env.has_template_binding(trimmed)
            && self
                .script
                .prop_types
                .get(trimmed)
                .map(|t| is_runnable_type(t))
                .unwrap_or(false)
        {
            self.line(&format!(
                "{el_var}.{method}(() -> {{ Runnable __cb = this.{trimmed}.get(); if (__cb != null) __cb.run(); }});"
            ));
        } else {
            let rewritten = rewrite_expression(trimmed, env)?;
            self.line(&format!("{el_var}.{method}({rewritten});"));
        }
        Ok(())
    }

    fn emit_consumer_handler(
        &mut self,
        el_var: &str,
        method: &str,
        value: &AttrValue,
        env: &RewriteEnv,
    ) -> Result<(), CompileError> {
        let AttrValue::Expr(expr) = value else {
            return Err(CompileError::new(format!(
                "Event handler `{method}` expects a `{{...}}` Java expression"
            )));
        };
        let trimmed = expr.trim();

        if let Some(sup_var) = env.template_supplier_var(trimmed) {
            self.line(&format!(
                "{el_var}.{method}(__ev -> {{ var __cb = {sup_var}.get(); if (__cb != null) __cb.accept(__ev); }});"
            ));
        } else if !env.has_template_binding(trimmed) && self.script.method_names.contains(trimmed) {
            self.line(&format!("{el_var}.{method}(this::{trimmed});"));
        } else if !env.has_template_binding(trimmed) && self.script.prop_types.contains_key(trimmed)
        {
            self.line(&format!(
                "{el_var}.{method}(__ev -> {{ var __cb = this.{trimmed}.get(); if (__cb != null) __cb.accept(__ev); }});"
            ));
        } else {
            let rewritten = rewrite_expression(trimmed, env)?;
            self.line(&format!("{el_var}.{method}({rewritten});"));
        }
        Ok(())
    }

    fn emit_component_element(
        &mut self,
        el: &ElementNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(el.line);
        let tag = &el.tag_name;
        let anchor_arg = anchor.unwrap_or("null");

        if el.attributes.is_empty() && el.children.is_empty() {
            self.line(&format!(
                "new {tag}(new {tag}.Props()).mount({parent}, {anchor_arg});"
            ));
            return Ok(());
        }

        self.line(&format!("new {tag}(new {tag}.Props()"));
        self.indent += 1;

        for attr in &el.attributes {
            let name = &attr.name;
            if let Some(prop_name) = name.strip_prefix("bind:") {
                if prop_name.is_empty() {
                    return Err(CompileError::at(
                        attr.line,
                        1,
                        "Bind directive missing a prop name",
                    ));
                }
                let target = match &attr.value {
                    AttrValue::BoolTrue => prop_name.to_string(),
                    AttrValue::Expr(expr) => expr.trim().to_string(),
                    AttrValue::Static(val) => {
                        return Err(CompileError::at(
                            attr.line,
                            1,
                            format!(
                                "`bind:{prop_name}` expects an expression `{{...}}` or shorthand identifier, not `\"{val}\"`"
                            ),
                        ));
                    }
                };
                self.validate_bind_target(&target, &format!("bind:{prop_name}"), attr.line, env)?;
                let binding_expr = self.component_binding_expr(&target, env)?;
                self.line(&format!(".{prop_name}({binding_expr})"));
                continue;
            }
            match &attr.value {
                AttrValue::BoolTrue => {
                    self.line(&format!(".{name}(true)"));
                }
                AttrValue::Static(val) => {
                    self.line(&format!(".{name}(\"{}\")", escape_java_string(val)));
                }
                AttrValue::Expr(expr) => {
                    let trimmed = expr.trim();
                    if !env.has_template_binding(trimmed)
                        && self.script.method_names.contains(trimmed)
                    {
                        self.line(&format!(".{name}(this::{trimmed})"));
                    } else if is_lambda_or_method_ref(trimmed) {
                        let rewritten = rewrite_expression(trimmed, env)?;
                        self.line(&format!(".{name}({rewritten})"));
                    } else {
                        let rewritten = rewrite_expression(trimmed, env)?;
                        self.line(&format!(".{name}(() -> ({rewritten}))"));
                    }
                }
            }
        }

        let mut seen_props: HashSet<&str> = el
            .attributes
            .iter()
            .map(|a| a.name.strip_prefix("bind:").unwrap_or(a.name.as_str()))
            .collect();
        let mut snippet_children = Vec::new();
        let mut regular_children = Vec::new();
        for child in &el.children {
            if let MarkupNode::SnippetBlock(snippet) = child {
                if !seen_props.insert(snippet.name.as_str()) {
                    return Err(CompileError::at(
                        snippet.line,
                        1,
                        format!(
                            "Duplicate prop/snippet `{}` passed to `<{tag}>`",
                            snippet.name
                        ),
                    ));
                }
                snippet_children.push(snippet);
            } else {
                regular_children.push(child);
            }
        }

        if seen_props.contains("children") && !regular_children.is_empty() {
            return Err(CompileError::at(
                el.line,
                1,
                format!(
                    "Cannot pass both an explicit `children` prop/snippet and regular child markup to `<{tag}>`"
                ),
            ));
        }

        for snippet in snippet_children {
            self.emit_component_snippet_prop(snippet, env)?;
        }

        if !regular_children.is_empty() {
            let id = self.next_id();
            let sp = format!("__slot_p_{id}");
            let sa = format!("__slot_a_{id}");
            self.line(&format!(".children(({sp}, {sa}) -> {{"));
            self.indent += 1;
            let mut child_env = env.clone();
            for child in regular_children {
                self.emit_markup_node(child, &sp, Some(&sa), &mut child_env)?;
            }
            self.indent -= 1;
            self.line("})");
        }

        self.indent -= 1;
        self.line(&format!(").mount({parent}, {anchor_arg});"));
        Ok(())
    }

    fn emit_component_snippet_prop(
        &mut self,
        snippet: &SnippetBlockNode,
        env: &RewriteEnv,
    ) -> Result<(), CompileError> {
        if snippet.params.len() > 4 {
            return Err(CompileError::at(
                snippet.line,
                1,
                format!(
                    "Snippet `{}` has {} parameters; JUI supports up to 4 snippet parameters",
                    snippet.name,
                    snippet.params.len()
                ),
            ));
        }
        let id = self.next_id();
        let p_var = self.alloc_name(&format!("__sp_{id}"));
        let a_var = self.alloc_name(&format!("__sa_{id}"));
        let mut supplier_vars = Vec::with_capacity(snippet.params.len());
        for param in &snippet.params {
            supplier_vars.push(self.alloc_name(&format!("__snip_{}", param.name)));
        }
        let mut lambda_params = format!("Element {p_var}, Node {a_var}");
        for (param, sup) in snippet.params.iter().zip(supplier_vars.iter()) {
            let boxed = box_java_type(&param.type_name);
            lambda_params.push_str(&format!(", Supplier<{boxed}> {sup}"));
        }

        self.src_comment(snippet.line);
        self.line(&format!(
            ".{}(({lambda_params}) -> {{",
            snippet.name
        ));
        self.indent += 1;
        let mut body_env = env.clone();
        for (param, sup) in snippet.params.iter().zip(supplier_vars.iter()) {
            body_env.bind_snippet_param(param.name.clone(), sup.clone());
        }
        let body_res = self.emit_markup_list(&snippet.body, &p_var, Some(&a_var), &mut body_env);
        body_res?;
        self.indent -= 1;
        self.line("})");
        Ok(())
    }

    fn component_binding_expr(
        &mut self,
        target: &str,
        env: &RewriteEnv,
    ) -> Result<String, CompileError> {
        let trimmed = target.trim();
        if let Some(name) = self.direct_field_name(trimmed) {
            let refers_to_field = trimmed.starts_with("this.") || !env.has_template_binding(name);
            if refers_to_field && self.script.states.iter().any(|s| s.name == name) {
                return Ok(format!("Binding.ofState(this.{name})"));
            }
            if refers_to_field && self.script.bindables.iter().any(|b| b.name == name) {
                return Ok(format!("this.{name}"));
            }
        }
        let getter = rewrite_expression(trimmed, env)?;
        let param = self.fresh_param("v", env);
        let setter = self.target_assign(trimmed, &param, env)?;
        Ok(format!(
            "Binding.of(() -> ({getter}), {param} -> {setter})"
        ))
    }

    fn emit_if_block(
        &mut self,
        if_node: &IfBlockNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(if_node.line);
        let id = self.next_id();
        let anchor_var = format!("__anchor_{id}");
        self.line(&format!("AnchorNode {anchor_var} = Dom.createAnchor();"));
        self.emit_attach(parent, &anchor_var, anchor);

        self.emit_if_chain(
            &if_node.condition,
            &if_node.then_body,
            &if_node.else_ifs,
            if_node.else_body.as_deref(),
            parent,
            &anchor_var,
            env,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_if_chain(
        &mut self,
        condition: &str,
        then_body: &[MarkupNode],
        else_ifs: &[crate::ast::ElseIfBranch],
        else_body: Option<&[MarkupNode]>,
        parent: &str,
        anchor_var: &str,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        let id = self.next_id();
        let cond_rewritten = rewrite_expression(condition, env)?;
        let p_var = format!("__p_{id}");
        let a_var = format!("__a_{id}");

        self.line("Dom.mountIf(");
        self.indent += 1;
        self.line(&format!("{parent},"));
        self.line(&format!("{anchor_var},"));
        self.line(&format!("() -> ({cond_rewritten}),"));

        // then branch
        self.line(&format!("({p_var}, {a_var}) -> {{"));
        self.indent += 1;
        let mut then_env = env.clone();
        self.emit_markup_list(then_body, &p_var, Some(&a_var), &mut then_env)?;
        self.indent -= 1;

        if let Some((first_elif, rest_elifs)) = else_ifs.split_first() {
            self.line("},");
            let ep_var = format!("__ep_{id}");
            let ea_var = format!("__ea_{id}");
            self.line(&format!("({ep_var}, {ea_var}) -> {{"));
            self.indent += 1;
            self.src_comment(first_elif.line);
            self.emit_if_chain(
                &first_elif.condition,
                &first_elif.body,
                rest_elifs,
                else_body,
                &ep_var,
                &ea_var,
                env,
            )?;
            self.indent -= 1;
            self.line("}");
        } else if let Some(eb) = else_body {
            self.line("},");
            let ep_var = format!("__ep_{id}");
            let ea_var = format!("__ea_{id}");
            self.line(&format!("({ep_var}, {ea_var}) -> {{"));
            self.indent += 1;
            let mut else_env = env.clone();
            self.emit_markup_list(eb, &ep_var, Some(&ea_var), &mut else_env)?;
            self.indent -= 1;
            self.line("}");
        } else {
            self.line("},");
            self.line("null");
        }

        self.indent -= 1;
        self.line(");");
        Ok(())
    }

    fn emit_each_block(
        &mut self,
        each_node: &EachBlockNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(each_node.line);
        let id = self.next_id();
        let anchor_var = format!("__anchor_{id}");
        self.line(&format!("AnchorNode {anchor_var} = Dom.createAnchor();"));
        self.emit_attach(parent, &anchor_var, anchor);

        let iterable_rewritten = rewrite_expression(&each_node.iterable, env)?;
        let key_param = format!("__item_{id}");
        let key_expr = match &each_node.key {
            Some(k) => {
                let prev_rename = env
                    .plain_renames
                    .insert(each_node.binding.clone(), key_param.clone());
                let res = rewrite_expression(k, env);
                match prev_rename {
                    Some(prev) => {
                        env.plain_renames.insert(each_node.binding.clone(), prev);
                    }
                    None => {
                        env.plain_renames.remove(&each_node.binding);
                    }
                }
                Some(res?)
            }
            None => None,
        };

        let p_var = format!("__p_{id}");
        let a_var = format!("__a_{id}");
        let item_param = self.alloc_each_param(&each_node.binding);
        let idx_param = match &each_node.index {
            Some(idx_name) => self.alloc_each_param(idx_name),
            None => format!("__idx_{id}"),
        };

        self.line("Dom.mountEach(");
        self.indent += 1;
        self.line(&format!("{parent},"));
        self.line(&format!("{anchor_var},"));
        self.line(&format!("() -> ({iterable_rewritten}),"));
        match key_expr {
            Some(expr) => self.line(&format!("({key_param}) -> ({expr}),")),
            None => self.line("null,"),
        }
        self.line(&format!(
            "({p_var}, {a_var}, {item_param}, {idx_param}) -> {{"
        ));
        self.indent += 1;

        let mut body_env = env.clone();
        body_env.bind_each_var(each_node.binding.clone(), item_param.clone());
        if let Some(idx_name) = &each_node.index {
            body_env.bind_each_var(idx_name.clone(), idx_param.clone());
        }

        let body_res = self.emit_markup_list(&each_node.body, &p_var, Some(&a_var), &mut body_env);
        body_res?;

        self.indent -= 1;
        if let Some(else_body) = &each_node.else_body {
            self.line("},");
            let ep_var = format!("__ep_{id}");
            let ea_var = format!("__ea_{id}");
            self.line(&format!("({ep_var}, {ea_var}) -> {{"));
            self.indent += 1;
            let mut else_env = env.clone();
            self.emit_markup_list(else_body, &ep_var, Some(&ea_var), &mut else_env)?;
            self.indent -= 1;
            self.line("}");
        } else {
            self.line("}");
        }
        self.indent -= 1;
        self.line(");");
        Ok(())
    }

    fn emit_await_block(
        &mut self,
        await_node: &AwaitBlockNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(await_node.line);
        let id = self.next_id();
        let anchor_var = format!("__anchor_{id}");
        self.line(&format!("AnchorNode {anchor_var} = Dom.createAnchor();"));
        self.emit_attach(parent, &anchor_var, anchor);

        let future_expr = rewrite_expression(&await_node.future, env)?;
        let p_var = format!("__p_{id}");
        let a_var = format!("__a_{id}");

        self.line("Dom.mountAwait(");
        self.indent += 1;
        self.line(&format!("{parent},"));
        self.line(&format!("{anchor_var},"));
        self.line(&format!("() -> ({future_expr}),"));

        // Pending branch
        if let Some(pending_body) = &await_node.pending_body {
            self.line(&format!("({p_var}, {a_var}) -> {{"));
            self.indent += 1;
            let mut pending_env = env.clone();
            self.emit_markup_list(pending_body, &p_var, Some(&a_var), &mut pending_env)?;
            self.indent -= 1;
            self.line("},");
        } else {
            self.line("null,");
        }

        // Then branch
        if let Some(then_body) = &await_node.then_body {
            let tp = format!("__tp_{id}");
            let ta = format!("__ta_{id}");
            let tv = format!("__await_val_{id}");
            self.line(&format!("({tp}, {ta}, {tv}) -> {{"));
            self.indent += 1;
            let mut then_env = env.clone();
            if let Some(binding) = &await_node.then_binding {
                then_env.plain_renames.insert(binding.clone(), tv.clone());
            }
            self.emit_markup_list(then_body, &tp, Some(&ta), &mut then_env)?;
            self.indent -= 1;
            self.line("},");
        } else {
            self.line("null,");
        }

        // Catch branch
        if let Some(catch_body) = &await_node.catch_body {
            let cp = format!("__cp_{id}");
            let ca = format!("__ca_{id}");
            let ce = format!("__await_err_{id}");
            self.line(&format!("({cp}, {ca}, {ce}) -> {{"));
            self.indent += 1;
            let mut catch_env = env.clone();
            if let Some(binding) = &await_node.catch_binding {
                catch_env.plain_renames.insert(binding.clone(), ce.clone());
            }
            self.emit_markup_list(catch_body, &cp, Some(&ca), &mut catch_env)?;
            self.indent -= 1;
            self.line("}");
        } else {
            self.line("null");
        }

        self.indent -= 1;
        self.line(");");
        Ok(())
    }

    fn emit_boundary(
        &mut self,
        el: &ElementNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(el.line);
        let id = self.next_id();
        let anchor_var = format!("__anchor_{id}");
        self.line(&format!("AnchorNode {anchor_var} = Dom.createAnchor();"));
        self.emit_attach(parent, &anchor_var, anchor);

        let mut onerror_expr: Option<String> = None;
        for attr in &el.attributes {
            if attr.name == "onerror" {
                let expr = match &attr.value {
                    AttrValue::Expr(expr) => expr.trim().to_string(),
                    AttrValue::BoolTrue => {
                        return Err(CompileError::at(
                            attr.line,
                            1,
                            "`onerror` on <jui:boundary> expects `(err, reset) -> ...`",
                        ));
                    }
                    AttrValue::Static(val) => {
                        return Err(CompileError::at(
                            attr.line,
                            1,
                            format!("`onerror` expects an expression `{{...}}`, not `\"{val}\"`"),
                        ));
                    }
                };
                if !env.has_template_binding(&expr) && self.script.method_names.contains(&expr) {
                    onerror_expr = Some(format!("this::{expr}"));
                } else {
                    onerror_expr = Some(rewrite_expression(&expr, env)?);
                }
            }
        }

        let mut failed_snippet: Option<&SnippetBlockNode> = None;
        let mut primary_children: Vec<&MarkupNode> = Vec::new();
        for child in &el.children {
            if let MarkupNode::SnippetBlock(snippet) = child {
                if snippet.name == "failed" {
                    if failed_snippet.is_some() {
                        return Err(CompileError::at(
                            snippet.line,
                            1,
                            "<jui:boundary> may declare only one `failed` snippet",
                        ));
                    }
                    failed_snippet = Some(snippet);
                    continue;
                }
            }
            primary_children.push(child);
        }

        let failed_var = if let Some(snippet) = failed_snippet {
            if snippet.params.len() != 2 {
                return Err(CompileError::at(
                    snippet.line,
                    1,
                    format!(
                        "<jui:boundary> `failed` snippet must declare two parameters (e.g. `Throwable err, Runnable reset`), got {}",
                        snippet.params.len()
                    ),
                ));
            }
            Some(self.emit_snippet_declaration(snippet, parent, anchor, env)?)
        } else {
            None
        };

        let p_var = format!("__bp_{id}");
        let a_var = format!("__ba_{id}");

        self.line("Dom.mountBoundary(");
        self.indent += 1;
        self.line(&format!("{parent},"));
        self.line(&format!("{anchor_var},"));
        self.line(&format!("({p_var}, {a_var}) -> {{"));
        self.indent += 1;
        let mut primary_env = env.clone();
        for child in primary_children {
            self.emit_markup_node(child, &p_var, Some(&a_var), &mut primary_env)?;
        }
        self.indent -= 1;
        self.line("},");
        match onerror_expr {
            Some(expr) => self.line(&format!("{expr},")),
            None => self.line("null,"),
        }
        match failed_var {
            Some(var) => self.line(&var),
            None => self.line("null"),
        }
        self.indent -= 1;
        self.line(");");
        Ok(())
    }

    fn emit_key_block(
        &mut self,
        key_node: &KeyBlockNode,
        parent: &str,
        anchor: Option<&str>,
        env: &mut RewriteEnv,
    ) -> Result<(), CompileError> {
        self.src_comment(key_node.line);
        let id = self.next_id();
        let anchor_var = format!("__anchor_{id}");
        self.line(&format!("AnchorNode {anchor_var} = Dom.createAnchor();"));
        self.emit_attach(parent, &anchor_var, anchor);

        let key_expr = rewrite_expression(&key_node.expression, env)?;
        let p_var = format!("__p_{id}");
        let a_var = format!("__a_{id}");

        self.line("Dom.mountKey(");
        self.indent += 1;
        self.line(&format!("{parent},"));
        self.line(&format!("{anchor_var},"));
        self.line(&format!("() -> ({key_expr}),"));
        self.line(&format!("({p_var}, {a_var}) -> {{"));
        self.indent += 1;
        let mut body_env = env.clone();
        self.emit_markup_list(&key_node.body, &p_var, Some(&a_var), &mut body_env)?;
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line(");");
        Ok(())
    }

    fn emit_indented_block(&mut self, block: &str) {
        let lines: Vec<&str> = block.lines().collect();
        if lines.is_empty() {
            return;
        }
        // Compute minimum non-empty leading indentation (after first line) to keep relative indent clean
        let min_indent = lines
            .iter()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start().len())
            .min()
            .unwrap_or(0);

        for (i, raw_line) in lines.iter().enumerate() {
            if raw_line.trim().is_empty() {
                self.blank();
            } else if i == 0 {
                self.line(raw_line.trim_start());
            } else {
                let stripped = if raw_line.len() >= min_indent
                    && raw_line[..min_indent].chars().all(|c| c.is_whitespace())
                {
                    &raw_line[min_indent..]
                } else {
                    raw_line.trim_start()
                };
                self.line(stripped);
            }
        }
    }
}

fn is_component_tag(tag: &str) -> bool {
    tag.chars()
        .next()
        .map(|c| c.is_ascii_uppercase())
        .unwrap_or(false)
}

fn is_runnable_type(ty: &str) -> bool {
    let t = ty.trim();
    t == "Runnable" || t == "java.lang.Runnable"
}

fn is_supplier_type(ty: &str) -> bool {
    let t = ty.trim();
    t == "Supplier"
        || t.starts_with("Supplier<")
        || t == "java.util.function.Supplier"
        || t.starts_with("java.util.function.Supplier<")
}

fn is_lvalue_expression(target: &str) -> bool {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return false;
    }
    let wrapped = format!("class __JuiLval {{ void __f() {{ ({trimmed}) = null; }} }}");
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&tree_sitter_java::LANGUAGE.into()).is_err() {
        return false;
    }
    // Parse as standalone expression inside a dummy assignment `target = null;` to verify
    // Java grammar recognizes `target` as a valid `identifier`, `field_access`, or `array_access`.
    let assign_src = format!("class __JuiLval {{ void __f() {{ {trimmed} = null; }} }}");
    let _ = wrapped;
    let Some(tree) = parser.parse(&assign_src, None) else {
        return false;
    };
    let root = tree.root_node();
    if root.has_error() {
        return false;
    }
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "assignment_expression" {
            let Some(left) = node.child_by_field_name("left") else {
                return false;
            };
            return matches!(left.kind(), "identifier" | "field_access" | "array_access");
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    false
}

fn is_binding_type(ty: &str) -> bool {
    let t = ty.trim();
    t == "Binding"
        || t.starts_with("Binding<")
        || t == "dev.jui.signal.Binding"
        || t.starts_with("dev.jui.signal.Binding<")
}

pub fn escape_java_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
