//! Unified theme loader & serializer (std-only, zero external crates).
//!
//! Reads OpenCode TUI theme files from `themes/*.json` (with an embedded
//! fallback for `ember`) and converts them into:
//!   - OpenCode TUI theme JSON (`~/.config/opencode/themes/<id>.json`)
//!   - OpenCode Desktop theme JSON (`https://opencode.ai/desktop-theme.json`)
//!     for the native GUI plugin (`dist/gui-experimental.cjs`)
//!   - Compact runtime config JSON for `engine/core.js` (CDP payload)

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::cdp::json_quote;

pub const DEFAULT_THEME_ID: &str = "ember";

/// Built-in fallback palette when `themes/ember.json` is missing.
pub const DEFAULT_DEFS: &[(&str, &str)] = &[
    ("bg", "#12100e"),
    ("panel", "#1a1712"),
    ("element", "#262019"),
    ("text", "#e8ddcb"),
    ("muted", "#9a8b74"),
    ("primary", "#ffb454"),
    ("accent", "#ff7a59"),
    ("success", "#8fd14f"),
    ("warning", "#ffb454"),
    ("error", "#ff5f56"),
    ("info", "#62c7ef"),
    ("border", "#3a3128"),
    ("diffAdded", "#3fb68b"),
    ("diffRemoved", "#f26d6d"),
    ("diffContext", "#8a7f6a"),
];

