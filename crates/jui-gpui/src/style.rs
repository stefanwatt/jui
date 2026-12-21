//! Style engine resolving default tag styles, scoped CSS rules (including `:hover`),
//! Tailwind utility classes, and inline `style` attributes onto GPUI [`Styled`] elements.

use gpui::{
    AbsoluteLength, AlignItems, AlignSelf, BorderStyle, CursorStyle, DefiniteLength, Display,
    FlexDirection, FlexWrap, FontStyle, FontWeight, JustifyContent, Length, Overflow, Rgba,
    Styled, TextAlign, px, relative, rems, rgb, rgba,
};

/// A parsed simple CSS selector such as `button`, `.btn`, `button.btn.jui-abc:hover`,
/// or `.btn:hover.jui-abc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssSelector {
    pub tag: Option<String>,
    pub classes: Vec<String>,
    pub hover: bool,
    pub focus: bool,
    pub disabled: bool,
}

impl CssSelector {
    /// Parses a single simple selector (without commas).
    pub fn parse(raw: &str) -> Option<Self> {
        let mut s = raw.trim();
        if s.is_empty() {
            return None;
        }

        // If a combinator (whitespace, `>`, `+`, `~`) is present, match on the rightmost
        // compound selector as a practical v0.1 fallback.
        if let Some(last) = s.split(|c: char| c.is_whitespace() || c == '>' || c == '+' || c == '~').filter(|p| !p.is_empty()).last() {
            s = last;
        }

        let mut hover = false;
        let mut focus = false;
        let mut disabled = false;
        let mut tag: Option<String> = None;
        let mut classes: Vec<String> = Vec::new();

        // Handle pseudo-classes anywhere in the compound selector (e.g. `.btn.jui-123:hover`
        // or `.btn:hover.jui-123`).
        let mut stripped = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(idx) = rest.find(':') {
            stripped.push_str(&rest[..idx]);
            let after = &rest[idx + 1..];
            // Read pseudo-class identifier (up to next `.`, `:`, `[`, `#`).
            let pseudo_end = after
                .find(|c: char| c == '.' || c == ':' || c == '[' || c == '#')
                .unwrap_or(after.len());
            let pseudo = &after[..pseudo_end];
            if pseudo.eq_ignore_ascii_case("hover") {
                hover = true;
            } else if pseudo.eq_ignore_ascii_case("focus") {
                focus = true;
            } else if pseudo.eq_ignore_ascii_case("disabled") {
                disabled = true;
            }
            rest = &after[pseudo_end..];
        }
        stripped.push_str(rest);

        // Strip any attribute selector `[...]` if present.
        let cleaned = if let Some(b) = stripped.find('[') {
            &stripped[..b]
        } else {
            stripped.as_str()
        };

        let mut parts = cleaned.split('.');
        if let Some(first) = parts.next() {
            let first = first.trim();
            if !first.is_empty() && first != "*" {
                tag = Some(first.to_ascii_lowercase());
            }
        }
        for cls in parts {
            let cls = cls.trim();
            if !cls.is_empty() {
                classes.push(cls.to_owned());
            }
        }

        if tag.is_none() && classes.is_empty() {
            return None;
        }

        Some(Self {
            tag,
            classes,
            hover,
            focus,
            disabled,
        })
    }

    /// Returns `true` if this selector matches the given HTML tag and element class list
    /// (ignoring dynamic pseudo-class state such as `:hover` / `:focus`).
    pub fn matches(&self, tag: &str, element_classes: &[String]) -> bool {
        if let Some(ref sel_tag) = self.tag {
            if !sel_tag.eq_ignore_ascii_case(tag) {
                return false;
            }
        }
        for req_cls in &self.classes {
            if !element_classes.iter().any(|c| c == req_cls) {
                return false;
            }
        }
        true
    }

    /// Matches including dynamic pseudo-class requirements.
    pub fn matches_state(&self, tag: &str, element_classes: &[String], is_focused: bool) -> bool {
        self.matches_state_with_disabled(tag, element_classes, is_focused, false)
    }

    /// Matches including `:focus` and `:disabled` pseudo-class requirements.
    pub fn matches_state_with_disabled(
        &self,
        tag: &str,
        element_classes: &[String],
        is_focused: bool,
        is_disabled: bool,
    ) -> bool {
        if !self.matches(tag, element_classes) {
            return false;
        }
        if self.focus && !is_focused {
            return false;
        }
        if self.disabled && !is_disabled {
            return false;
        }
        true
    }
}

/// A parsed CSS property declaration (`property: value`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssDecl {
    pub property: String,
    pub value: String,
}

/// A registered CSS rule with one or more comma-separated selectors and parsed declarations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssRule {
    pub raw_selector: String,
    pub selectors: Vec<CssSelector>,
    pub declarations: Vec<CssDecl>,
}

impl CssRule {
    pub fn parse(selector_str: &str, props_str: &str) -> Self {
        let selectors = selector_str
            .split(',')
            .filter_map(CssSelector::parse)
            .collect();
        let declarations = parse_declarations(props_str);
        Self {
            raw_selector: selector_str.trim().to_owned(),
            selectors,
            declarations,
        }
    }
}

/// Parses a semicolon-separated CSS declaration block (`color: #fff; padding: 8px 14px;`).
pub fn parse_declarations(props: &str) -> Vec<CssDecl> {
    let mut out = Vec::new();
    for part in props.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((k, v)) = part.split_once(':') {
            let property = k.trim().to_ascii_lowercase();
            let value = v.trim().trim_end_matches("!important").trim().to_owned();
            if !property.is_empty() && !value.is_empty() {
                out.push(CssDecl { property, value });
            }
        }
    }
    out
}

/// Intermediate resolved style properties that can be applied cleanly to both GPUI elements
/// and `.hover(|s| ...)` [`gpui::StyleRefinement`] builders.
#[derive(Debug, Clone, Default)]
pub struct StyleBlock {
    pub display: Option<Display>,
    pub flex_direction: Option<FlexDirection>,
    pub flex_wrap: Option<FlexWrap>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    pub flex_basis: Option<Length>,
    pub align_items: Option<AlignItems>,
    pub align_self: Option<AlignSelf>,
    pub justify_content: Option<JustifyContent>,

    pub gap_x: Option<DefiniteLength>,
    pub gap_y: Option<DefiniteLength>,

    pub padding_top: Option<DefiniteLength>,
    pub padding_right: Option<DefiniteLength>,
    pub padding_bottom: Option<DefiniteLength>,
    pub padding_left: Option<DefiniteLength>,

    pub margin_top: Option<Length>,
    pub margin_right: Option<Length>,
    pub margin_bottom: Option<Length>,
    pub margin_left: Option<Length>,

    pub width: Option<Length>,
    pub height: Option<Length>,
    pub min_width: Option<Length>,
    pub min_height: Option<Length>,
    pub max_width: Option<Length>,
    pub max_height: Option<Length>,

    pub bg: Option<Rgba>,
    pub text_color: Option<Rgba>,
    pub border_color: Option<Rgba>,
    pub border_top: Option<AbsoluteLength>,
    pub border_right: Option<AbsoluteLength>,
    pub border_bottom: Option<AbsoluteLength>,
    pub border_left: Option<AbsoluteLength>,
    pub border_dashed: bool,
    pub border_radius: Option<AbsoluteLength>,

    pub font_size: Option<AbsoluteLength>,
    pub font_weight: Option<FontWeight>,
    pub font_style: Option<FontStyle>,
    pub text_align: Option<TextAlign>,
    pub underline: Option<bool>,
    pub line_through: Option<bool>,
    pub nowrap: Option<bool>,
    pub truncate: bool,

    pub cursor: Option<CursorStyle>,
    pub opacity: Option<f32>,
    pub overflow_x: Option<Overflow>,
    pub overflow_y: Option<Overflow>,
}

