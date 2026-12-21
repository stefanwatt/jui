//! Static asset path resolution for `<img src="...">`, `<svg src="...">`, etc.
//!
//! The CLI passes the resolved project assets root via the `JUI_ASSETS_DIR` environment
//! variable for both `jui run` and `jui dev`.

use std::env;
use std::path::{Path, PathBuf};

/// Returns the assets root configured through `JUI_ASSETS_DIR`, if any.
pub fn assets_root() -> Option<PathBuf> {
    env::var_os("JUI_ASSETS_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Resolves an asset `src` against `JUI_ASSETS_DIR` when relative.
///
/// Absolute paths are returned unchanged. If `JUI_ASSETS_DIR` is unset or empty,
/// relative paths are returned as-is (resolved by the caller's working directory).
pub fn resolve_asset_path(src: &str) -> PathBuf {
    resolve_asset_path_with_root(assets_root().as_deref(), src)
}

/// Pure helper equivalent to [`resolve_asset_path`] with an explicit optional assets root.
pub fn resolve_asset_path_with_root(root: Option<&Path>, src: &str) -> PathBuf {
    let path = Path::new(src);
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(root) = root {
        root.join(path)
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_paths_against_assets_root() {
        let root = Path::new("/proj/assets");
        assert_eq!(
            resolve_asset_path_with_root(Some(root), "icons/logo.png"),
            PathBuf::from("/proj/assets/icons/logo.png")
        );
        assert_eq!(
            resolve_asset_path_with_root(Some(root), "icons/check.svg"),
            PathBuf::from("/proj/assets/icons/check.svg")
        );
        assert_eq!(
            resolve_asset_path_with_root(Some(root), "/abs/icon.png"),
            PathBuf::from("/abs/icon.png")
        );
        assert_eq!(
            resolve_asset_path_with_root(None, "icons/logo.png"),
            PathBuf::from("icons/logo.png")
        );
    }

    #[test]
    fn dom_arena_css_rules_stay_bounded_across_20_style_hash_reloads() {
        use crate::dom::DomArena;
        use crate::protocol::{
            decode_commands, OP_CLEAR_CSS_RULES, OP_REGISTER_CSS_RULE,
        };

        let mut arena = DomArena::new();
        for generation in 0..20u32 {
            // Mirrors DevSession.reload: emit CLEAR_CSS_RULES before registering the
            // new generation's scoped style rules.
            let selector = format!(".card.jui-h{generation:04x}");
            let props = "color: #cdd6f4; padding: 8px;";
            let mut buf = Vec::new();
            buf.push(OP_CLEAR_CSS_RULES);
            buf.push(OP_REGISTER_CSS_RULE);
            buf.extend_from_slice(&(selector.len() as u16).to_le_bytes());
            buf.extend_from_slice(selector.as_bytes());
            buf.extend_from_slice(&(props.len() as u32).to_le_bytes());
            buf.extend_from_slice(props.as_bytes());

            for cmd in decode_commands(&buf).unwrap() {
                arena.apply_command(cmd);
            }
            assert_eq!(
                arena.css_rules().len(),
                1,
                "CSS rules should stay bounded after generation {generation}"
            );
            assert_eq!(arena.css_rules()[0].raw_selector, selector);
        }
    }
}