/// Theme keys mapped onto OpenCode TUI theme tokens.
pub const TUI_THEME_KEYS: &[(&str, &str)] = &[
    ("primary", "primary"),
    ("secondary", "muted"),
    ("accent", "accent"),
    ("error", "error"),
    ("warning", "warning"),
    ("success", "success"),
    ("info", "info"),
    ("text", "text"),
    ("textMuted", "muted"),
    ("background", "bg"),
    ("backgroundPanel", "panel"),
    ("backgroundElement", "element"),
    ("border", "border"),
    ("borderActive", "primary"),
    ("borderSubtle", "border"),
    ("diffAdded", "diffAdded"),
    ("diffRemoved", "diffRemoved"),
    ("diffContext", "diffContext"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeDef {
    pub id: String,
    pub display_name: String,
    pub bg: String,
    pub panel: String,
    pub element: String,
    pub text: String,
    pub muted: String,
    pub primary: String,
    pub accent: String,
    pub success: String,
    pub warning: String,
    pub error: String,
    pub info: String,
    pub border: String,
    pub diff_added: String,
    pub diff_removed: String,
    pub diff_context: String,
}

impl ThemeDef {
    pub fn default_ember() -> Self {
        Self {
            id: "ember".to_string(),
            display_name: "Ember".to_string(),
            bg: "#12100e".to_string(),
            panel: "#1a1712".to_string(),
            element: "#262019".to_string(),
            text: "#e8ddcb".to_string(),
            muted: "#9a8b74".to_string(),
            primary: "#ffb454".to_string(),
            accent: "#ff7a59".to_string(),
            success: "#8fd14f".to_string(),
            warning: "#ffb454".to_string(),
            error: "#ff5f56".to_string(),
            info: "#62c7ef".to_string(),
            border: "#3a3128".to_string(),
            diff_added: "#3fb68b".to_string(),
            diff_removed: "#f26d6d".to_string(),
            diff_context: "#8a7f6a".to_string(),
        }
    }

    pub fn def_pairs(&self) -> [(&'static str, &str); 15] {
        [
            ("bg", &self.bg),
            ("panel", &self.panel),
            ("element", &self.element),
            ("text", &self.text),
            ("muted", &self.muted),
            ("primary", &self.primary),
            ("accent", &self.accent),
            ("success", &self.success),
            ("warning", &self.warning),
            ("error", &self.error),
            ("info", &self.info),
            ("border", &self.border),
            ("diffAdded", &self.diff_added),
            ("diffRemoved", &self.diff_removed),
            ("diffContext", &self.diff_context),
        ]
    }

    /// Serialize as an OpenCode TUI theme JSON (`https://opencode.ai/theme.json`).
    pub fn to_tui_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str("  \"$schema\": \"https://opencode.ai/theme.json\",\n");
        out.push_str(&format!("  \"name\": {},\n", json_quote(&self.id)));
        out.push_str("  \"defs\": {\n");
        let pairs = self.def_pairs();
        for (i, (token, hex)) in pairs.iter().enumerate() {
            let comma = if i + 1 < pairs.len() { "," } else { "" };
            out.push_str(&format!(
                "    {}: {}{}\n",
                json_quote(token),
                json_quote(hex),
                comma
            ));
        }
        out.push_str("  },\n");
        out.push_str("  \"theme\": {\n");
        for (i, (key, token)) in TUI_THEME_KEYS.iter().enumerate() {
            let comma = if i + 1 < TUI_THEME_KEYS.len() { "," } else { "" };
            out.push_str(&format!(
                "    {}: {}{}\n",
                json_quote(key),
                json_quote(token),
                comma
            ));
        }
        out.push_str("  }\n");
        out.push_str("}\n");
        out
    }

    /// Serialize as an OpenCode Desktop theme JSON (`https://opencode.ai/desktop-theme.json`).
    /// Includes both a dark variant (exact theme palette + surface overrides) and a
    /// harmonious derived light variant.
    pub fn to_desktop_theme_json(&self) -> String {
        let dark_strong = darken_hex(&self.bg, 0.28);
        let dark_text_strong = lighten_hex(&self.text, 0.22);

        // Derive a tinted paper-like light variant from the theme's hue.
        let light_neutral = tint_toward(&self.bg, (248, 246, 243), 0.94);
        let light_ink = darken_hex(&self.bg, 0.15);
        let light_primary = darken_for_light(&self.primary);
        let light_accent = darken_for_light(&self.accent);
        let light_success = darken_for_light(&self.success);
        let light_warning = darken_for_light(&self.warning);
        let light_error = darken_for_light(&self.error);
        let light_info = darken_for_light(&self.info);
        let light_diff_add = darken_for_light(&self.diff_added);
        let light_diff_del = darken_for_light(&self.diff_removed);

        format!(
            "{{\
\"$schema\":\"https://opencode.ai/desktop-theme.json\",\
\"name\":{name},\
\"id\":{id},\
\"light\":{{\
\"palette\":{{\
\"neutral\":{l_neutral},\
\"ink\":{l_ink},\
\"primary\":{l_primary},\
\"accent\":{l_accent},\
\"success\":{l_success},\
\"warning\":{l_warning},\
\"error\":{l_error},\
\"info\":{l_info},\
\"interactive\":{l_primary},\
\"diffAdd\":{l_dadd},\
\"diffDelete\":{l_ddel}\
}},\
\"overrides\":{{\
\"border-active\":{l_primary}\
}}\
}},\
\"dark\":{{\
\"palette\":{{\
\"neutral\":{d_bg},\
\"ink\":{d_text},\
\"primary\":{d_primary},\
\"accent\":{d_accent},\
\"success\":{d_success},\
\"warning\":{d_warning},\
\"error\":{d_error},\
\"info\":{d_info},\
\"interactive\":{d_primary},\
\"diffAdd\":{d_dadd},\
\"diffDelete\":{d_ddel}\
}},\
\"overrides\":{{\
\"background-base\":{d_bg},\
\"background-weak\":{d_panel},\
\"background-strong\":{d_strong},\
\"surface-base\":{d_panel},\
\"surface-raised-base\":{d_element},\
\"text-strong\":{d_text_strong},\
\"text-base\":{d_text},\
\"text-weak\":{d_muted},\
\"border-base\":{d_border},\
\"border-selected\":{d_primary}\
}}\
}}\
}}",
            name = json_quote(&self.display_name),
            id = json_quote(&self.id),
            l_neutral = json_quote(&light_neutral),
            l_ink = json_quote(&light_ink),
            l_primary = json_quote(&light_primary),
            l_accent = json_quote(&light_accent),
            l_success = json_quote(&light_success),
            l_warning = json_quote(&light_warning),
            l_error = json_quote(&light_error),
            l_info = json_quote(&light_info),
            l_dadd = json_quote(&light_diff_add),
            l_ddel = json_quote(&light_diff_del),
            d_bg = json_quote(&self.bg),
            d_panel = json_quote(&self.panel),
            d_strong = json_quote(&dark_strong),
            d_element = json_quote(&self.element),
            d_text_strong = json_quote(&dark_text_strong),
            d_text = json_quote(&self.text),
            d_muted = json_quote(&self.muted),
            d_primary = json_quote(&self.primary),
            d_accent = json_quote(&self.accent),
            d_success = json_quote(&self.success),
            d_warning = json_quote(&self.warning),
            d_error = json_quote(&self.error),
            d_info = json_quote(&self.info),
            d_border = json_quote(&self.border),
            d_dadd = json_quote(&self.diff_added),
            d_ddel = json_quote(&self.diff_removed),
        )
    }

    /// Compact flat JSON used by `engine/core.js` and the `/themes` media API.
    pub fn to_engine_json(&self) -> String {
        format!(
            "{{\"id\":{},\"name\":{},\"bg\":{},\"panel\":{},\"element\":{},\"text\":{},\"muted\":{},\"primary\":{},\"accent\":{},\"success\":{},\"warning\":{},\"error\":{},\"info\":{},\"border\":{}}}",
            json_quote(&self.id),
            json_quote(&self.display_name),
            json_quote(&self.bg),
            json_quote(&self.panel),
            json_quote(&self.element),
            json_quote(&self.text),
            json_quote(&self.muted),
            json_quote(&self.primary),
            json_quote(&self.accent),
            json_quote(&self.success),
            json_quote(&self.warning),
            json_quote(&self.error),
            json_quote(&self.info),
            json_quote(&self.border),
        )
    }
}

pub fn hex_to_rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim().trim_start_matches('#');
    let expanded = if h.len() == 3 {
        let mut s = String::with_capacity(6);
        for c in h.chars() {
            s.push(c);
            s.push(c);
        }
        s
    } else if h.len() >= 6 {
        h[..6].to_string()
    } else {
        return (0, 0, 0);
    };
    let v = u32::from_str_radix(&expanded, 16).unwrap_or(0);
    (((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8)
}

fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{:02x}{:02x}{:02x}", r, g, b)
}

fn darken_hex(hex: &str, factor: f64) -> String {
    let (r, g, b) = hex_to_rgb(hex);
    let keep = (1.0 - factor).clamp(0.0, 1.0);
    rgb_to_hex(
        (r as f64 * keep).round() as u8,
        (g as f64 * keep).round() as u8,
        (b as f64 * keep).round() as u8,
    )
}

fn lighten_hex(hex: &str, factor: f64) -> String {
    let (r, g, b) = hex_to_rgb(hex);
    let f = factor.clamp(0.0, 1.0);
    rgb_to_hex(
        (r as f64 + (255.0 - r as f64) * f).round() as u8,
        (g as f64 + (255.0 - g as f64) * f).round() as u8,
        (b as f64 + (255.0 - b as f64) * f).round() as u8,
    )
}

fn tint_toward(hex: &str, target: (u8, u8, u8), weight: f64) -> String {
    let (r, g, b) = hex_to_rgb(hex);
    let w = weight.clamp(0.0, 1.0);
    let inv = 1.0 - w;
    rgb_to_hex(
        (r as f64 * inv + target.0 as f64 * w).round() as u8,
        (g as f64 * inv + target.1 as f64 * w).round() as u8,
        (b as f64 * inv + target.2 as f64 * w).round() as u8,
    )
}

/// Darken bright pastel dark-mode accents so they remain legible on a light surface.
fn darken_for_light(hex: &str) -> String {
    let (r, g, b) = hex_to_rgb(hex);
    let lum = 0.2126 * (r as f64 / 255.0)
        + 0.7152 * (g as f64 / 255.0)
        + 0.0722 * (b as f64 / 255.0);
    if lum > 0.55 {
        darken_hex(hex, 0.32)
    } else if lum > 0.42 {
        darken_hex(hex, 0.18)
    } else {
        hex.to_string()
    }
}

/// Sanitize a theme identifier to OpenCode's lowercase letters/digits/hyphens rule.
pub fn sanitize_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in raw.chars() {
        let lc = c.to_ascii_lowercase();
        if lc.is_ascii_lowercase() || lc.is_ascii_digit() {
            out.push(lc);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        DEFAULT_THEME_ID.to_string()
    } else {
        out
    }
}

fn title_case_id(id: &str) -> String {
    id.split('-')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Minimal JSON string-pair extractor scoped to a top-level or nested `{ ... }` object.
fn extract_object_block<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\"", key);
    let mut search_from = 0;
    while let Some(rel) = json[search_from..].find(&needle) {
        let pos = search_from + rel + needle.len();
        let after = json[pos..].trim_start();
        if let Some(after_colon) = after.strip_prefix(':') {
            let after_colon = after_colon.trim_start();
            if let Some(brace_start_rel) = after_colon.find('{') {
                if brace_start_rel == 0 {
                    let block_start = json.len() - after_colon.len();
                    let mut depth = 0usize;
                    let mut in_str = false;
                    let mut escape = false;
                    for (i, ch) in json[block_start..].char_indices() {
                        if in_str {
                            if escape {
                                escape = false;
                            } else if ch == '\\' {
                                escape = true;
                            } else if ch == '"' {
                                in_str = false;
                            }
                            continue;
                        }
                        match ch {
                            '"' => in_str = true,
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    return Some(&json[block_start..=block_start + i]);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        search_from = pos;
    }
    None
}

fn extract_string_pairs(block: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let bytes = block.as_bytes();
    let mut i = 0;
    let parse_str = |s: &str, mut idx: usize| -> Option<(String, usize)> {
        if s.as_bytes().get(idx) != Some(&b'"') {
            return None;
        }
        idx += 1;
        let mut out = String::new();
        let mut esc = false;
        for (off, ch) in s[idx..].char_indices() {
            if esc {
                match ch {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                return Some((out, idx + off + 1));
            } else {
                out.push(ch);
            }
        }
        None
    };

    let mut depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' if depth == 1 => {
                if let Some((key, next_i)) = parse_str(block, i) {
                    i = next_i;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if bytes.get(i) == Some(&b':') {
                        i += 1;
                        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                            i += 1;
                        }
                        if let Some((val, val_end)) = parse_str(block, i) {
                            map.insert(key, val);
                            i = val_end;
                            continue;
                        }
                    }
                } else {
                    i += 1;
                }
            }
            b'"' => {
                if let Some((_, next_i)) = parse_str(block, i) {
                    i = next_i;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    map
}

fn is_hex_color(s: &str) -> bool {
    let h = s.trim();
    if !h.starts_with('#') {
        return false;
    }
    let hex = &h[1..];
    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// Parse a `themes/<name>.json` file into a `ThemeDef`.
pub fn parse_theme_json(fallback_id: &str, json: &str) -> ThemeDef {
    let mut def = ThemeDef::default_ember();
    let top = extract_string_pairs(json);
    let defs_map = extract_object_block(json, "defs")
        .map(extract_string_pairs)
        .unwrap_or_default();
    let theme_map = extract_object_block(json, "theme")
        .map(extract_string_pairs)
        .unwrap_or_default();

    let raw_id = top
        .get("id")
        .or_else(|| top.get("name"))
        .map(|s| s.as_str())
        .unwrap_or(fallback_id);
    def.id = sanitize_id(raw_id);
    def.display_name = top
        .get("displayName")
        .cloned()
        .unwrap_or_else(|| title_case_id(&def.id));

    let resolve = |def_key: &str, theme_key: &str, default_val: &str| -> String {
        if let Some(v) = defs_map.get(def_key) {
            if is_hex_color(v) {
                return v.clone();
            }
        }
        if let Some(v) = theme_map.get(theme_key) {
            if is_hex_color(v) {
                return v.clone();
            }
            if let Some(dv) = defs_map.get(v) {
                if is_hex_color(dv) {
                    return dv.clone();
                }
            }
        }
        default_val.to_string()
    };

    def.bg = resolve("bg", "background", &def.bg);
    def.panel = resolve("panel", "backgroundPanel", &def.panel);
    def.element = resolve("element", "backgroundElement", &def.element);
    def.text = resolve("text", "text", &def.text);
    def.muted = resolve("muted", "textMuted", &def.muted);
    def.primary = resolve("primary", "primary", &def.primary);
    def.accent = resolve("accent", "accent", &def.accent);
    def.success = resolve("success", "success", &def.success);
    def.warning = resolve("warning", "warning", &def.warning);
    def.error = resolve("error", "error", &def.error);
    def.info = resolve("info", "info", &def.info);
    def.border = resolve("border", "border", &def.border);
    def.diff_added = resolve("diffAdded", "diffAdded", &def.diff_added);
    def.diff_removed = resolve("diffRemoved", "diffRemoved", &def.diff_removed);
    def.diff_context = resolve("diffContext", "diffContext", &def.diff_context);
    def
}

/// Discover all `themes/*.json` files under `root`, sorted with `ember` first.
/// Falls back to embedded `ember` if `themes/` has no valid JSON files.
pub fn load_all_themes(root: &Path) -> Vec<ThemeDef> {
    let dir = root.join("themes");
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(DEFAULT_THEME_ID);
            if let Ok(text) = fs::read_to_string(&path) {
                list.push(parse_theme_json(stem, &text));
            }
        }
    }
    if list.is_empty() {
        list.push(ThemeDef::default_ember());
    }
    list.sort_by(|a, b| {
        let a_default = a.id == DEFAULT_THEME_ID;
        let b_default = b.id == DEFAULT_THEME_ID;
        b_default.cmp(&a_default).then_with(|| a.id.cmp(&b.id))
    });
    list
}

/// Find a theme by id (case-insensitive) under `root`, or error with available ids.
pub fn find_theme(root: &Path, name: &str) -> io::Result<ThemeDef> {
    let want = sanitize_id(name);
    let themes = load_all_themes(root);
    if let Some(found) = themes.iter().find(|t| t.id == want) {
        return Ok(found.clone());
    }
    let available: Vec<&str> = themes.iter().map(|t| t.id.as_str()).collect();
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "theme '{}' not found (available: {})",
            name,
            available.join(", ")
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tui_theme_and_generates_desktop_theme() {
        let raw = r##"{
            "$schema": "https://opencode.ai/theme.json",
            "name": "midnight-jade",
            "displayName": "Midnight Jade",
            "defs": {
                "bg": "#0b1210",
                "panel": "#111b18",
                "element": "#192823",
                "text": "#ddeee7",
                "muted": "#7fa397",
                "primary": "#38d9a9",
                "accent": "#63e6be",
                "border": "#243b34"
            },
            "theme": {
                "primary": "primary",
                "background": "bg"
            }
        }"##;
        let t = parse_theme_json("fallback", raw);
        assert_eq!(t.id, "midnight-jade");
        assert_eq!(t.display_name, "Midnight Jade");
        assert_eq!(t.bg, "#0b1210");
        assert_eq!(t.primary, "#38d9a9");

        let desktop = t.to_desktop_theme_json();
        assert!(desktop.contains("\"https://opencode.ai/desktop-theme.json\""));
        assert!(desktop.contains("\"id\":\"midnight-jade\""));
        assert!(desktop.contains("\"neutral\":\"#0b1210\""));
        assert!(desktop.contains("\"light\":{"));
        assert!(desktop.contains("\"dark\":{"));

        let tui = t.to_tui_json();
        assert!(tui.contains("\"name\": \"midnight-jade\""));
        assert!(tui.contains("\"primary\": \"#38d9a9\""));
    }

    #[test]
    fn sanitizes_ids() {
        assert_eq!(sanitize_id("Midnight Jade!"), "midnight-jade");
        assert_eq!(sanitize_id("  ___  "), "ember");
    }

    #[test]
    fn hex_math_handles_short_and_long_hex() {
        assert_eq!(hex_to_rgb("#fff"), (255, 255, 255));
        assert_eq!(hex_to_rgb("#ffb454"), (255, 180, 84));
        assert_eq!(darken_hex("#ffffff", 0.5), "#808080");
    }
}