impl StyleBlock {
    pub fn is_empty(&self) -> bool {
        self.display.is_none()
            && self.flex_direction.is_none()
            && self.flex_wrap.is_none()
            && self.flex_grow.is_none()
            && self.flex_shrink.is_none()
            && self.flex_basis.is_none()
            && self.align_items.is_none()
            && self.align_self.is_none()
            && self.justify_content.is_none()
            && self.gap_x.is_none()
            && self.gap_y.is_none()
            && self.padding_top.is_none()
            && self.padding_right.is_none()
            && self.padding_bottom.is_none()
            && self.padding_left.is_none()
            && self.margin_top.is_none()
            && self.margin_right.is_none()
            && self.margin_bottom.is_none()
            && self.margin_left.is_none()
            && self.width.is_none()
            && self.height.is_none()
            && self.min_width.is_none()
            && self.min_height.is_none()
            && self.max_width.is_none()
            && self.max_height.is_none()
            && self.bg.is_none()
            && self.text_color.is_none()
            && self.border_color.is_none()
            && self.border_top.is_none()
            && self.border_right.is_none()
            && self.border_bottom.is_none()
            && self.border_left.is_none()
            && !self.border_dashed
            && self.border_radius.is_none()
            && self.font_size.is_none()
            && self.font_weight.is_none()
            && self.font_style.is_none()
            && self.text_align.is_none()
            && self.underline.is_none()
            && self.line_through.is_none()
            && self.nowrap.is_none()
            && !self.truncate
            && self.cursor.is_none()
            && self.opacity.is_none()
            && self.overflow_x.is_none()
            && self.overflow_y.is_none()
    }

    pub fn set_padding_all(&mut self, v: DefiniteLength) {
        self.padding_top = Some(v);
        self.padding_right = Some(v);
        self.padding_bottom = Some(v);
        self.padding_left = Some(v);
    }

    pub fn set_margin_all(&mut self, v: Length) {
        self.margin_top = Some(v);
        self.margin_right = Some(v);
        self.margin_bottom = Some(v);
        self.margin_left = Some(v);
    }

    pub fn set_border_all(&mut self, v: AbsoluteLength) {
        self.border_top = Some(v);
        self.border_right = Some(v);
        self.border_bottom = Some(v);
        self.border_left = Some(v);
    }

    /// Applies this style block to any GPUI [`Styled`] value (`Div`, `Stateful<Div>`,
    /// `StyleRefinement`, etc.).
    pub fn apply_to<S: Styled>(&self, mut s: S) -> S {
        {
            let st = s.style();
            if let Some(d) = self.display {
                st.display = Some(d);
            }
            if let Some(fd) = self.flex_direction {
                st.flex_direction = Some(fd);
            }
            if let Some(fw) = self.flex_wrap {
                st.flex_wrap = Some(fw);
            }
            if let Some(fg) = self.flex_grow {
                st.flex_grow = Some(fg);
            }
            if let Some(fs) = self.flex_shrink {
                st.flex_shrink = Some(fs);
            }
            if let Some(fb) = self.flex_basis {
                st.flex_basis = Some(fb);
            }
            if let Some(ai) = self.align_items {
                st.align_items = Some(ai);
            }
            if let Some(aself) = self.align_self {
                st.align_self = Some(aself);
            }
            if let Some(jc) = self.justify_content {
                st.justify_content = Some(jc);
            }

            if let Some(gx) = self.gap_x {
                st.gap.width = Some(gx);
            }
            if let Some(gy) = self.gap_y {
                st.gap.height = Some(gy);
            }

            if let Some(v) = self.padding_top {
                st.padding.top = Some(v);
            }
            if let Some(v) = self.padding_right {
                st.padding.right = Some(v);
            }
            if let Some(v) = self.padding_bottom {
                st.padding.bottom = Some(v);
            }
            if let Some(v) = self.padding_left {
                st.padding.left = Some(v);
            }

            if let Some(v) = self.margin_top {
                st.margin.top = Some(v);
            }
            if let Some(v) = self.margin_right {
                st.margin.right = Some(v);
            }
            if let Some(v) = self.margin_bottom {
                st.margin.bottom = Some(v);
            }
            if let Some(v) = self.margin_left {
                st.margin.left = Some(v);
            }

            if let Some(w) = self.width {
                st.size.width = Some(w);
            }
            if let Some(h) = self.height {
                st.size.height = Some(h);
            }
            if let Some(w) = self.min_width {
                st.min_size.width = Some(w);
            }
            if let Some(h) = self.min_height {
                st.min_size.height = Some(h);
            }
            if let Some(w) = self.max_width {
                st.max_size.width = Some(w);
            }
            if let Some(h) = self.max_height {
                st.max_size.height = Some(h);
            }

            if let Some(bg) = self.bg {
                st.background = Some(bg.into());
            }
            if let Some(bc) = self.border_color {
                st.border_color = Some(bc.into());
            }
            if let Some(v) = self.border_top {
                st.border_widths.top = Some(v);
            }
            if let Some(v) = self.border_right {
                st.border_widths.right = Some(v);
            }
            if let Some(v) = self.border_bottom {
                st.border_widths.bottom = Some(v);
            }
            if let Some(v) = self.border_left {
                st.border_widths.left = Some(v);
            }
            if self.border_dashed {
                st.border_style = Some(BorderStyle::Dashed);
            }
            if let Some(r) = self.border_radius {
                st.corner_radii.top_left = Some(r);
                st.corner_radii.top_right = Some(r);
                st.corner_radii.bottom_right = Some(r);
                st.corner_radii.bottom_left = Some(r);
            }

            if let Some(c) = self.text_color {
                st.text.color = Some(c.into());
            }
            if let Some(fs) = self.font_size {
                st.text.font_size = Some(fs);
            }
            if let Some(fw) = self.font_weight {
                st.text.font_weight = Some(fw);
            }
            if let Some(fstyle) = self.font_style {
                st.text.font_style = Some(fstyle);
            }
            if let Some(ta) = self.text_align {
                st.text.text_align = Some(ta);
            }

            if let Some(cursor) = self.cursor {
                st.mouse_cursor = Some(cursor);
            }
            if let Some(op) = self.opacity {
                st.opacity = Some(op);
            }
            if let Some(ox) = self.overflow_x {
                st.overflow.x = Some(ox);
            }
            if let Some(oy) = self.overflow_y {
                st.overflow.y = Some(oy);
            }
        }

        if self.underline == Some(true) {
            s = s.underline();
        }
        if self.line_through == Some(true) {
            s = s.line_through();
        }
        if self.nowrap == Some(true) {
            s = s.whitespace_nowrap();
        }
        if self.truncate {
            s = s.truncate();
        }
        s
    }
}

/// Fully resolved base + hover styles for a DOM element.
#[derive(Debug, Clone, Default)]
pub struct ResolvedStyle {
    pub base: StyleBlock,
    pub hover: StyleBlock,
}

/// Resolves an element's final style in the exact order specified by `SPEC.md`:
/// 1. Default tag styles
/// 2. Matching `REGISTER_CSS_RULE` entries (normal + `:hover`)
/// 3. Tailwind utility classes (including `hover:...`)
/// 4. Inline `style` attribute
pub fn resolve_element_style(
    tag: &str,
    classes: &[String],
    inline_style: Option<&str>,
    css_rules: &[CssRule],
    is_focused: bool,
) -> ResolvedStyle {
    resolve_element_style_with_state(tag, classes, inline_style, css_rules, is_focused, false)
}

/// Resolves an element's style including `:focus` and `:disabled` pseudo-class state.
pub fn resolve_element_style_with_state(
    tag: &str,
    classes: &[String],
    inline_style: Option<&str>,
    css_rules: &[CssRule],
    is_focused: bool,
    is_disabled: bool,
) -> ResolvedStyle {
    let mut resolved = ResolvedStyle::default();

    // 1. Default tag styles
    apply_default_tag_style(tag, &mut resolved.base, &mut resolved.hover);

    // Default focus ring for focused form controls (applied before CSS/Tailwind/inline so
    // `:focus` rules, `focus:*` utilities, and inline `style` can override it).
    if is_focused && !is_disabled && matches!(tag, "input" | "textarea" | "select" | "checkbox") {
        resolved.base.border_color = Some(rgb(0x89b4fa));
        if resolved.base.border_top.is_none() {
            resolved.base.set_border_all(px(1.5).into());
        }
    }

    // 2. Matching registered CSS rules
    for rule in css_rules {
        for sel in &rule.selectors {
            if !sel.matches_state_with_disabled(tag, classes, is_focused, is_disabled) {
                continue;
            }
            let target = if sel.hover {
                &mut resolved.hover
            } else {
                &mut resolved.base
            };
            for decl in &rule.declarations {
                apply_css_declaration(target, &decl.property, &decl.value);
            }
        }
    }

    // 3. Tailwind utility classes
    for class in classes {
        if let Some(focus_cls) = class.strip_prefix("focus:") {
            if is_focused && !is_disabled {
                apply_tailwind_class(&mut resolved.base, focus_cls);
            }
        } else if let Some(disabled_cls) = class.strip_prefix("disabled:") {
            if is_disabled {
                apply_tailwind_class(&mut resolved.base, disabled_cls);
            }
        } else if let Some(hover_cls) = class.strip_prefix("hover:") {
            apply_tailwind_class(&mut resolved.hover, hover_cls);
        } else {
            apply_tailwind_class(&mut resolved.base, class);
        }
    }

    // 4. Inline style attribute
    if let Some(inline) = inline_style {
        for decl in parse_declarations(inline) {
            apply_css_declaration(&mut resolved.base, &decl.property, &decl.value);
        }
    }

    resolved
}

fn apply_default_tag_style(tag: &str, base: &mut StyleBlock, hover: &mut StyleBlock) {
    match tag {
        "h1" => {
            base.font_size = Some(rems(1.5).into());
            base.font_weight = Some(FontWeight::BOLD);
        }
        "h2" => {
            base.font_size = Some(rems(1.25).into());
            base.font_weight = Some(FontWeight::SEMIBOLD);
        }
        "h3" => {
            base.font_size = Some(rems(1.125).into());
            base.font_weight = Some(FontWeight::SEMIBOLD);
        }
        "button" => {
            base.display = Some(Display::Flex);
            base.flex_direction = Some(FlexDirection::Row);
            base.align_items = Some(AlignItems::Center);
            base.justify_content = Some(JustifyContent::Center);
            base.cursor = Some(CursorStyle::PointingHand);
            base.padding_top = Some(px(6.0).into());
            base.padding_bottom = Some(px(6.0).into());
            base.padding_left = Some(px(12.0).into());
            base.padding_right = Some(px(12.0).into());
            base.border_radius = Some(px(6.0).into());
            base.bg = Some(rgb(0x313244));
            base.text_color = Some(rgb(0xcdd6f4));
            hover.bg = Some(rgb(0x45475a));
        }
        "input" => {
            base.display = Some(Display::Flex);
            base.flex_direction = Some(FlexDirection::Row);
            base.align_items = Some(AlignItems::Center);
            base.flex_grow = Some(1.0);
            base.flex_shrink = Some(1.0);
            base.min_width = Some(px(140.0).into());
            base.min_height = Some(px(36.0).into());
            base.cursor = Some(CursorStyle::IBeam);
            base.bg = Some(rgb(0x181825));
            base.text_color = Some(rgb(0xcdd6f4));
            base.border_color = Some(rgb(0x45475a));
            base.set_border_all(px(1.0).into());
            base.border_radius = Some(px(6.0).into());
            base.padding_top = Some(px(6.0).into());
            base.padding_bottom = Some(px(6.0).into());
            base.padding_left = Some(px(10.0).into());
            base.padding_right = Some(px(10.0).into());
        }
        "textarea" => {
            base.display = Some(Display::Flex);
            base.flex_direction = Some(FlexDirection::Column);
            base.align_items = Some(AlignItems::Start);
            base.flex_grow = Some(1.0);
            base.flex_shrink = Some(1.0);
            base.min_width = Some(px(140.0).into());
            base.min_height = Some(px(72.0).into());
            base.cursor = Some(CursorStyle::IBeam);
            base.bg = Some(rgb(0x181825));
            base.text_color = Some(rgb(0xcdd6f4));
            base.border_color = Some(rgb(0x45475a));
            base.set_border_all(px(1.0).into());
            base.border_radius = Some(px(6.0).into());
            base.padding_top = Some(px(6.0).into());
            base.padding_bottom = Some(px(6.0).into());
            base.padding_left = Some(px(10.0).into());
            base.padding_right = Some(px(10.0).into());
        }
        "select" => {
            base.display = Some(Display::Flex);
            base.flex_direction = Some(FlexDirection::Row);
            base.align_items = Some(AlignItems::Center);
            base.justify_content = Some(JustifyContent::SpaceBetween);
            base.min_width = Some(px(100.0).into());
            base.min_height = Some(px(36.0).into());
            base.cursor = Some(CursorStyle::PointingHand);
            base.bg = Some(rgb(0x181825));
            base.text_color = Some(rgb(0xcdd6f4));
            base.border_color = Some(rgb(0x45475a));
            base.set_border_all(px(1.0).into());
            base.border_radius = Some(px(6.0).into());
            base.padding_top = Some(px(6.0).into());
            base.padding_bottom = Some(px(6.0).into());
            base.padding_left = Some(px(10.0).into());
            base.padding_right = Some(px(10.0).into());
        }
        "checkbox" => {
            base.display = Some(Display::Flex);
            base.align_items = Some(AlignItems::Center);
            base.justify_content = Some(JustifyContent::Center);
            base.width = Some(gpui::Length::Definite(px(18.0).into()));
            base.height = Some(gpui::Length::Definite(px(18.0).into()));
            base.cursor = Some(CursorStyle::PointingHand);
            base.bg = Some(rgb(0x181825));
            base.text_color = Some(rgb(0x11111b));
            base.border_color = Some(rgb(0x45475a));
            base.set_border_all(px(1.0).into());
            base.border_radius = Some(px(4.0).into());
        }
        "svg" => {
            base.width = Some(gpui::Length::Definite(px(20.0).into()));
            base.height = Some(gpui::Length::Definite(px(20.0).into()));
        }
        "ul" => {
            base.display = Some(Display::Flex);
            base.flex_direction = Some(FlexDirection::Column);
        }
        _ => {}
    }
}

/// Applies a single CSS `property: value` declaration onto a [`StyleBlock`].
pub fn apply_css_declaration(block: &mut StyleBlock, prop: &str, val: &str) {
    let val = val.trim();
    match prop {
        "background-color" | "background" => {
            if let Some(c) = parse_color(val) {
                block.bg = Some(c);
            }
        }
        "color" => {
            if let Some(c) = parse_color(val) {
                block.text_color = Some(c);
            }
        }
        "border-color" => {
            if let Some(c) = parse_color(val) {
                block.border_color = Some(c);
            }
        }
        "border-width" => {
            if let Some(len) = parse_absolute_length(val) {
                block.set_border_all(len);
            }
        }
        "border-style" => {
            if val.eq_ignore_ascii_case("dashed") {
                block.border_dashed = true;
            }
        }
        "border" => {
            // Shorthand e.g. `1px solid #313244` or `none`
            if val.eq_ignore_ascii_case("none") || val == "0" {
                block.set_border_all(px(0.0).into());
            } else {
                for tok in val.split_whitespace() {
                    if tok.eq_ignore_ascii_case("dashed") {
                        block.border_dashed = true;
                    } else if tok.eq_ignore_ascii_case("solid") {
                        // default
                    } else if let Some(len) = parse_absolute_length(tok) {
                        block.set_border_all(len);
                    } else if let Some(c) = parse_color(tok) {
                        block.border_color = Some(c);
                    }
                }
            }
        }
        "border-radius" => {
            if let Some(len) = parse_absolute_length(val) {
                block.border_radius = Some(len);
            }
        }
        "padding" => {
            let parts: Vec<DefiniteLength> = val
                .split_whitespace()
                .filter_map(parse_definite_length)
                .collect();
            match parts.as_slice() {
                [a] => block.set_padding_all(*a),
                [v, h] => {
                    block.padding_top = Some(*v);
                    block.padding_bottom = Some(*v);
                    block.padding_left = Some(*h);
                    block.padding_right = Some(*h);
                }
                [t, h, b] => {
                    block.padding_top = Some(*t);
                    block.padding_left = Some(*h);
                    block.padding_right = Some(*h);
                    block.padding_bottom = Some(*b);
                }
                [t, r, b, l, ..] => {
                    block.padding_top = Some(*t);
                    block.padding_right = Some(*r);
                    block.padding_bottom = Some(*b);
                    block.padding_left = Some(*l);
                }
                [] => {}
            }
        }
        "padding-top" => {
            if let Some(v) = parse_definite_length(val) {
                block.padding_top = Some(v);
            }
        }
        "padding-right" => {
            if let Some(v) = parse_definite_length(val) {
                block.padding_right = Some(v);
            }
        }
        "padding-bottom" => {
            if let Some(v) = parse_definite_length(val) {
                block.padding_bottom = Some(v);
            }
        }
        "padding-left" => {
            if let Some(v) = parse_definite_length(val) {
                block.padding_left = Some(v);
            }
        }
        "margin" => {
            let parts: Vec<Length> = val.split_whitespace().filter_map(parse_length).collect();
            match parts.as_slice() {
                [a] => block.set_margin_all(*a),
                [v, h] => {
                    block.margin_top = Some(*v);
                    block.margin_bottom = Some(*v);
                    block.margin_left = Some(*h);
                    block.margin_right = Some(*h);
                }
                [t, h, b] => {
                    block.margin_top = Some(*t);
                    block.margin_left = Some(*h);
                    block.margin_right = Some(*h);
                    block.margin_bottom = Some(*b);
                }
                [t, r, b, l, ..] => {
                    block.margin_top = Some(*t);
                    block.margin_right = Some(*r);
                    block.margin_bottom = Some(*b);
                    block.margin_left = Some(*l);
                }
                [] => {}
            }
        }
        "margin-top" => {
            if let Some(v) = parse_length(val) {
                block.margin_top = Some(v);
            }
        }
        "margin-right" => {
            if let Some(v) = parse_length(val) {
                block.margin_right = Some(v);
            }
        }
        "margin-bottom" => {
            if let Some(v) = parse_length(val) {
                block.margin_bottom = Some(v);
            }
        }
        "margin-left" => {
            if let Some(v) = parse_length(val) {
                block.margin_left = Some(v);
            }
        }
        "font-size" => {
            if let Some(v) = parse_absolute_length(val) {
                block.font_size = Some(v);
            }
        }
        "font-weight" => {
            if let Some(w) = parse_font_weight(val) {
                block.font_weight = Some(w);
            }
        }
        "font-style" => match val.to_ascii_lowercase().as_str() {
            "italic" => block.font_style = Some(FontStyle::Italic),
            "normal" => block.font_style = Some(FontStyle::Normal),
            _ => {}
        },
        "text-align" => match val.to_ascii_lowercase().as_str() {
            "left" => block.text_align = Some(TextAlign::Left),
            "center" => block.text_align = Some(TextAlign::Center),
            "right" => block.text_align = Some(TextAlign::Right),
            _ => {}
        },
        "gap" => {
            let parts: Vec<DefiniteLength> = val
                .split_whitespace()
                .filter_map(parse_definite_length)
                .collect();
            match parts.as_slice() {
                [a] => {
                    block.gap_x = Some(*a);
                    block.gap_y = Some(*a);
                }
                [row, col, ..] => {
                    block.gap_y = Some(*row);
                    block.gap_x = Some(*col);
                }
                [] => {}
            }
        }
        "row-gap" => {
            if let Some(v) = parse_definite_length(val) {
                block.gap_y = Some(v);
            }
        }
        "column-gap" => {
            if let Some(v) = parse_definite_length(val) {
                block.gap_x = Some(v);
            }
        }
        "width" => {
            if let Some(v) = parse_length(val) {
                block.width = Some(v);
            }
        }
        "height" => {
            if let Some(v) = parse_length(val) {
                block.height = Some(v);
            }
        }
        "min-width" => {
            if let Some(v) = parse_length(val) {
                block.min_width = Some(v);
            }
        }
        "min-height" => {
            if let Some(v) = parse_length(val) {
                block.min_height = Some(v);
            }
        }
        "max-width" => {
            if let Some(v) = parse_length(val) {
                block.max_width = Some(v);
            }
        }
        "max-height" => {
            if let Some(v) = parse_length(val) {
                block.max_height = Some(v);
            }
        }
        "display" => match val.to_ascii_lowercase().as_str() {
            "flex" | "inline-flex" => block.display = Some(Display::Flex),
            "block" => block.display = Some(Display::Block),
            "grid" => block.display = Some(Display::Grid),
            "none" => block.display = Some(Display::None),
            _ => {}
        },
        "flex-direction" => match val.to_ascii_lowercase().as_str() {
            "row" => block.flex_direction = Some(FlexDirection::Row),
            "column" => block.flex_direction = Some(FlexDirection::Column),
            "row-reverse" => block.flex_direction = Some(FlexDirection::RowReverse),
            "column-reverse" => block.flex_direction = Some(FlexDirection::ColumnReverse),
            _ => {}
        },
        "flex-wrap" => match val.to_ascii_lowercase().as_str() {
            "wrap" => block.flex_wrap = Some(FlexWrap::Wrap),
            "nowrap" => block.flex_wrap = Some(FlexWrap::NoWrap),
            "wrap-reverse" => block.flex_wrap = Some(FlexWrap::WrapReverse),
            _ => {}
        },
        "flex" => match val.to_ascii_lowercase().as_str() {
            "1" => {
                block.flex_grow = Some(1.0);
                block.flex_shrink = Some(1.0);
                block.flex_basis = Some(relative(0.0).into());
            }
            "auto" => {
                block.flex_grow = Some(1.0);
                block.flex_shrink = Some(1.0);
                block.flex_basis = Some(Length::Auto);
            }
            "none" => {
                block.flex_grow = Some(0.0);
                block.flex_shrink = Some(0.0);
                block.flex_basis = Some(Length::Auto);
            }
            _ => {
                if let Ok(g) = val.parse::<f32>() {
                    block.flex_grow = Some(g);
                }
            }
        },
        "flex-grow" => {
            if let Ok(g) = val.parse::<f32>() {
                block.flex_grow = Some(g);
            }
        }
        "flex-shrink" => {
            if let Ok(s) = val.parse::<f32>() {
                block.flex_shrink = Some(s);
            }
        }
        "align-items" => match val.to_ascii_lowercase().as_str() {
            "center" => block.align_items = Some(AlignItems::Center),
            "flex-start" | "start" => block.align_items = Some(AlignItems::FlexStart),
            "flex-end" | "end" => block.align_items = Some(AlignItems::FlexEnd),
            "stretch" => block.align_items = Some(AlignItems::Stretch),
            "baseline" => block.align_items = Some(AlignItems::Baseline),
            _ => {}
        },
        "justify-content" => match val.to_ascii_lowercase().as_str() {
            "center" => block.justify_content = Some(JustifyContent::Center),
            "space-between" | "between" => block.justify_content = Some(JustifyContent::SpaceBetween),
            "space-around" | "around" => block.justify_content = Some(JustifyContent::SpaceAround),
            "space-evenly" | "evenly" => block.justify_content = Some(JustifyContent::SpaceEvenly),
            "flex-start" | "start" => block.justify_content = Some(JustifyContent::FlexStart),
            "flex-end" | "end" => block.justify_content = Some(JustifyContent::FlexEnd),
            _ => {}
        },
        "cursor" => match val.to_ascii_lowercase().as_str() {
            "pointer" => block.cursor = Some(CursorStyle::PointingHand),
            "text" => block.cursor = Some(CursorStyle::IBeam),
            "default" => block.cursor = Some(CursorStyle::Arrow),
            "not-allowed" => block.cursor = Some(CursorStyle::OperationNotAllowed),
            _ => {}
        },
        "opacity" => {
            if let Ok(op) = val.parse::<f32>() {
                block.opacity = Some(op.clamp(0.0, 1.0));
            }
        }
        "overflow" => {
            if let Some(o) = parse_overflow(val) {
                block.overflow_x = Some(o);
                block.overflow_y = Some(o);
            }
        }
        "overflow-x" => {
            if let Some(o) = parse_overflow(val) {
                block.overflow_x = Some(o);
            }
        }
        "overflow-y" => {
            if let Some(o) = parse_overflow(val) {
                block.overflow_y = Some(o);
            }
        }
        _ => {}
    }
}

/// Applies a single Tailwind utility class onto a [`StyleBlock`].
/// Returns `true` if recognized as a Tailwind utility.
pub fn apply_tailwind_class(block: &mut StyleBlock, class: &str) -> bool {
    match class {
        // Display & flex
        "flex" | "inline-flex" => block.display = Some(Display::Flex),
        "block" => block.display = Some(Display::Block),
        "grid" => block.display = Some(Display::Grid),
        "hidden" => block.display = Some(Display::None),

        "flex-col" => block.flex_direction = Some(FlexDirection::Column),
        "flex-col-reverse" => block.flex_direction = Some(FlexDirection::ColumnReverse),
        "flex-row" => block.flex_direction = Some(FlexDirection::Row),
        "flex-row-reverse" => block.flex_direction = Some(FlexDirection::RowReverse),

        "flex-wrap" => block.flex_wrap = Some(FlexWrap::Wrap),
        "flex-nowrap" => block.flex_wrap = Some(FlexWrap::NoWrap),
        "flex-wrap-reverse" => block.flex_wrap = Some(FlexWrap::WrapReverse),

        "flex-1" => {
            block.flex_grow = Some(1.0);
            block.flex_shrink = Some(1.0);
            block.flex_basis = Some(relative(0.0).into());
        }
        "flex-auto" => {
            block.flex_grow = Some(1.0);
            block.flex_shrink = Some(1.0);
            block.flex_basis = Some(Length::Auto);
        }
        "flex-initial" => {
            block.flex_grow = Some(0.0);
            block.flex_shrink = Some(1.0);
            block.flex_basis = Some(Length::Auto);
        }
        "flex-none" => {
            block.flex_grow = Some(0.0);
            block.flex_shrink = Some(0.0);
            block.flex_basis = Some(Length::Auto);
        }
        "grow" | "flex-grow" => block.flex_grow = Some(1.0),
        "grow-0" | "flex-grow-0" => block.flex_grow = Some(0.0),
        "shrink" | "flex-shrink" => block.flex_shrink = Some(1.0),
        "shrink-0" | "flex-shrink-0" => block.flex_shrink = Some(0.0),

        // Alignment
        "items-start" => block.align_items = Some(AlignItems::FlexStart),
        "items-end" => block.align_items = Some(AlignItems::FlexEnd),
        "items-center" => block.align_items = Some(AlignItems::Center),
        "items-baseline" => block.align_items = Some(AlignItems::Baseline),
        "items-stretch" => block.align_items = Some(AlignItems::Stretch),

        "self-start" => block.align_self = Some(AlignSelf::FlexStart),
        "self-end" => block.align_self = Some(AlignSelf::FlexEnd),
        "self-center" => block.align_self = Some(AlignSelf::Center),
        "self-stretch" => block.align_self = Some(AlignSelf::Stretch),

        "justify-start" => block.justify_content = Some(JustifyContent::FlexStart),
        "justify-end" => block.justify_content = Some(JustifyContent::FlexEnd),
        "justify-center" => block.justify_content = Some(JustifyContent::Center),
        "justify-between" => block.justify_content = Some(JustifyContent::SpaceBetween),
        "justify-around" => block.justify_content = Some(JustifyContent::SpaceAround),
        "justify-evenly" => block.justify_content = Some(JustifyContent::SpaceEvenly),

        // Typography sizes
        "text-xs" => block.font_size = Some(rems(0.75).into()),
        "text-sm" => block.font_size = Some(rems(0.875).into()),
        "text-base" => block.font_size = Some(rems(1.0).into()),
        "text-lg" => block.font_size = Some(rems(1.125).into()),
        "text-xl" => block.font_size = Some(rems(1.25).into()),
        "text-2xl" => block.font_size = Some(rems(1.5).into()),
        "text-3xl" => block.font_size = Some(rems(1.875).into()),
        "text-4xl" => block.font_size = Some(rems(2.25).into()),

        // Font weights & decoration
        "font-thin" => block.font_weight = Some(FontWeight::THIN),
        "font-extralight" => block.font_weight = Some(FontWeight::EXTRA_LIGHT),
        "font-light" => block.font_weight = Some(FontWeight::LIGHT),
        "font-normal" => block.font_weight = Some(FontWeight::NORMAL),
        "font-medium" => block.font_weight = Some(FontWeight::MEDIUM),
        "font-semibold" => block.font_weight = Some(FontWeight::SEMIBOLD),
        "font-bold" => block.font_weight = Some(FontWeight::BOLD),
        "font-extrabold" => block.font_weight = Some(FontWeight::EXTRA_BOLD),
        "font-black" => block.font_weight = Some(FontWeight::BLACK),

        "italic" => block.font_style = Some(FontStyle::Italic),
        "not-italic" => block.font_style = Some(FontStyle::Normal),
        "underline" => block.underline = Some(true),
        "line-through" => block.line_through = Some(true),
        "text-left" => block.text_align = Some(TextAlign::Left),
        "text-center" => block.text_align = Some(TextAlign::Center),
        "text-right" => block.text_align = Some(TextAlign::Right),
        "whitespace-nowrap" => block.nowrap = Some(true),
        "truncate" => block.truncate = true,

        // Borders & rounding
        "border" => block.set_border_all(px(1.0).into()),
        "border-0" => block.set_border_all(px(0.0).into()),
        "border-2" => block.set_border_all(px(2.0).into()),
        "border-4" => block.set_border_all(px(4.0).into()),
        "border-8" => block.set_border_all(px(8.0).into()),
        "border-t" => block.border_top = Some(px(1.0).into()),
        "border-r" => block.border_right = Some(px(1.0).into()),
        "border-b" => block.border_bottom = Some(px(1.0).into()),
        "border-l" => block.border_left = Some(px(1.0).into()),
        "border-dashed" => block.border_dashed = true,

        "rounded-none" => block.border_radius = Some(px(0.0).into()),
        "rounded-sm" => block.border_radius = Some(px(2.0).into()),
        "rounded" => block.border_radius = Some(px(4.0).into()),
        "rounded-md" => block.border_radius = Some(px(6.0).into()),
        "rounded-lg" => block.border_radius = Some(px(8.0).into()),
        "rounded-xl" => block.border_radius = Some(px(12.0).into()),
        "rounded-2xl" => block.border_radius = Some(px(16.0).into()),
        "rounded-3xl" => block.border_radius = Some(px(24.0).into()),
        "rounded-full" => block.border_radius = Some(px(9999.0).into()),

        // Cursor & overflow
        "cursor-pointer" => block.cursor = Some(CursorStyle::PointingHand),
        "cursor-text" => block.cursor = Some(CursorStyle::IBeam),
        "cursor-default" => block.cursor = Some(CursorStyle::Arrow),
        "cursor-not-allowed" => block.cursor = Some(CursorStyle::OperationNotAllowed),

        "overflow-hidden" => {
            block.overflow_x = Some(Overflow::Hidden);
            block.overflow_y = Some(Overflow::Hidden);
        }
        "overflow-scroll" | "overflow-auto" => {
            block.overflow_x = Some(Overflow::Scroll);
            block.overflow_y = Some(Overflow::Scroll);
        }
        "overflow-y-scroll" | "overflow-y-auto" => block.overflow_y = Some(Overflow::Scroll),
        "overflow-x-scroll" | "overflow-x-auto" => block.overflow_x = Some(Overflow::Scroll),
        "overflow-y-hidden" => block.overflow_y = Some(Overflow::Hidden),
        "overflow-x-hidden" => block.overflow_x = Some(Overflow::Hidden),

        _ => return apply_tailwind_prefixed(block, class),
    }
    true
}

fn apply_tailwind_prefixed(block: &mut StyleBlock, class: &str) -> bool {
    // Gap
    if let Some(rest) = class.strip_prefix("gap-x-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.gap_x = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("gap-y-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.gap_y = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("gap-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.gap_x = Some(v);
            block.gap_y = Some(v);
            return true;
        }
    }

    // Padding
    if let Some(rest) = class.strip_prefix("px-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.padding_left = Some(v);
            block.padding_right = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("py-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.padding_top = Some(v);
            block.padding_bottom = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("pt-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.padding_top = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("pr-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.padding_right = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("pb-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.padding_bottom = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("pl-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.padding_left = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("p-") {
        if let Some(v) = parse_tw_spacing_definite(rest) {
            block.set_padding_all(v);
            return true;
        }
    }

    // Margin
    if let Some(rest) = class.strip_prefix("mx-") {
        if let Some(v) = parse_tw_length(rest) {
            block.margin_left = Some(v);
            block.margin_right = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("my-") {
        if let Some(v) = parse_tw_length(rest) {
            block.margin_top = Some(v);
            block.margin_bottom = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("mt-") {
        if let Some(v) = parse_tw_length(rest) {
            block.margin_top = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("mr-") {
        if let Some(v) = parse_tw_length(rest) {
            block.margin_right = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("mb-") {
        if let Some(v) = parse_tw_length(rest) {
            block.margin_bottom = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("ml-") {
        if let Some(v) = parse_tw_length(rest) {
            block.margin_left = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("m-") {
        if let Some(v) = parse_tw_length(rest) {
            block.set_margin_all(v);
            return true;
        }
    }

    // Width & Height
    if let Some(rest) = class.strip_prefix("min-w-") {
        if let Some(v) = parse_tw_length(rest) {
            block.min_width = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("max-w-") {
        if let Some(v) = parse_tw_max_width(rest) {
            block.max_width = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("w-") {
        if let Some(v) = parse_tw_length(rest) {
            block.width = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("min-h-") {
        if let Some(v) = parse_tw_length(rest) {
            block.min_height = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("max-h-") {
        if let Some(v) = parse_tw_length(rest) {
            block.max_height = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("h-") {
        if let Some(v) = parse_tw_length(rest) {
            block.height = Some(v);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("size-") {
        if let Some(v) = parse_tw_length(rest) {
            block.width = Some(v);
            block.height = Some(v);
            return true;
        }
    }

    // Opacity
    if let Some(rest) = class.strip_prefix("opacity-") {
        if let Ok(n) = rest.parse::<f32>() {
            block.opacity = Some((n / 100.0).clamp(0.0, 1.0));
            return true;
        }
    }

    // Colors: bg-*, text-*, border-*
    if let Some(rest) = class.strip_prefix("bg-") {
        if let Some(c) = parse_tw_color(rest) {
            block.bg = Some(c);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("text-") {
        if let Some(inner) = strip_arbitrary(rest) {
            if let Some(len) = parse_absolute_length(inner) {
                block.font_size = Some(len);
                return true;
            }
        }
        if let Some(c) = parse_tw_color(rest) {
            block.text_color = Some(c);
            return true;
        }
    } else if let Some(rest) = class.strip_prefix("border-") {
        if let Some(c) = parse_tw_color(rest) {
            block.border_color = Some(c);
            return true;
        }
    }

    false
}

fn strip_arbitrary(s: &str) -> Option<&str> {
    s.strip_prefix('[')?.strip_suffix(']')
}

fn parse_tw_spacing_px(token: &str) -> Option<f32> {
    if token == "px" {
        return Some(1.0);
    }
    if let Some(inner) = strip_arbitrary(token) {
        return parse_px_f32(inner);
    }
    token.parse::<f32>().ok().map(|n| n * 4.0)
}

fn parse_tw_spacing_definite(token: &str) -> Option<DefiniteLength> {
    if let Some(inner) = strip_arbitrary(token) {
        return parse_definite_length(inner);
    }
    parse_tw_spacing_px(token).map(|p| px(p).into())
}

fn parse_tw_length(token: &str) -> Option<Length> {
    match token {
        "full" | "screen" => Some(relative(1.0).into()),
        "auto" => Some(Length::Auto),
        "1/2" => Some(relative(0.5).into()),
        "1/3" => Some(relative(1.0 / 3.0).into()),
        "2/3" => Some(relative(2.0 / 3.0).into()),
        "1/4" => Some(relative(0.25).into()),
        "3/4" => Some(relative(0.75).into()),
        _ => {
            if let Some(inner) = strip_arbitrary(token) {
                parse_length(inner)
            } else {
                parse_tw_spacing_px(token).map(|p| px(p).into())
            }
        }
    }
}

fn parse_tw_max_width(token: &str) -> Option<Length> {
    match token {
        "xs" => Some(px(320.0).into()),
        "sm" => Some(px(384.0).into()),
        "md" => Some(px(448.0).into()),
        "lg" => Some(px(512.0).into()),
        "xl" => Some(px(576.0).into()),
        "2xl" => Some(px(672.0).into()),
        "3xl" => Some(px(768.0).into()),
        "4xl" => Some(px(896.0).into()),
        _ => parse_tw_length(token),
    }
}

fn parse_px_f32(val: &str) -> Option<f32> {
    let val = val.trim();
    if val == "0" {
        return Some(0.0);
    }
    if let Some(n) = val.strip_suffix("px") {
        n.trim().parse::<f32>().ok()
    } else if let Some(n) = val.strip_suffix("rem") {
        n.trim().parse::<f32>().ok().map(|r| r * 16.0)
    } else if let Some(n) = val.strip_suffix("em") {
        n.trim().parse::<f32>().ok().map(|r| r * 16.0)
    } else {
        None
    }
}

pub fn parse_absolute_length(val: &str) -> Option<AbsoluteLength> {
    let val = val.trim();
    if val == "0" {
        return Some(px(0.0).into());
    }
    if let Some(n) = val.strip_suffix("px") {
        n.trim().parse::<f32>().ok().map(|v| px(v).into())
    } else if let Some(n) = val.strip_suffix("rem") {
        n.trim().parse::<f32>().ok().map(|v| rems(v).into())
    } else if let Some(n) = val.strip_suffix("em") {
        n.trim().parse::<f32>().ok().map(|v| rems(v).into())
    } else {
        None
    }
}

pub fn parse_definite_length(val: &str) -> Option<DefiniteLength> {
    let val = val.trim();
    if let Some(pct) = val.strip_suffix('%') {
        return pct
            .trim()
            .parse::<f32>()
            .ok()
            .map(|p| relative(p / 100.0).into());
    }
    parse_absolute_length(val).map(DefiniteLength::Absolute)
}

pub fn parse_length(val: &str) -> Option<Length> {
    let val = val.trim();
    if val.eq_ignore_ascii_case("auto") {
        return Some(Length::Auto);
    }
    parse_definite_length(val).map(Length::Definite)
}

fn parse_font_weight(val: &str) -> Option<FontWeight> {
    match val.to_ascii_lowercase().as_str() {
        "thin" | "100" => Some(FontWeight::THIN),
        "extralight" | "200" => Some(FontWeight::EXTRA_LIGHT),
        "light" | "300" => Some(FontWeight::LIGHT),
        "normal" | "regular" | "400" => Some(FontWeight::NORMAL),
        "medium" | "500" => Some(FontWeight::MEDIUM),
        "semibold" | "600" => Some(FontWeight::SEMIBOLD),
        "bold" | "700" => Some(FontWeight::BOLD),
        "extrabold" | "800" => Some(FontWeight::EXTRA_BOLD),
        "black" | "900" => Some(FontWeight::BLACK),
        _ => val.parse::<f32>().ok().map(FontWeight),
    }
}

fn parse_overflow(val: &str) -> Option<Overflow> {
    match val.to_ascii_lowercase().as_str() {
        "hidden" => Some(Overflow::Hidden),
        "scroll" | "auto" => Some(Overflow::Scroll),
        "visible" => Some(Overflow::Visible),
        _ => None,
    }
}

/// Parses CSS hex (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`), `rgb(...)`, `rgba(...)`,
/// or common named colors.
pub fn parse_color(val: &str) -> Option<Rgba> {
    let val = val.trim();
    if let Some(hex) = val.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    if let Some(inner) = val.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3 {
            let r = parts[0].trim().parse::<u8>().ok()? as f32 / 255.0;
            let g = parts[1].trim().parse::<u8>().ok()? as f32 / 255.0;
            let b = parts[2].trim().parse::<u8>().ok()? as f32 / 255.0;
            return Some(Rgba { r, g, b, a: 1.0 });
        }
    }
    if let Some(inner) = val.strip_prefix("rgba(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 4 {
            let r = parts[0].trim().parse::<u8>().ok()? as f32 / 255.0;
            let g = parts[1].trim().parse::<u8>().ok()? as f32 / 255.0;
            let b = parts[2].trim().parse::<u8>().ok()? as f32 / 255.0;
            let a = parts[3].trim().parse::<f32>().ok()?.clamp(0.0, 1.0);
            return Some(Rgba { r, g, b, a });
        }
    }

    match val.to_ascii_lowercase().as_str() {
        "transparent" => Some(rgba(0x00000000)),
        "white" => Some(rgb(0xffffff)),
        "black" => Some(rgb(0x000000)),
        "red" => Some(rgb(0xef4444)),
        "green" => Some(rgb(0x22c55e)),
        "blue" => Some(rgb(0x3b82f6)),
        "yellow" => Some(rgb(0xeab308)),
        "orange" => Some(rgb(0xf97316)),
        "purple" => Some(rgb(0xa855f7)),
        "pink" => Some(rgb(0xec4899)),
        "cyan" => Some(rgb(0x06b6d4)),
        "gray" | "grey" => Some(rgb(0x6b7280)),
        _ => None,
    }
}

fn parse_hex_color(hex: &str) -> Option<Rgba> {
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(rgb(((r as u32) << 16) | ((g as u32) << 8) | (b as u32)))
        }
        4 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let a = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
            Some(rgba(
                ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32),
            ))
        }
        6 => u32::from_str_radix(hex, 16).ok().map(rgb),
        8 => u32::from_str_radix(hex, 16).ok().map(rgba),
        _ => None,
    }
}

/// Parses Tailwind color tokens (`white`, `black`, `transparent`, `slate-800`, `[#1e1e2e]`,
/// and optional `/opacity` like `blue-500/50`).
pub fn parse_tw_color(token: &str) -> Option<Rgba> {
    let (color_part, alpha_opt) = match token.split_once('/') {
        Some((c, a)) => {
            let alpha = a.parse::<f32>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0));
            (c, alpha)
        }
        None => (token, None),
    };

    let base = if let Some(inner) = strip_arbitrary(color_part) {
        parse_color(inner)?
    } else {
        match color_part {
            "white" => rgb(0xffffff),
            "black" => rgb(0x000000),
            "transparent" => rgba(0x00000000),
            _ => {
                let (family, shade) = color_part.rsplit_once('-')?;
                rgb(tailwind_palette_hex(family, shade)?)
            }
        }
    };

    Some(match alpha_opt {
        Some(a) => base.alpha(a),
        None => base,
    })
}

fn tailwind_palette_hex(family: &str, shade: &str) -> Option<u32> {
    let idx = match shade {
        "50" => 0,
        "100" => 1,
        "200" => 2,
        "300" => 3,
        "400" => 4,
        "500" => 5,
        "600" => 6,
        "700" => 7,
        "800" => 8,
        "900" => 9,
        "950" => 10,
        _ => return None,
    };

    let palette: [u32; 11] = match family {
        "slate" => [
            0xf8fafc, 0xf1f5f9, 0xe2e8f0, 0xcbd5e1, 0x94a3b8, 0x64748b, 0x475569, 0x334155,
            0x1e293b, 0x0f172a, 0x020617,
        ],
        "gray" | "grey" => [
            0xf9fafb, 0xf3f4f6, 0xe5e7eb, 0xd1d5db, 0x9ca3af, 0x6b7280, 0x4b5563, 0x374151,
            0x1f2937, 0x111827, 0x030712,
        ],
        "zinc" => [
            0xfafafa, 0xf4f4f5, 0xe4e4e7, 0xd4d4d8, 0xa1a1aa, 0x71717a, 0x52525b, 0x3f3f46,
            0x27272a, 0x18181b, 0x09090b,
        ],
        "neutral" => [
            0xfafafa, 0xf5f5f5, 0xe5e5e5, 0xd4d4d4, 0xa3a3a3, 0x737373, 0x525252, 0x404040,
            0x262626, 0x171717, 0x0a0a0a,
        ],
        "stone" => [
            0xfafaf9, 0xf5f5f4, 0xe7e5e4, 0xd6d3d1, 0xa8a29e, 0x78716c, 0x57534e, 0x44403c,
            0x292524, 0x1c1917, 0x0c0a09,
        ],
        "red" => [
            0xfef2f2, 0xfee2e2, 0xfecaca, 0xfca5a5, 0xf87171, 0xef4444, 0xdc2626, 0xb91c1c,
            0x991b1b, 0x7f1d1d, 0x450a0a,
        ],
        "orange" => [
            0xfff7ed, 0xffedd5, 0xfed7aa, 0xfdba74, 0xfb923c, 0xf97316, 0xea580c, 0xc2410c,
            0x9a3412, 0x7c2d12, 0x431407,
        ],
        "amber" => [
            0xfffbeb, 0xfef3c7, 0xfde68a, 0xfcd34d, 0xfbbf24, 0xf59e0b, 0xd97706, 0xb45309,
            0x92400e, 0x78350f, 0x451a03,
        ],
        "yellow" => [
            0xfefce8, 0xfef9c3, 0xfef08a, 0xfde047, 0xfacc15, 0xeab308, 0xca8a04, 0xa16207,
            0x854d0e, 0x713f12, 0x422006,
        ],
        "lime" => [
            0xf7fee7, 0xecfccb, 0xd9f99d, 0xbef264, 0xa3e635, 0x84cc16, 0x65a30d, 0x4d7c0f,
            0x3f6212, 0x365314, 0x1a2e05,
        ],
        "green" => [
            0xf0fdf4, 0xdcfce7, 0xbbf7d0, 0x86efac, 0x4ade80, 0x22c55e, 0x16a34a, 0x15803d,
            0x166534, 0x14532d, 0x052e16,
        ],
        "emerald" => [
            0xecfdf5, 0xd1fae5, 0xa7f3d0, 0x6ee7b7, 0x34d399, 0x10b981, 0x059669, 0x047857,
            0x065f46, 0x064e3b, 0x022c22,
        ],
        "teal" => [
            0xf0fdfa, 0xccfbf1, 0x99f6e4, 0x5eead4, 0x2dd4bf, 0x14b8a6, 0x0d9488, 0x0f766e,
            0x115e59, 0x134e4a, 0x042f2e,
        ],
        "cyan" => [
            0xecfeff, 0xcffafe, 0xa5f3fc, 0x67e8f9, 0x22d3ee, 0x06b6d4, 0x0891b2, 0x0e7490,
            0x155e75, 0x164e63, 0x083344,
        ],
        "sky" => [
            0xf0f9ff, 0xe0f2fe, 0xbae6fd, 0x7dd3fc, 0x38bdf8, 0x0ea5e9, 0x0284c7, 0x0369a1,
            0x075985, 0x0c4a6e, 0x082f49,
        ],
        "blue" => [
            0xeff6ff, 0xdbeafe, 0xbfdbfe, 0x93c5fd, 0x60a5fa, 0x3b82f6, 0x2563eb, 0x1d4ed8,
            0x1e40af, 0x1e3a8a, 0x172554,
        ],
        "indigo" => [
            0xeef2ff, 0xe0e7ff, 0xc7d2fe, 0xa5b4fc, 0x818cf8, 0x6366f1, 0x4f46e5, 0x4338ca,
            0x3730a3, 0x312e81, 0x1e1b4b,
        ],
        "violet" => [
            0xf5f3ff, 0xede9fe, 0xddd6fe, 0xc4b5fd, 0xa78bfa, 0x8b5cf6, 0x7c3aed, 0x6d28d9,
            0x5b21b6, 0x4c1d95, 0x2e1065,
        ],
        "purple" => [
            0xfaf5ff, 0xf3e8ff, 0xe9d5ff, 0xd8b4fe, 0xc084fc, 0xa855f7, 0x9333ea, 0x7e22ce,
            0x6b21a8, 0x581c87, 0x3b0764,
        ],
        "fuchsia" => [
            0xfdf4ff, 0xfae8ff, 0xf5d0fe, 0xf0abfc, 0xe879f9, 0xd946ef, 0xc026d3, 0xa21caf,
            0x86198f, 0x701a75, 0x4a044e,
        ],
        "pink" => [
            0xfdf2f8, 0xfce7f3, 0xfbcfe8, 0xf9a8d4, 0xf472b6, 0xec4899, 0xdb2777, 0xbe185d,
            0x9d174d, 0x831843, 0x500724,
        ],
        "rose" => [
            0xfff1f2, 0xffe4e6, 0xfecdd3, 0xfda4af, 0xfb7185, 0xf43f5e, 0xe11d48, 0xbe123c,
            0x9f1239, 0x881337, 0x4c0519,
        ],
        _ => return None,
    };

    Some(palette[idx])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_selector_matching_including_scoped_hover() {
        let sel1 = CssSelector::parse(".btn.jui-abc123").unwrap();
        assert!(!sel1.hover);
        assert!(sel1.matches("button", &["btn".into(), "jui-abc123".into()]));
        assert!(!sel1.matches("button", &["btn".into()]));

        // Scope before :hover
        let sel2 = CssSelector::parse(".btn.jui-abc123:hover").unwrap();
        assert!(sel2.hover);
        assert!(sel2.matches("button", &["btn".into(), "jui-abc123".into()]));

        // Scope after :hover
        let sel3 = CssSelector::parse(".btn:hover.jui-abc123").unwrap();
        assert!(sel3.hover);
        assert!(sel3.matches("button", &["btn".into(), "jui-abc123".into()]));

        // Tag + class
        let sel4 = CssSelector::parse("button.primary").unwrap();
        assert!(sel4.matches("button", &["primary".into()]));
        assert!(!sel4.matches("div", &["primary".into()]));
    }

    #[test]
    fn resolve_css_rules_and_hover_override_order() {
        let rules = vec![
            CssRule::parse(
                ".btn.jui-1",
                "background-color: #313244; color: #cdd6f4; padding: 8px 14px; border-radius: 8px;",
            ),
            CssRule::parse(".btn.jui-1:hover", "background-color: #45475a;"),
            CssRule::parse(
                ".btn-primary.jui-1",
                "background-color: #89b4fa; color: #11111b;",
            ),
            CssRule::parse(".btn-primary.jui-1:hover", "background-color: #b4befe;"),
        ];

        let classes = vec!["btn".into(), "btn-primary".into(), "jui-1".into()];
        let resolved = resolve_element_style("button", &classes, None, &rules, false);

        assert_eq!(resolved.base.bg, Some(rgb(0x89b4fa)));
        assert_eq!(resolved.base.text_color, Some(rgb(0x11111b)));
        assert_eq!(resolved.base.padding_top, Some(px(8.0).into()));
        assert_eq!(resolved.base.padding_left, Some(px(14.0).into()));
        assert_eq!(resolved.base.border_radius, Some(px(8.0).into()));
        assert_eq!(resolved.hover.bg, Some(rgb(0xb4befe)));
    }

    #[test]
    fn parse_tailwind_utilities_and_inline_override() {
        let classes: Vec<String> = "flex flex-col items-center justify-between gap-4 p-6 w-full h-full text-2xl font-bold rounded-xl bg-slate-800 text-white cursor-pointer"
            .split_whitespace()
            .map(str::to_owned)
            .collect();

        let resolved =
            resolve_element_style("div", &classes, Some("color: #ff00aa; padding: 10px;"), &[], false);

        assert_eq!(resolved.base.display, Some(Display::Flex));
        assert_eq!(resolved.base.flex_direction, Some(FlexDirection::Column));
        assert_eq!(resolved.base.align_items, Some(AlignItems::Center));
        assert_eq!(resolved.base.justify_content, Some(JustifyContent::SpaceBetween));
        assert_eq!(resolved.base.gap_x, Some(px(16.0).into()));
        assert_eq!(resolved.base.width, Some(relative(1.0).into()));
        assert_eq!(resolved.base.height, Some(relative(1.0).into()));
        assert_eq!(resolved.base.font_size, Some(rems(1.5).into()));
        assert_eq!(resolved.base.font_weight, Some(FontWeight::BOLD));
        assert_eq!(resolved.base.border_radius, Some(px(12.0).into()));
        assert_eq!(resolved.base.bg, Some(rgb(0x1e293b)));
        assert_eq!(resolved.base.cursor, Some(CursorStyle::PointingHand));
        // Inline style overrides Tailwind
        assert_eq!(resolved.base.text_color, Some(rgb(0xff00aa)));
        assert_eq!(resolved.base.padding_top, Some(px(10.0).into()));
    }
    #[test]
    fn css_focus_selector_tailwind_focus_and_scroll_min_size_utilities() {
        let sel_focus = CssSelector::parse(".btn.jui-1:focus").unwrap();
        assert!(sel_focus.focus);
        assert!(!sel_focus.hover);
        assert!(sel_focus.matches("button", &["btn".into(), "jui-1".into()]));
        assert!(!sel_focus.matches_state("button", &["btn".into(), "jui-1".into()], false));
        assert!(sel_focus.matches_state("button", &["btn".into(), "jui-1".into()], true));

        let rules = vec![
            CssRule::parse(".btn.jui-1", "background-color: #313244;"),
            CssRule::parse(".btn.jui-1:focus", "background-color: #89b4fa; border-color: #b4befe;"),
            CssRule::parse(".btn.jui-1:hover", "background-color: #45475a;"),
            CssRule::parse(".btn.jui-1:hover:focus", "background-color: #f38ba8;"),
        ];
        let classes = vec!["btn".into(), "jui-1".into()];

        let unfocused = resolve_element_style("button", &classes, None, &rules, false);
        assert_eq!(unfocused.base.bg, Some(rgb(0x313244)));
        assert_eq!(unfocused.hover.bg, Some(rgb(0x45475a)));

        let focused = resolve_element_style("button", &classes, None, &rules, true);
        assert_eq!(focused.base.bg, Some(rgb(0x89b4fa)));
        assert_eq!(focused.base.border_color, Some(rgb(0xb4befe)));
        assert_eq!(focused.hover.bg, Some(rgb(0xf38ba8)));

        // Tailwind focus: variant and min-h-0 / min-w-0 / overflow utilities.
        let tw: Vec<String> =
            "flex flex-col min-h-0 min-w-0 h-64 overflow-y-auto bg-slate-800 focus:bg-blue-500"
                .split_whitespace()
                .map(str::to_owned)
                .collect();
        let unfocused_tw = resolve_element_style("div", &tw, None, &[], false);
        assert_eq!(unfocused_tw.base.min_height, Some(px(0.0).into()));
        assert_eq!(unfocused_tw.base.min_width, Some(px(0.0).into()));
        assert_eq!(unfocused_tw.base.overflow_y, Some(Overflow::Scroll));
        assert_eq!(unfocused_tw.base.bg, Some(rgb(0x1e293b)));

        let focused_tw = resolve_element_style("div", &tw, None, &[], true);
        assert_eq!(focused_tw.base.bg, Some(rgb(0x3b82f6)));

        // CSS overflow-y: auto maps to Overflow::Scroll.
        let rules_overflow = vec![CssRule::parse(".list", "overflow-y: auto;")];
        let resolved = resolve_element_style(
            "div",
            &["list".into()],
            None,
            &rules_overflow,
            false,
        );
        assert_eq!(resolved.base.overflow_y, Some(Overflow::Scroll));
    }

    #[test]
    fn css_disabled_selector_and_tailwind_disabled_variant() {
        let sel_disabled = CssSelector::parse(".btn.jui-1:disabled").unwrap();
        assert!(sel_disabled.disabled);
        let classes = vec!["btn".to_string(), "jui-1".to_string()];
        assert!(!sel_disabled.matches_state_with_disabled("button", &classes, false, false));
        assert!(sel_disabled.matches_state_with_disabled("button", &classes, false, true));

        let rules = vec![
            CssRule::parse(".btn.jui-1", "background-color: #313244;"),
            CssRule::parse(".btn.jui-1:disabled", "background-color: #585b70;"),
        ];
        let enabled = resolve_element_style_with_state(
            "button",
            &classes,
            None,
            &rules,
            false,
            false,
        );
        assert_eq!(enabled.base.bg, Some(rgb(0x313244)));
        let disabled = resolve_element_style_with_state(
            "button",
            &classes,
            None,
            &rules,
            false,
            true,
        );
        assert_eq!(disabled.base.bg, Some(rgb(0x585b70)));

        let tw = vec![
            "bg-slate-800".to_string(),
            "disabled:bg-red-500".to_string(),
        ];
        let enabled_tw = resolve_element_style_with_state(
            "button",
            &tw,
            None,
            &[],
            false,
            false,
        );
        assert_eq!(enabled_tw.base.bg, Some(rgb(0x1e293b)));
        let disabled_tw = resolve_element_style_with_state(
            "button",
            &tw,
            None,
            &[],
            false,
            true,
        );
        assert_eq!(disabled_tw.base.bg, Some(rgb(0xef4444)));
    }
}
