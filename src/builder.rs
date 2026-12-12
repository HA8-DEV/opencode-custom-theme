//! Artifact builder (std-only, zero external crates):
//!
//! Produces all three runtime artifacts from `themes/*.json` + `engine/core.js`:
//!   1. `dist/theme_payload.js`      — CDP injection bundle (<= 512 KiB budget)
//!   2. `dist/gui-experimental.cjs`  — Native OpenCode Desktop GUI plugin
//!      - Registers all built-in presets in Settings › Appearance › Theme
//!      - Supports user-defined themes, wallpaper & custom CSS via `opencode.jsonc`
//!      - Adds a native **Settings › Custom Theme** panel with:
//!          * Preset switcher & 8-token live color editor
//!          * Background Wallpaper (local file upload via IndexedDB Blob URL or URL:
//!            PNG/JPG/WebP/SVG, animated GIF/WebP, and looping MP4/WebM video!)
//!            with Opacity, Surface Transparency, Blur, and Fit controls
//!          * Live Custom CSS editor with 1-click starter snippets & enable toggle
//!      - Adds Command Palette shortcuts (`Cycle Custom Theme`, `Toggle Wallpaper`, etc.)
//!   3. `dist/server.mjs`            — Minimal OpenCode server plugin entry so
//!      the desktop app's server activates the plugin and serves `./gui-experimental`

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::cdp::json_quote;
use crate::theme::{self, ThemeDef, DEFAULT_THEME_ID};

pub const PLUGIN_ID: &str = "opencode-custom-theme";

/// Result of a full build pass.
pub struct BuildOutput {
    pub payload_path: PathBuf,
    pub payload_bytes: usize,
    pub gui_plugin_path: PathBuf,
    pub gui_plugin_bytes: usize,
    pub server_entry_path: PathBuf,
    pub theme_count: usize,
}

fn build_engine_config(themes: &[ThemeDef]) -> String {
    let items: Vec<String> = themes.iter().map(|t| t.to_engine_json()).collect();
    let default_id = themes
        .first()
        .map(|t| t.id.as_str())
        .unwrap_or(DEFAULT_THEME_ID);
    format!(
        "{{\"defaultTheme\":{},\"themes\":[{}]}}",
        json_quote(default_id),
        items.join(",")
    )
}

/// Generate the CommonJS `./gui-experimental` bundle evaluated by OpenCode Desktop's
/// `evaluatePluginBundle` host (works on stock signed production builds without CDP
/// or modifying `app.asar`).
pub fn render_gui_plugin_cjs(themes: &[ThemeDef]) -> String {
    let desktop_themes: Vec<String> = themes.iter().map(|t| t.to_desktop_theme_json()).collect();
    let themes_array = format!("[{}]", desktop_themes.join(",\n  "));

    let flat_presets: Vec<String> = themes.iter().map(|t| t.to_engine_json()).collect();
    let presets_array = format!("[{}]", flat_presets.join(",\n  "));

    let mut i18n_en = String::from(
        "\"cycle.title\":\"Cycle Custom Theme\",\
\"cycle.desc\":\"Switch to the next opencode-custom-theme preset\",\
\"wp.toggle.title\":\"Toggle Background Wallpaper\",\
\"wp.toggle.desc\":\"Show or hide the custom image/GIF/video wallpaper\",\
\"group\":\"Custom Theme\",\
\"settings.title\":\"Custom Theme\",\
\"settings.desc\":\"Customize colors, background wallpaper (image / GIF / video), and custom CSS live\",\
\"settings.presets\":\"Presets\",\
\"settings.editor\":\"Live Color Palette Editor\",\
\"settings.name\":\"Theme Name\",\
\"settings.apply\":\"Apply Custom Theme\",\
\"settings.reset\":\"Reset\",\
\"settings.export\":\"Copy JSON\",\
\"settings.import\":\"Import JSON\",\
\"settings.copied\":\"Copied!\",\
\"settings.applied\":\"Applied!\",\
\"settings.hint\":\"Changes update live when Custom is active. You can also define themes, background, and css in opencode.jsonc plugin options.\",\
\"wp.section\":\"Background Wallpaper (Image / Animated GIF / WebP / Video)\",\
\"wp.upload\":\"Choose Local File (PNG/JPG/GIF/WebP/MP4/WebM)\",\
\"wp.url.placeholder\":\"Paste direct image / GIF / WebP / MP4 / WebM URL (https://...)\",\
\"wp.url.apply\":\"Use URL\",\
\"wp.clear\":\"Remove Wallpaper\",\
\"wp.enable\":\"Enable wallpaper\",\
\"wp.opacity\":\"Wallpaper Brightness / Visibility\",\
\"wp.surface\":\"Card & Panel Opacity\",\
\"wp.blur\":\"Wallpaper Blur\",\
\"wp.fit\":\"Fit Mode\",\
\"wp.scope\":\"Wallpaper Area\",\
\"wp.scope.chat\":\"Chat area only (below tabs)\",\
\"wp.scope.full\":\"Full window (including tabs)\",\
\"wp.contrast\":\"Boost text contrast over wallpaper\",\
\"wp.saved\":\"Wallpaper active!\",\
\"wp.removed\":\"Wallpaper removed\",\
\"wp.yt\":\"YouTube blocks desktop embeds (Error 153). Download the video as .mp4/.webm (or GIF) and click Choose Local File instead.\",\
\"wp.err\":\"Could not load URL — use a direct image/GIF/MP4 link or Choose Local File.\",\
\"wp.none\":\"No wallpaper selected\",\
\"css.section\":\"Custom CSS\",\
\"css.enable\":\"Enable custom CSS\",\
\"css.placeholder\":\"/* Write any custom CSS here (Ctrl+Enter to apply) */\\n:root { --radius-md: 10px; }\",\
\"css.apply\":\"Apply CSS\",\
\"css.clear\":\"Clear CSS\",\
\"css.snippets\":\"Starter Snippets:\",\
\"css.applied\":\"CSS applied!\",\
\"field.primary\":\"Primary Accent\",\
\"field.bg\":\"Background\",\
\"field.panel\":\"Panel Surface\",\
\"field.element\":\"Elevated Element\",\
\"field.text\":\"Text\",\
\"field.muted\":\"Muted Text\",\
\"field.accent\":\"Secondary Accent\",\
\"field.border\":\"Border\"",
    );
    let mut i18n_vi = String::from(
        "\"cycle.title\":\"Đổi giao diện tùy chỉnh\",\
\"cycle.desc\":\"Chuyển sang preset tiếp theo của opencode-custom-theme\",\
\"wp.toggle.title\":\"Bật/tắt ảnh nền tùy chỉnh\",\
\"wp.toggle.desc\":\"Hiện hoặc ẩn ảnh nền / GIF động / video nền\",\
\"group\":\"Giao diện tùy chỉnh\",\
\"settings.title\":\"Giao diện tùy chỉnh\",\
\"settings.desc\":\"Tùy chỉnh màu sắc, hình nền (ảnh tĩnh / GIF / WebP / video) và CSS tự viết trực tiếp\",\
\"settings.presets\":\"Bộ màu có sẵn\",\
\"settings.editor\":\"Trình chỉnh màu trực tiếp\",\
\"settings.name\":\"Tên theme\",\
\"settings.apply\":\"Áp dụng theme tùy chỉnh\",\
\"settings.reset\":\"Đặt lại\",\
\"settings.export\":\"Sao chép JSON\",\
\"settings.import\":\"Nhập JSON\",\
\"settings.copied\":\"Đã chép!\",\
\"settings.applied\":\"Đã áp dụng!\",\
\"settings.hint\":\"Màu cập nhật trực tiếp khi chọn Custom. Có thể cấu hình thêm themes, background và css trong opencode.jsonc.\",\
\"wp.section\":\"Hình nền (Ảnh tĩnh / GIF động / WebP / Video MP4, WebM)\",\
\"wp.upload\":\"Chọn file từ máy (PNG/JPG/GIF/WebP/MP4/WebM)\",\
\"wp.url.placeholder\":\"Dán link trực tiếp tới file ảnh / GIF / WebP / MP4 / WebM (https://...)\",\
\"wp.url.apply\":\"Dùng link\",\
\"wp.clear\":\"Xóa hình nền\",\
\"wp.enable\":\"Bật hình nền\",\
\"wp.opacity\":\"Độ rõ hình nền\",\
\"wp.surface\":\"Độ đậm thẻ & panel\",\
\"wp.blur\":\"Độ mờ (Blur)\",\
\"wp.fit\":\"Kiểu hiển thị\",\
\"wp.scope\":\"Vùng hiển thị hình nền\",\
\"wp.scope.chat\":\"Chỉ khung chat (không lên thanh tab)\",\
\"wp.scope.full\":\"Toàn cửa sổ (gồm cả thanh tab)\",\
\"wp.contrast\":\"Tăng độ nét chữ trên hình nền\",\
\"wp.saved\":\"Đã bật hình nền!\",\
\"wp.removed\":\"Đã xóa hình nền\",\
\"wp.yt\":\"YouTube chặn nhúng trên app desktop (Error 153). Hãy tải thành file .mp4/.webm (hoặc GIF) rồi bấm 'Chọn file từ máy'.\",\
\"wp.err\":\"Không tải được link này — hãy dùng link trực tiếp tới file ảnh/GIF/MP4 hoặc chọn file từ máy.\",\
\"wp.none\":\"Chưa chọn hình nền\",\
\"css.section\":\"CSS tự viết (Custom CSS)\",\
\"css.enable\":\"Bật Custom CSS\",\
\"css.placeholder\":\"/* Viết CSS tùy chỉnh tại đây (Ctrl+Enter để áp dụng) */\\n:root { --radius-md: 10px; }\",\
\"css.apply\":\"Áp dụng CSS\",\
\"css.clear\":\"Xóa CSS\",\
\"css.snippets\":\"Mẫu CSS nhanh:\",\
\"css.applied\":\"Đã áp dụng CSS!\",\
\"field.primary\":\"Màu chính\",\
\"field.bg\":\"Nền chính\",\
\"field.panel\":\"Nền panel\",\
\"field.element\":\"Nền thẻ / nút\",\
\"field.text\":\"Màu chữ\",\
\"field.muted\":\"Chữ phụ\",\
\"field.accent\":\"Điểm nhấn\",\
\"field.border\":\"Viền\"",
    );
    for t in themes {
        i18n_en.push_str(&format!(
            ",\"pick.{id}.title\":{title}",
            id = t.id,
            title = json_quote(&format!("Apply Theme: {}", t.display_name))
        ));
        i18n_vi.push_str(&format!(
            ",\"pick.{id}.title\":{title}",
            id = t.id,
            title = json_quote(&format!("Áp dụng giao diện: {}", t.display_name))
        ));
    }

    let polish_css = concat!(
        "/* opencode-custom-theme polish, wallpaper layer & settings layout */\n",
        ":root[data-theme^='opencode-custom-theme:'] *::-webkit-scrollbar{width:8px;height:8px;}\n",
        ":root[data-theme^='opencode-custom-theme:'] *::-webkit-scrollbar-thumb{background:var(--border-base,rgba(255,255,255,.16));border-radius:4px;}\n",
        ":root[data-theme^='opencode-custom-theme:'] *::-webkit-scrollbar-thumb:hover{background:var(--border-selected,rgba(255,180,84,.55));}\n",
        ":root[data-theme^='opencode-custom-theme:'] ::selection{background:color-mix(in srgb,var(--border-selected,#ffb454) 30%,transparent);}\n",
        "#oct-wallpaper-layer{position:fixed;inset:0;z-index:0;pointer-events:none;overflow:hidden;background:#080808;}\n",
        "#oct-wallpaper-layer img,#oct-wallpaper-layer video{position:absolute;inset:0;width:100%;height:100%;display:block;pointer-events:none;transform:scale(1.02);}\n",
        "#oct-wallpaper-layer iframe{position:absolute;top:50%;left:50%;width:max(100vw,177.78vh);height:max(100vh,56.25vw);border:0;pointer-events:none;transform:translate(-50%,-50%) scale(1.06);}\n",
        "#oct-wallpaper-scrim{position:absolute;inset:0;pointer-events:none;background:#080808;}\n",
        "html.oct-has-wallpaper,html.oct-has-wallpaper body{background:transparent !important;}\n",
        "html.oct-has-wallpaper #root{position:relative;z-index:1;background:transparent !important;}\n",
        ".oct-wrap{padding:24px 28px 48px;max-width:780px;display:flex;flex-direction:column;gap:18px;color:var(--text-base,#e8ddcb);}\n",
        ".oct-h1{font-size:20px;font-weight:600;margin:0;color:var(--text-strong,#fff);}\n",
        ".oct-sub{font-size:13px;color:var(--text-weak,#9a8b74);margin:4px 0 0;}\n",
        ".oct-section{background:var(--surface-base,rgba(255,255,255,.03));border:1px solid var(--border-base,rgba(255,255,255,.1));border-radius:10px;padding:16px 18px;display:flex;flex-direction:column;gap:12px;}\n",
        ".oct-row-head{display:flex;align-items:center;justify-content:space-between;gap:12px;}\n",
        ".oct-label{font-size:12px;font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--text-weak,#9a8b74);}\n",
        ".oct-toggle{display:inline-flex;align-items:center;gap:6px;font-size:12px;cursor:pointer;user-select:none;}\n",
        ".oct-presets{display:grid;grid-template-columns:repeat(auto-fill,minmax(145px,1fr));gap:8px;}\n",
        ".oct-preset{display:flex;align-items:center;gap:8px;padding:9px 11px;border-radius:8px;border:1px solid var(--border-base,rgba(255,255,255,.12));background:var(--background-base,transparent);color:var(--text-base,inherit);cursor:pointer;font-size:13px;text-align:left;}\n",
        ".oct-preset:hover{border-color:var(--border-selected,#ffb454);}\n",
        ".oct-dots{display:inline-flex;gap:3px;flex-shrink:0;}\n",
        ".oct-dot{width:10px;height:10px;border-radius:50%;border:1px solid rgba(255,255,255,.18);}\n",
        ".oct-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(210px,1fr));gap:10px;}\n",
        ".oct-field{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:8px 10px;border-radius:8px;border:1px solid var(--border-base,rgba(255,255,255,.1));background:var(--background-base,rgba(0,0,0,.15));font-size:13px;}\n",
        ".oct-inputs{display:flex;align-items:center;gap:6px;}\n",
        ".oct-color{width:30px;height:24px;border:none;background:none;padding:0;cursor:pointer;}\n",
        ".oct-hex{width:76px;padding:3px 6px;border-radius:5px;border:1px solid var(--border-base,rgba(255,255,255,.14));background:transparent;color:inherit;font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12px;}\n",
        ".oct-input{padding:7px 10px;border-radius:6px;border:1px solid var(--border-base,rgba(255,255,255,.14));background:var(--background-base,rgba(0,0,0,.18));color:inherit;font-size:13px;}\n",
        ".oct-name{width:220px;}\n",
        ".oct-url{flex:1;min-width:200px;}\n",
        ".oct-sliders{display:grid;grid-template-columns:repeat(auto-fill,minmax(210px,1fr));gap:10px;}\n",
        ".oct-slider-box{display:flex;flex-direction:column;gap:4px;font-size:12px;padding:8px 10px;border-radius:8px;border:1px solid var(--border-base,rgba(255,255,255,.1));background:var(--background-base,rgba(0,0,0,.15));}\n",
        ".oct-slider-top{display:flex;justify-content:space-between;align-items:center;}\n",
        ".oct-range{width:100%;accent-color:var(--border-selected,#ffb454);cursor:pointer;}\n",
        ".oct-select{padding:5px 8px;border-radius:6px;border:1px solid var(--border-base,rgba(255,255,255,.16));background:var(--background-base,#12100e);color:inherit;font-size:12px;}\n",
        ".oct-textarea{width:100%;min-height:170px;resize:vertical;padding:10px 12px;border-radius:8px;border:1px solid var(--border-base,rgba(255,255,255,.16));background:var(--background-base,rgba(0,0,0,.22));color:inherit;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:12px;line-height:1.5;box-sizing:border-box;}\n",
        ".oct-snippets{display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:12px;}\n",
        ".oct-chip{padding:4px 9px;border-radius:999px;border:1px solid var(--border-base,rgba(255,255,255,.14));background:transparent;color:inherit;font-size:11px;cursor:pointer;}\n",
        ".oct-chip:hover{border-color:var(--border-selected,#ffb454);}\n",
        ".oct-actions{display:flex;flex-wrap:wrap;gap:8px;align-items:center;}\n",
        ".oct-btn{padding:7px 14px;border-radius:7px;border:1px solid var(--border-base,rgba(255,255,255,.16));background:transparent;color:inherit;cursor:pointer;font-size:13px;font-weight:500;}\n",
        ".oct-btn:hover{border-color:var(--border-selected,#ffb454);}\n",
        ".oct-btn-primary{background:var(--border-selected,#ffb454);color:#12100e;border-color:transparent;font-weight:600;}\n",
        ".oct-msg{font-size:12px;color:var(--border-selected,#ffb454);}\n"
    );

    format!(
        r#"// Auto-generated by opencode-custom-theme build. Do not edit by hand.
'use strict';
const gui = require('@opencode/plugin/gui');
const solid = require('solid-js');
const {{ Plugin, Theme, Style, Command, SettingsPage }} = gui;
const createSignal = solid && solid.createSignal ? solid.createSignal : function (v) {{ let x = v; return [() => x, (n) => {{ x = typeof n === 'function' ? n(x) : n; }}]; }};

const BUILTIN_THEMES = {themes_array};
const BUILTIN_PRESETS = {presets_array};
const POLISH_CSS = {polish_css};

const CUSTOM_STORAGE_KEY = 'opencode-custom-theme:custom-v1';
const CSS_STORAGE_KEY = 'opencode-custom-theme:css-v1';
const WP_STORAGE_KEY = 'opencode-custom-theme:wp-v1';
const IDB_NAME = 'opencode-custom-theme-media';
const IDB_STORE = 'blobs';
const IDB_WP_KEY = 'wallpaper';

const CSS_SNIPPETS = [
  {{
    label: 'Glass Panels',
    code: '/* Translucent glass look for sidebars & cards */\n:root {{\n  --surface-base: color-mix(in srgb, var(--background-base) 68%, transparent) !important;\n  --surface-raised-base: color-mix(in srgb, var(--background-weak) 76%, transparent) !important;\n}}\n',
  }},
  {{
    label: 'Neon Focus',
    code: '/* Warm neon focus ring on inputs & buttons */\n*:focus-visible {{\n  outline: 2px solid var(--border-selected, #ffb454) !important;\n  box-shadow: 0 0 12px color-mix(in srgb, var(--border-selected, #ffb454) 45%, transparent) !important;\n}}\n',
  }},
  {{
    label: 'Rounded UI',
    code: '/* Softer rounded corners */\n:root {{\n  --radius-sm: 6px;\n  --radius-md: 10px;\n  --radius-lg: 14px;\n}}\n',
  }},
  {{
    label: 'Custom Font',
    code: '/* Override UI & code fonts */\n:root {{\n  --font-family-sans: "Inter", "Segoe UI", sans-serif;\n  --font-family-mono: "JetBrains Mono", "Cascadia Code", monospace;\n}}\n',
  }},
];

function clampNum(v, min, max, fallback) {{
  const n = Number(v);
  return Number.isFinite(n) ? Math.max(min, Math.min(max, n)) : fallback;
}}
function clampByte(n) {{ return Math.max(0, Math.min(255, Math.round(n))); }}
function parseHex(hex, fallback) {{
  const s = String(hex || '').trim();
  if (/^#[0-9a-fA-F]{{6}}$/.test(s)) return s.toLowerCase();
  if (/^#[0-9a-fA-F]{{3}}$/.test(s)) {{
    return ('#' + s[1] + s[1] + s[2] + s[2] + s[3] + s[3]).toLowerCase();
  }}
  return fallback;
}}
function hexToRgb(hex) {{
  const h = parseHex(hex, '#12100e').slice(1);
  const n = parseInt(h, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}}
function rgbToHex(r, g, b) {{
  return '#' + [r, g, b].map((v) => clampByte(v).toString(16).padStart(2, '0')).join('');
}}
function darken(hex, f) {{
  const [r, g, b] = hexToRgb(hex);
  const k = 1 - f;
  return rgbToHex(r * k, g * k, b * k);
}}
function lighten(hex, f) {{
  const [r, g, b] = hexToRgb(hex);
  return rgbToHex(r + (255 - r) * f, g + (255 - g) * f, b + (255 - b) * f);
}}
function tintLight(hex) {{
  const [r, g, b] = hexToRgb(hex);
  return rgbToHex(r * 0.06 + 248 * 0.94, g * 0.06 + 246 * 0.94, b * 0.06 + 243 * 0.94);
}}
function darkenForLight(hex) {{
  const [r, g, b] = hexToRgb(hex);
  const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
  return lum > 0.55 ? darken(hex, 0.32) : lum > 0.42 ? darken(hex, 0.18) : parseHex(hex, '#c76e00');
}}
function sanitizeId(raw) {{
  return String(raw || 'custom').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '') || 'custom';
}}

function isVideoSource(url, mime) {{
  const m = String(mime || '').toLowerCase();
  if (m.startsWith('video/')) return true;
  const clean = String(url || '').split('?')[0].split('#')[0].toLowerCase();
  return /\.(mp4|webm|ogg|mov)$/.test(clean);
}}

function extractYouTubeId(url) {{
  const s = String(url || '').trim();
  const patterns = [
    /(?:youtube\.com\/watch\?[^#]*v=|youtu\.be\/|youtube\.com\/shorts\/|youtube\.com\/embed\/|youtube-nocookie\.com\/embed\/)([A-Za-z0-9_-]{{11}})/i,
  ];
  for (let i = 0; i < patterns.length; i++) {{
    const m = s.match(patterns[i]);
    if (m && m[1]) return m[1];
  }}
  return null;
}}

function youtubeEmbedUrl(id) {{
  return (
    'https://www.youtube-nocookie.com/embed/' +
    id +
    '?autoplay=1&mute=1&loop=1&playlist=' +
    id +
    '&controls=0&rel=0&modestbranding=1&playsinline=1&iv_load_policy=3&disablekb=1'
  );
}}

// IndexedDB blob storage for large local images, animated GIFs, WebPs, and MP4/WebM videos.
function openMediaDb() {{
  return new Promise((resolve, reject) => {{
    if (typeof indexedDB === 'undefined') return reject(new Error('no indexedDB'));
    const req = indexedDB.open(IDB_NAME, 1);
    req.onupgradeneeded = () => {{
      const db = req.result;
      if (!db.objectStoreNames.contains(IDB_STORE)) db.createObjectStore(IDB_STORE);
    }};
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  }});
}}
function idbPutWallpaper(record) {{
  return openMediaDb().then((db) => new Promise((resolve, reject) => {{
    const tx = db.transaction(IDB_STORE, 'readwrite');
    tx.objectStore(IDB_STORE).put(record, IDB_WP_KEY);
    tx.oncomplete = () => {{ db.close(); resolve(); }};
    tx.onerror = () => {{ db.close(); reject(tx.error); }};
  }}));
}}
function idbGetWallpaper() {{
  return openMediaDb().then((db) => new Promise((resolve, reject) => {{
    const tx = db.transaction(IDB_STORE, 'readonly');
    const req = tx.objectStore(IDB_STORE).get(IDB_WP_KEY);
    req.onsuccess = () => {{ db.close(); resolve(req.result || null); }};
    req.onerror = () => {{ db.close(); reject(req.error); }};
  }}));
}}
function idbDeleteWallpaper() {{
  return openMediaDb().then((db) => new Promise((resolve, reject) => {{
    const tx = db.transaction(IDB_STORE, 'readwrite');
    tx.objectStore(IDB_STORE).delete(IDB_WP_KEY);
    tx.oncomplete = () => {{ db.close(); resolve(); }};
    tx.onerror = () => {{ db.close(); reject(tx.error); }};
  }}));
}}

function normalizeFlatTheme(input, fallbackPreset) {{
  const base = fallbackPreset || BUILTIN_PRESETS[0] || {{
    id: 'custom', name: 'Custom', bg: '#12100e', panel: '#1a1712', element: '#262019',
    text: '#e8ddcb', muted: '#9a8b74', primary: '#ffb454', accent: '#ff7a59',
    success: '#8fd14f', warning: '#ffb454', error: '#ff5f56', info: '#62c7ef', border: '#3a3128'
  }};
  const d = (input && input.defs) || input || {{}};
  return {{
    id: sanitizeId((input && (input.id || input.name)) || base.id || 'custom'),
    name: String((input && (input.displayName || input.name)) || base.name || 'Custom'),
    bg: parseHex(d.bg || d.background, base.bg),
    panel: parseHex(d.panel || d.backgroundPanel, base.panel),
    element: parseHex(d.element || d.backgroundElement, base.element),
    text: parseHex(d.text, base.text),
    muted: parseHex(d.muted || d.textMuted, base.muted),
    primary: parseHex(d.primary, base.primary),
    accent: parseHex(d.accent, base.accent),
    success: parseHex(d.success, base.success || '#8fd14f'),
    warning: parseHex(d.warning, base.warning || base.primary),
    error: parseHex(d.error, base.error || '#ff5f56'),
    info: parseHex(d.info, base.info || '#62c7ef'),
    border: parseHex(d.border, base.border),
  }};
}}

function toDesktopTheme(flat) {{
  const c = normalizeFlatTheme(flat);
  return {{
    $schema: 'https://opencode.ai/desktop-theme.json',
    name: c.name,
    id: c.id,
    light: {{
      palette: {{
        neutral: tintLight(c.bg),
        ink: darken(c.bg, 0.15),
        primary: darkenForLight(c.primary),
        accent: darkenForLight(c.accent),
        success: darkenForLight(c.success),
        warning: darkenForLight(c.warning),
        error: darkenForLight(c.error),
        info: darkenForLight(c.info),
        interactive: darkenForLight(c.primary),
        diffAdd: darkenForLight(c.success),
        diffDelete: darkenForLight(c.error),
      }},
      overrides: {{ 'border-active': darkenForLight(c.primary) }},
    }},
    dark: {{
      palette: {{
        neutral: c.bg,
        ink: c.text,
        primary: c.primary,
        accent: c.accent,
        success: c.success,
        warning: c.warning,
        error: c.error,
        info: c.info,
        interactive: c.primary,
        diffAdd: c.success,
        diffDelete: c.error,
      }},
      overrides: {{
        'background-base': c.bg,
        'background-weak': c.panel,
        'background-strong': darken(c.bg, 0.28),
        'surface-base': c.panel,
        'surface-raised-base': c.element,
        'text-strong': lighten(c.text, 0.22),
        'text-base': c.text,
        'text-weak': c.muted,
        'border-base': c.border,
        'border-selected': c.primary,
      }},
    }},
  }};
}}

function loadSavedCustom() {{
  try {{
    const raw = window.localStorage.getItem(CUSTOM_STORAGE_KEY);
    if (raw) return normalizeFlatTheme({{ ...JSON.parse(raw), id: 'custom' }});
  }} catch (_) {{}}
  return {{ ...normalizeFlatTheme(BUILTIN_PRESETS[0]), id: 'custom', name: 'Custom' }};
}}
function saveCustom(flat) {{
  try {{ window.localStorage.setItem(CUSTOM_STORAGE_KEY, JSON.stringify(flat)); }} catch (_) {{}}
}}

function loadSavedCss(optCss) {{
  try {{
    const raw = window.localStorage.getItem(CSS_STORAGE_KEY);
    if (raw) {{
      const p = JSON.parse(raw);
      return {{ enabled: p.enabled !== false, code: String(p.code || '') }};
    }}
  }} catch (_) {{}}
  if (typeof optCss === 'string' && optCss.trim()) {{
    return {{ enabled: true, code: optCss }};
  }}
  return {{ enabled: true, code: '' }};
}}
function saveCssState(st) {{
  try {{ window.localStorage.setItem(CSS_STORAGE_KEY, JSON.stringify(st)); }} catch (_) {{}}
}}

function loadSavedWallpaper(optBg) {{
  const base = {{
    enabled: true,
    source: 'none', // 'none' | 'url' | 'local'
    url: '',
    fileName: '',
    mime: '',
    opacity: 0.45,
    surfaceOpacity: 0.84,
    blur: 0,
    fit: 'cover',
    scope: 'chat', // 'chat' (below titlebar/tabs) | 'full' (entire window)
    textContrast: true,
  }};
  try {{
    const raw = window.localStorage.getItem(WP_STORAGE_KEY);
    if (raw) {{
      const p = JSON.parse(raw);
      return {{
        ...base,
        ...p,
        opacity: clampNum(p.opacity, 0.05, 1, base.opacity),
        surfaceOpacity: clampNum(p.surfaceOpacity, 0.15, 0.98, base.surfaceOpacity),
        blur: clampNum(p.blur, 0, 24, base.blur),
        scope: p.scope === 'full' ? 'full' : 'chat',
        textContrast: p.textContrast !== false,
      }};
    }}
  }} catch (_) {{}}
  if (optBg && typeof optBg === 'object' && typeof optBg.url === 'string' && optBg.url.trim()) {{
    return {{
      ...base,
      enabled: optBg.enabled !== false,
      source: 'url',
      url: optBg.url.trim(),
      opacity: clampNum(optBg.opacity, 0.05, 1, base.opacity),
      surfaceOpacity: clampNum(optBg.surfaceOpacity, 0.15, 0.98, base.surfaceOpacity),
      blur: clampNum(optBg.blur, 0, 24, base.blur),
      fit: optBg.fit || 'cover',
      scope: optBg.scope === 'full' ? 'full' : 'chat',
      textContrast: optBg.textContrast !== false,
    }};
  }}
  return base;
}}
function saveWallpaperMeta(st) {{
  try {{ window.localStorage.setItem(WP_STORAGE_KEY, JSON.stringify(st)); }} catch (_) {{}}
}}

function switchDesktopTheme(fullId) {{
  try {{
    const prev = window.localStorage.getItem('opencode-theme-id');
    window.localStorage.setItem('opencode-theme-id', fullId);
    window.dispatchEvent(
      new StorageEvent('storage', {{
        key: 'opencode-theme-id',
        oldValue: prev,
        newValue: fullId,
      }})
    );
  }} catch (_) {{}}
}}

function customLiveOverrideCss(pluginPrefix, flat) {{
  const id = pluginPrefix + 'custom';
  return (
    ':root[data-theme="' + id + '"][data-color-scheme="dark"]{{' +
    '--v2-background-bg-base:' + flat.bg + ';' +
    '--v2-background-bg-deep:' + darken(flat.bg, 0.28) + ';' +
    '--v2-background-bg-layer-01:' + flat.panel + ';' +
    '--v2-background-bg-layer-02:' + flat.element + ';' +
    '--v2-text-text-base:' + flat.text + ';' +
    '--v2-text-text-muted:' + flat.muted + ';' +
    '--v2-border-border-base:' + flat.border + ';' +
    '--v2-border-border-focus:' + flat.primary + ';' +
    '--background-base:' + flat.bg + ';' +
    '--background-weak:' + flat.panel + ';' +
    '--background-strong:' + darken(flat.bg, 0.28) + ';' +
    '--surface-base:' + flat.panel + ';' +
    '--surface-raised-base:' + flat.element + ';' +
    '--text-strong:' + lighten(flat.text, 0.22) + ';' +
    '--text-base:' + flat.text + ';' +
    '--text-weak:' + flat.muted + ';' +
    '--border-base:' + flat.border + ';' +
    '--border-selected:' + flat.primary + ';' +
    '}}'
  );
}}

function wallpaperTranslucentCss(wp, hasActiveMedia) {{
  if (!wp.enabled || !hasActiveMedia) return '';
  const panelPct = Math.round(clampNum(wp.surfaceOpacity, 0.15, 0.98, 0.84) * 100);
  const raisedPct = Math.min(98, panelPct + 8);
  const chatOnly = wp.scope !== 'full';
  const contrastCss = wp.textContrast !== false
    ? (
      'html.oct-has-wallpaper:root{{' +
      '--text-strong:#ffffff !important;' +
      '--text-base:#f4eef8 !important;' +
      '--text-weak:#d7cde0 !important;' +
      '--v2-text-text-base:#f4eef8 !important;' +
      '--v2-text-text-muted:#d2c7dc !important;' +
      '}}\n' +
      'html.oct-has-wallpaper[data-color-scheme="light"]:root{{' +
      '--text-strong:#09090b !important;' +
      '--text-base:#18181b !important;' +
      '--text-weak:#3f3f46 !important;' +
      '--v2-text-text-base:#18181b !important;' +
      '--v2-text-text-muted:#3f3f46 !important;' +
      '}}\n' +
      'html.oct-has-wallpaper #root{{text-shadow:0 1px 2px rgba(0,0,0,.92),0 0 8px rgba(0,0,0,.65);}}\n' +
      'html.oct-has-wallpaper[data-color-scheme="light"] #root{{text-shadow:0 1px 2px rgba(255,255,255,.9),0 0 8px rgba(255,255,255,.7);}}\n' +
      'html.oct-has-wallpaper pre,html.oct-has-wallpaper code,html.oct-has-wallpaper input,html.oct-has-wallpaper textarea{{text-shadow:none;}}\n'
    )
    : '';
  const titlebarSolidCss = chatOnly
    ? (
      'html.oct-has-wallpaper [data-slot="titlebar-v2"]{{' +
      'background:var(--v2-grey-1200,#0d0b0e) !important;' +
      'border-bottom:1px solid var(--border-base,rgba(255,255,255,.1));' +
      'text-shadow:none !important;' +
      '}}\n' +
      'html.oct-has-wallpaper[data-color-scheme="light"] [data-slot="titlebar-v2"]{{' +
      'background:var(--v2-grey-100,#f2f2f2) !important;' +
      '}}\n' +
      'html.oct-has-wallpaper body::before{{' +
      'content:"";position:fixed;top:0;left:0;right:0;height:var(--oct-titlebar-h,36px);' +
      'background:var(--v2-grey-1200,#0d0b0e);z-index:0;pointer-events:none;' +
      '}}\n' +
      'html.oct-has-wallpaper[data-color-scheme="light"] body::before{{background:var(--v2-grey-100,#f2f2f2);}}\n'
    )
    : '';
  return (
    'html.oct-has-wallpaper:root{{' +
    '--oct-layer1-tint:color-mix(in srgb,var(--v2-grey-1000,#1a1712) ' + panelPct + '%,transparent);' +
    '--oct-layer2-tint:color-mix(in srgb,var(--v2-grey-900,#262019) ' + raisedPct + '%,transparent);' +
    '--v2-background-bg-base:transparent !important;' +
    '--v2-background-bg-deep:transparent !important;' +
    '--v2-background-bg-layer-01:var(--oct-layer1-tint) !important;' +
    '--v2-background-bg-layer-02:var(--oct-layer2-tint) !important;' +
    '--background-base:transparent !important;' +
    '--background-strong:transparent !important;' +
    '--background-weak:var(--oct-layer1-tint) !important;' +
    '--surface-base:var(--oct-layer1-tint) !important;' +
    '--surface-raised-base:var(--oct-layer2-tint) !important;' +
    '}}\n' +
    'html.oct-has-wallpaper[data-color-scheme="light"]:root{{' +
    '--oct-layer1-tint:color-mix(in srgb,var(--v2-grey-100,#f2f2f2) ' + panelPct + '%,transparent);' +
    '--oct-layer2-tint:color-mix(in srgb,var(--v2-grey-200,#eaeaea) ' + raisedPct + '%,transparent);' +
    '}}\n' +
    'html.oct-has-wallpaper[data-color-scheme="light"] #oct-wallpaper-layer,' +
    'html.oct-has-wallpaper[data-color-scheme="light"] #oct-wallpaper-scrim{{background:#fafafa;}}\n' +
    titlebarSolidCss +
    contrastCss
  );
}}

const definition = {{
  i18n: {{
    en: {{{i18n_en}}},
    vi: {{{i18n_vi}}},
  }},
  setup(ctx) {{
    const pluginPrefix = (ctx && ctx.id ? ctx.id : '{plugin_id}') + ':';
    const opts = (ctx && ctx.options) || {{}};

    const [customFlat, setCustomFlat] = createSignal(loadSavedCustom());
    const [cssState, setCssState] = createSignal(loadSavedCss(opts.css));
    const [wpState, setWpState] = createSignal(loadSavedWallpaper(opts.background));
    const [wpResolvedUrl, setWpResolvedUrl] = createSignal('');
    let activeObjectUrl = '';

    function revokeObjectUrl() {{
      if (activeObjectUrl && typeof URL !== 'undefined' && URL.revokeObjectURL) {{
        try {{ URL.revokeObjectURL(activeObjectUrl); }} catch (_) {{}}
      }}
      activeObjectUrl = '';
    }}

    function syncWallpaperDom(wp, mediaUrl) {{
      if (typeof document === 'undefined' || !document.documentElement) return;
      const existing = document.getElementById('oct-wallpaper-layer');
      const isYt = Boolean(mediaUrl && extractYouTubeId(mediaUrl));
      const active = Boolean(wp.enabled && mediaUrl && !isYt);
      if (document.documentElement.classList) {{
        document.documentElement.classList.toggle('oct-has-wallpaper', active);
      }}
      if (!active) {{
        if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
        return;
      }}
      const mount = () => {{
        if (!document.body) return;
        let layer = document.getElementById('oct-wallpaper-layer');
        if (!layer) {{
          layer = document.createElement('div');
          layer.id = 'oct-wallpaper-layer';
          if (document.body.firstChild) document.body.insertBefore(layer, document.body.firstChild);
          else document.body.appendChild(layer);
        }}
        const wantTag = isVideoSource(mediaUrl, wp.mime) ? 'video' : 'img';
        const curEl = layer.firstChild;
        const curTag = curEl && curEl.tagName ? curEl.tagName.toLowerCase() : '';
        let el = curEl;
        if (!el || curTag !== wantTag) {{
          while (layer.firstChild) layer.removeChild(layer.firstChild);
          el = document.createElement(wantTag);
          if (wantTag === 'video') {{
            el.autoplay = true;
            el.loop = true;
            el.muted = true;
            el.playsInline = true;
          }} else {{
            el.alt = '';
          }}
          el.addEventListener('error', () => {{
            const msgEl = document.getElementById('oct-wp-status');
            if (msgEl) msgEl.textContent = ctx.t('wp.err');
          }});
          layer.appendChild(el);
        }}
        if (el.src !== mediaUrl) {{
          el.src = mediaUrl;
          if (wantTag === 'video' && typeof el.play === 'function') {{
            try {{ el.play().catch(() => {{}}); }} catch (_) {{}}
          }}
        }}
        el.style.opacity = '1';
        el.style.objectFit = wp.fit || 'cover';
        el.style.filter = wp.blur > 0 ? ('blur(' + wp.blur + 'px)') : 'none';

        // Position wallpaper layer: below titlebar/tabs in 'chat' mode, or full-bleed in 'full' mode
        let topPx = 0;
        if (wp.scope !== 'full') {{
          const tb = typeof document.querySelector === 'function' ? document.querySelector('[data-slot="titlebar-v2"]') : null;
          if (tb && typeof tb.getBoundingClientRect === 'function') {{
            const rect = tb.getBoundingClientRect();
            topPx = rect && rect.height > 0 ? Math.round(rect.bottom) : 36;
          }} else {{
            topPx = 36;
          }}
        }}
        layer.style.top = topPx + 'px';
        if (document.documentElement.style && typeof document.documentElement.style.setProperty === 'function') {{
          document.documentElement.style.setProperty('--oct-titlebar-h', topPx + 'px');
        }}

        // Single non-stacking scrim overlay controlled by wp.opacity
        let scrim = document.getElementById('oct-wallpaper-scrim');
        if (!scrim) {{
          scrim = document.createElement('div');
          scrim.id = 'oct-wallpaper-scrim';
          layer.appendChild(scrim);
        }}
        scrim.style.opacity = String(1 - clampNum(wp.opacity, 0.05, 1, 0.45));
      }};
      if (document.body) mount();
      else document.addEventListener('DOMContentLoaded', mount, {{ once: true }});
    }}

    function refreshWallpaper(nextWp) {{
      setWpState(nextWp);
      saveWallpaperMeta(nextWp);
      if (nextWp.source === 'url' && nextWp.url) {{
        revokeObjectUrl();
        setWpResolvedUrl(nextWp.url);
        syncWallpaperDom(nextWp, nextWp.url);
      }} else if (nextWp.source === 'local') {{
        syncWallpaperDom(nextWp, wpResolvedUrl());
      }} else {{
        revokeObjectUrl();
        setWpResolvedUrl('');
        syncWallpaperDom(nextWp, '');
      }}
    }}

    // Initial wallpaper mount (URL or persisted IndexedDB local file)
    const initWp = wpState();
    if (initWp.source === 'url' && initWp.url) {{
      setWpResolvedUrl(initWp.url);
      syncWallpaperDom(initWp, initWp.url);
    }} else if (initWp.source === 'local') {{
      idbGetWallpaper()
        .then((rec) => {{
          if (rec && rec.blob && typeof URL !== 'undefined' && URL.createObjectURL) {{
            revokeObjectUrl();
            activeObjectUrl = URL.createObjectURL(rec.blob);
            setWpResolvedUrl(activeObjectUrl);
            syncWallpaperDom(wpState(), activeObjectUrl);
          }}
        }})
        .catch(() => {{}});
    }}

    // 1. Built-in presets
    const allThemes = BUILTIN_THEMES.slice();
    for (let i = 0; i < BUILTIN_THEMES.length; i++) {{
      ctx.add(Theme, BUILTIN_THEMES[i]);
    }}

    // 2. Extra user themes declared in opencode.jsonc plugin options
    const optThemes = Array.isArray(opts.themes) ? opts.themes : [];
    for (let i = 0; i < optThemes.length; i++) {{
      const entry = optThemes[i];
      if (!entry || typeof entry !== 'object') continue;
      const dt = entry.dark && entry.light ? entry : toDesktopTheme(entry);
      if (!dt.id || !dt.name) continue;
      allThemes.push(dt);
      ctx.add(Theme, dt);
    }}

    // 3. Reactive Custom theme + Styles (Polish + Live Custom + Wallpaper Transparency + User Custom CSS)
    ctx.add(Theme, () => toDesktopTheme(customFlat()));
    ctx.add(Style, POLISH_CSS);
    ctx.add(Style, () => customLiveOverrideCss(pluginPrefix, customFlat()));
    ctx.add(Style, () => wallpaperTranslucentCss(wpState(), Boolean(wpResolvedUrl())));
    ctx.add(Style, () => {{
      const st = cssState();
      return st.enabled && st.code ? st.code : '';
    }});

    // 4. Command Palette commands
    const themeIds = allThemes.map((t) => pluginPrefix + t.id);
    themeIds.push(pluginPrefix + 'custom');

    ctx.add(Command, () => ({{
      id: 'cycle-theme',
      get title() {{ return ctx.t('cycle.title'); }},
      get description() {{ return ctx.t('cycle.desc'); }},
      get group() {{ return ctx.t('group'); }},
      keywords: 'theme palette color custom ember',
      section: 'general',
      run() {{
        let cur = '';
        try {{ cur = window.localStorage.getItem('opencode-theme-id') || ''; }} catch (_) {{}}
        const idx = themeIds.indexOf(cur);
        switchDesktopTheme(themeIds[(idx + 1) % themeIds.length]);
      }},
    }}));

    ctx.add(Command, () => ({{
      id: 'toggle-wallpaper',
      get title() {{ return ctx.t('wp.toggle.title'); }},
      get description() {{ return ctx.t('wp.toggle.desc'); }},
      get group() {{ return ctx.t('group'); }},
      keywords: 'wallpaper background image gif video',
      section: 'general',
      run() {{
        const cur = wpState();
        refreshWallpaper({{ ...cur, enabled: !cur.enabled }});
      }},
    }}));

    for (let i = 0; i < allThemes.length; i++) {{
      const theme = allThemes[i];
      const titleKey = 'pick.' + theme.id + '.title';
      ctx.add(Command, () => ({{
        id: 'theme-' + theme.id,
        get title() {{
          const tr = ctx.t(titleKey);
          return tr === titleKey ? ('Apply Theme: ' + theme.name) : tr;
        }},
        get group() {{ return ctx.t('group'); }},
        keywords: 'theme ' + theme.id + ' ' + theme.name,
        section: 'general',
        run() {{ switchDesktopTheme(pluginPrefix + theme.id); }},
      }}));
    }}

    // 5. Native Settings Page: Settings > Custom Theme
    if (SettingsPage) {{
      ctx.add(SettingsPage, () => ({{
        id: 'custom-theme',
        get title() {{ return ctx.t('settings.title'); }},
        icon: 'outline-sliders',
        entries: [{{
          id: 'custom-theme',
          get title() {{ return ctx.t('settings.title'); }},
          get description() {{ return ctx.t('settings.desc'); }},
          keywords: 'theme custom color palette wallpaper background gif video css appearance',
        }}],
        render() {{
          const root = document.createElement('div');
          root.className = 'oct-wrap';

          const header = document.createElement('div');
          const h1 = document.createElement('h2');
          h1.className = 'oct-h1';
          h1.textContent = ctx.t('settings.title');
          const sub = document.createElement('p');
          sub.className = 'oct-sub';
          sub.textContent = ctx.t('settings.desc');
          header.appendChild(h1);
          header.appendChild(sub);
          root.appendChild(header);

          // ---- Section 1: Background Wallpaper (Image / Animated GIF / WebP / Video) ----
          const wpSec = document.createElement('div');
          wpSec.className = 'oct-section';
          const wpHead = document.createElement('div');
          wpHead.className = 'oct-row-head';
          const wpLbl = document.createElement('div');
          wpLbl.className = 'oct-label';
          wpLbl.textContent = ctx.t('wp.section');
          const wpEnableWrap = document.createElement('label');
          wpEnableWrap.className = 'oct-toggle';
          const wpEnableChk = document.createElement('input');
          wpEnableChk.type = 'checkbox';
          wpEnableChk.checked = wpState().enabled;
          wpEnableChk.addEventListener('change', () => {{
            refreshWallpaper({{ ...wpState(), enabled: wpEnableChk.checked }});
          }});
          const wpEnableTxt = document.createElement('span');
          wpEnableTxt.textContent = ctx.t('wp.enable');
          wpEnableWrap.appendChild(wpEnableChk);
          wpEnableWrap.appendChild(wpEnableTxt);
          wpHead.appendChild(wpLbl);
          wpHead.appendChild(wpEnableWrap);
          wpSec.appendChild(wpHead);

          const wpStatus = document.createElement('span');
          wpStatus.id = 'oct-wp-status';
          wpStatus.className = 'oct-msg';
          const curWp = wpState();
          wpStatus.textContent =
            curWp.source === 'local'
              ? (curWp.fileName || 'Local media')
              : curWp.source === 'url'
              ? curWp.url
              : ctx.t('wp.none');

          // File upload + Remove
          const wpFileRow = document.createElement('div');
          wpFileRow.className = 'oct-actions';
          const fileInput = document.createElement('input');
          fileInput.type = 'file';
          fileInput.accept = 'image/*,video/mp4,video/webm,.gif,.webp,.png,.jpg,.jpeg,.avif,.mp4,.webm';
          fileInput.style.display = 'none';
          const uploadBtn = document.createElement('button');
          uploadBtn.type = 'button';
          uploadBtn.className = 'oct-btn oct-btn-primary';
          uploadBtn.textContent = ctx.t('wp.upload');
          uploadBtn.addEventListener('click', () => fileInput.click());

          fileInput.addEventListener('change', () => {{
            const file = fileInput.files && fileInput.files[0];
            if (!file) return;
            const mime = file.type || '';
            idbPutWallpaper({{ blob: file, name: file.name, mime }})
              .then(() => {{
                revokeObjectUrl();
                if (typeof URL !== 'undefined' && URL.createObjectURL) {{
                  activeObjectUrl = URL.createObjectURL(file);
                  setWpResolvedUrl(activeObjectUrl);
                }}
                wpEnableChk.checked = true;
                const next = {{
                  ...wpState(),
                  enabled: true,
                  source: 'local',
                  url: '',
                  fileName: file.name,
                  mime,
                }};
                refreshWallpaper(next);
                wpStatus.textContent = ctx.t('wp.saved') + ' (' + file.name + ')';
              }})
              .catch(() => {{
                // Fallback to Data URL if IndexedDB unavailable
                if (typeof FileReader !== 'undefined') {{
                  const fr = new FileReader();
                  fr.onload = () => {{
                    wpEnableChk.checked = true;
                    const dataUrl = String(fr.result || '');
                    refreshWallpaper({{ ...wpState(), enabled: true, source: 'url', url: dataUrl, fileName: file.name, mime }});
                    wpStatus.textContent = ctx.t('wp.saved') + ' (' + file.name + ')';
                  }};
                  fr.readAsDataURL(file);
                }}
              }});
          }});

          const clearWpBtn = document.createElement('button');
          clearWpBtn.type = 'button';
          clearWpBtn.className = 'oct-btn';
          clearWpBtn.textContent = ctx.t('wp.clear');
          clearWpBtn.addEventListener('click', () => {{
            idbDeleteWallpaper().catch(() => {{}});
            refreshWallpaper({{ ...wpState(), source: 'none', url: '', fileName: '', mime: '' }});
            wpStatus.textContent = ctx.t('wp.removed');
          }});

          wpFileRow.appendChild(fileInput);
          wpFileRow.appendChild(uploadBtn);
          wpFileRow.appendChild(clearWpBtn);
          wpSec.appendChild(wpFileRow);

          // Direct URL input
          const wpUrlRow = document.createElement('div');
          wpUrlRow.className = 'oct-actions';
          const urlInput = document.createElement('input');
          urlInput.type = 'text';
          urlInput.className = 'oct-input oct-url';
          urlInput.placeholder = ctx.t('wp.url.placeholder');
          urlInput.value = curWp.source === 'url' ? curWp.url : '';
          const urlBtn = document.createElement('button');
          urlBtn.type = 'button';
          urlBtn.className = 'oct-btn';
          urlBtn.textContent = ctx.t('wp.url.apply');
          urlBtn.addEventListener('click', () => {{
            const u = urlInput.value.trim();
            if (!u) return;
            if (extractYouTubeId(u)) {{
              wpStatus.textContent = ctx.t('wp.yt');
              return;
            }}
            wpEnableChk.checked = true;
            refreshWallpaper({{ ...wpState(), enabled: true, source: 'url', url: u, fileName: '', mime: '' }});
            wpStatus.textContent = ctx.t('wp.saved');
          }});
          wpUrlRow.appendChild(urlInput);
          wpUrlRow.appendChild(urlBtn);
          wpSec.appendChild(wpUrlRow);

          // Sliders: Opacity, Panel Darkness, Blur, Fit
          const sliders = document.createElement('div');
          sliders.className = 'oct-sliders';

          function makeSlider(labelText, min, max, step, initVal, fmt, onChange) {{
            const box = document.createElement('div');
            box.className = 'oct-slider-box';
            const top = document.createElement('div');
            top.className = 'oct-slider-top';
            const l = document.createElement('span');
            l.textContent = labelText;
            const v = document.createElement('span');
            v.textContent = fmt(initVal);
            top.appendChild(l);
            top.appendChild(v);
            const rng = document.createElement('input');
            rng.type = 'range';
            rng.className = 'oct-range';
            rng.min = String(min);
            rng.max = String(max);
            rng.step = String(step);
            rng.value = String(initVal);
            rng.addEventListener('input', () => {{
              const num = Number(rng.value);
              v.textContent = fmt(num);
              onChange(num);
            }});
            box.appendChild(top);
            box.appendChild(rng);
            return box;
          }}

          sliders.appendChild(
            makeSlider(ctx.t('wp.opacity'), 5, 100, 1, Math.round(curWp.opacity * 100), (n) => n + '%', (n) => {{
              refreshWallpaper({{ ...wpState(), opacity: n / 100 }});
            }})
          );
          sliders.appendChild(
            makeSlider(ctx.t('wp.surface'), 20, 96, 1, Math.round(curWp.surfaceOpacity * 100), (n) => n + '%', (n) => {{
              refreshWallpaper({{ ...wpState(), surfaceOpacity: n / 100 }});
            }})
          );
          sliders.appendChild(
            makeSlider(ctx.t('wp.blur'), 0, 24, 1, curWp.blur, (n) => n + 'px', (n) => {{
              refreshWallpaper({{ ...wpState(), blur: n }});
            }})
          );

          const fitBox = document.createElement('div');
          fitBox.className = 'oct-slider-box';
          const fitLbl = document.createElement('span');
          fitLbl.textContent = ctx.t('wp.fit');
          const fitSel = document.createElement('select');
          fitSel.className = 'oct-select';
          ['cover', 'contain', 'fill'].forEach((m) => {{
            const o = document.createElement('option');
            o.value = m;
            o.textContent = m;
            if (m === curWp.fit) o.selected = true;
            fitSel.appendChild(o);
          }});
          fitSel.addEventListener('change', () => {{
            refreshWallpaper({{ ...wpState(), fit: fitSel.value }});
          }});
          fitBox.appendChild(fitLbl);
          fitBox.appendChild(fitSel);
          sliders.appendChild(fitBox);

          // Wallpaper Scope selector: Chat area only (below tabs) vs Full window
          const scopeBox = document.createElement('div');
          scopeBox.className = 'oct-slider-box';
          const scopeLbl = document.createElement('span');
          scopeLbl.textContent = ctx.t('wp.scope');
          const scopeSel = document.createElement('select');
          scopeSel.className = 'oct-select';
          [
            ['chat', ctx.t('wp.scope.chat')],
            ['full', ctx.t('wp.scope.full')],
          ].forEach(([val, label]) => {{
            const o = document.createElement('option');
            o.value = val;
            o.textContent = label;
            if (val === (curWp.scope || 'chat')) o.selected = true;
            scopeSel.appendChild(o);
          }});
          scopeSel.addEventListener('change', () => {{
            refreshWallpaper({{ ...wpState(), scope: scopeSel.value }});
          }});
          scopeBox.appendChild(scopeLbl);
          scopeBox.appendChild(scopeSel);
          sliders.appendChild(scopeBox);

          // Text contrast boost toggle
          const contrastBox = document.createElement('div');
          contrastBox.className = 'oct-slider-box';
          const contrastLbl = document.createElement('label');
          contrastLbl.className = 'oct-toggle';
          const contrastChk = document.createElement('input');
          contrastChk.type = 'checkbox';
          contrastChk.checked = curWp.textContrast !== false;
          contrastChk.addEventListener('change', () => {{
            refreshWallpaper({{ ...wpState(), textContrast: contrastChk.checked }});
          }});
          const contrastTxt = document.createElement('span');
          contrastTxt.textContent = ctx.t('wp.contrast');
          contrastLbl.appendChild(contrastChk);
          contrastLbl.appendChild(contrastTxt);
          contrastBox.appendChild(contrastLbl);
          sliders.appendChild(contrastBox);

          wpSec.appendChild(sliders);
          wpSec.appendChild(wpStatus);
          root.appendChild(wpSec);

          // ---- Section 2: Custom CSS Editor ----
          const cssSec = document.createElement('div');
          cssSec.className = 'oct-section';
          const cssHead = document.createElement('div');
          cssHead.className = 'oct-row-head';
          const cssLbl = document.createElement('div');
          cssLbl.className = 'oct-label';
          cssLbl.textContent = ctx.t('css.section');
          const cssEnableWrap = document.createElement('label');
          cssEnableWrap.className = 'oct-toggle';
          const cssEnableChk = document.createElement('input');
          cssEnableChk.type = 'checkbox';
          cssEnableChk.checked = cssState().enabled;
          cssEnableChk.addEventListener('change', () => {{
            const next = {{ ...cssState(), enabled: cssEnableChk.checked }};
            setCssState(next);
            saveCssState(next);
          }});
          const cssEnableTxt = document.createElement('span');
          cssEnableTxt.textContent = ctx.t('css.enable');
          cssEnableWrap.appendChild(cssEnableChk);
          cssEnableWrap.appendChild(cssEnableTxt);
          cssHead.appendChild(cssLbl);
          cssHead.appendChild(cssEnableWrap);
          cssSec.appendChild(cssHead);

          const cssArea = document.createElement('textarea');
          cssArea.className = 'oct-textarea';
          cssArea.placeholder = ctx.t('css.placeholder');
          cssArea.value = cssState().code;
          const cssStatus = document.createElement('span');
          cssStatus.className = 'oct-msg';

          function applyUserCss() {{
            const next = {{ enabled: cssEnableChk.checked, code: cssArea.value }};
            setCssState(next);
            saveCssState(next);
            cssStatus.textContent = ctx.t('css.applied');
          }}
          cssArea.addEventListener('keydown', (e) => {{
            if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {{
              e.preventDefault();
              applyUserCss();
            }}
          }});
          cssSec.appendChild(cssArea);

          const snipRow = document.createElement('div');
          snipRow.className = 'oct-snippets';
          const snipLbl = document.createElement('span');
          snipLbl.textContent = ctx.t('css.snippets');
          snipRow.appendChild(snipLbl);
          CSS_SNIPPETS.forEach((s) => {{
            const chip = document.createElement('button');
            chip.type = 'button';
            chip.className = 'oct-chip';
            chip.textContent = '+ ' + s.label;
            chip.addEventListener('click', () => {{
              cssArea.value = (cssArea.value ? cssArea.value.trimEnd() + '\n\n' : '') + s.code;
              cssEnableChk.checked = true;
              applyUserCss();
            }});
            snipRow.appendChild(chip);
          }});
          cssSec.appendChild(snipRow);

          const cssActions = document.createElement('div');
          cssActions.className = 'oct-actions';
          const cssApplyBtn = document.createElement('button');
          cssApplyBtn.type = 'button';
          cssApplyBtn.className = 'oct-btn oct-btn-primary';
          cssApplyBtn.textContent = ctx.t('css.apply');
          cssApplyBtn.addEventListener('click', applyUserCss);
          const cssClearBtn = document.createElement('button');
          cssClearBtn.type = 'button';
          cssClearBtn.className = 'oct-btn';
          cssClearBtn.textContent = ctx.t('css.clear');
          cssClearBtn.addEventListener('click', () => {{
            cssArea.value = '';
            applyUserCss();
          }});
          cssActions.appendChild(cssApplyBtn);
          cssActions.appendChild(cssClearBtn);
          cssActions.appendChild(cssStatus);
          cssSec.appendChild(cssActions);
          root.appendChild(cssSec);

          // ---- Section 3: Presets ----
          const presetSec = document.createElement('div');
          presetSec.className = 'oct-section';
          const pLbl = document.createElement('div');
          pLbl.className = 'oct-label';
          pLbl.textContent = ctx.t('settings.presets');
          presetSec.appendChild(pLbl);
          const pGrid = document.createElement('div');
          pGrid.className = 'oct-presets';

          const fieldInputs = {{}};
          let nameInput = null;
          let statusEl = null;

          function syncEditorFrom(flat) {{
            if (nameInput) nameInput.value = flat.name || 'Custom';
            Object.keys(fieldInputs).forEach((k) => {{
              const pair = fieldInputs[k];
              const v = flat[k] || '#12100e';
              pair.color.value = v;
              pair.hex.value = v;
            }});
          }}

          function updateCustom(patch, applyNow) {{
            const next = normalizeFlatTheme({{ ...customFlat(), ...patch, id: 'custom' }});
            if (patch.name !== undefined) next.name = patch.name || 'Custom';
            setCustomFlat(next);
            saveCustom(next);
            if (applyNow) switchDesktopTheme(pluginPrefix + 'custom');
          }}

          BUILTIN_PRESETS.forEach((p) => {{
            const b = document.createElement('button');
            b.type = 'button';
            b.className = 'oct-preset';
            b.innerHTML =
              '<span class="oct-dots">' +
              '<span class="oct-dot" style="background:' + p.bg + '"></span>' +
              '<span class="oct-dot" style="background:' + p.primary + '"></span>' +
              '<span class="oct-dot" style="background:' + p.accent + '"></span>' +
              '</span><span>' + p.name + '</span>';
            b.addEventListener('click', () => {{
              switchDesktopTheme(pluginPrefix + p.id);
              const cloned = {{ ...p, id: 'custom', name: p.name + ' Custom' }};
              setCustomFlat(cloned);
              saveCustom(cloned);
              syncEditorFrom(cloned);
              if (statusEl) statusEl.textContent = ctx.t('settings.applied') + ' (' + p.name + ')';
            }});
            pGrid.appendChild(b);
          }});
          presetSec.appendChild(pGrid);
          root.appendChild(presetSec);

          // ---- Section 4: Live Color Palette Editor ----
          const editSec = document.createElement('div');
          editSec.className = 'oct-section';
          const eLbl = document.createElement('div');
          eLbl.className = 'oct-label';
          eLbl.textContent = ctx.t('settings.editor');
          editSec.appendChild(eLbl);

          const nameRow = document.createElement('div');
          nameRow.style.cssText = 'display:flex;align-items:center;gap:10px;font-size:13px;';
          const nSpan = document.createElement('span');
          nSpan.textContent = ctx.t('settings.name');
          nameInput = document.createElement('input');
          nameInput.type = 'text';
          nameInput.className = 'oct-input oct-name';
          nameInput.value = customFlat().name || 'Custom';
          nameInput.addEventListener('input', () => updateCustom({{ name: nameInput.value }}, false));
          nameRow.appendChild(nSpan);
          nameRow.appendChild(nameInput);
          editSec.appendChild(nameRow);

          const grid = document.createElement('div');
          grid.className = 'oct-grid';
          const fields = ['primary', 'bg', 'panel', 'element', 'text', 'muted', 'accent', 'border'];
          fields.forEach((key) => {{
            const row = document.createElement('div');
            row.className = 'oct-field';
            const lbl = document.createElement('span');
            lbl.textContent = ctx.t('field.' + key);
            const box = document.createElement('div');
            box.className = 'oct-inputs';
            const col = document.createElement('input');
            col.type = 'color';
            col.className = 'oct-color';
            col.value = customFlat()[key];
            const hex = document.createElement('input');
            hex.type = 'text';
            hex.className = 'oct-hex';
            hex.value = customFlat()[key];
            col.addEventListener('input', () => {{
              hex.value = col.value;
              updateCustom({{ [key]: col.value }}, true);
            }});
            hex.addEventListener('change', () => {{
              const valid = parseHex(hex.value, customFlat()[key]);
              hex.value = valid;
              col.value = valid;
              updateCustom({{ [key]: valid }}, true);
            }});
            fieldInputs[key] = {{ color: col, hex: hex }};
            box.appendChild(col);
            box.appendChild(hex);
            row.appendChild(lbl);
            row.appendChild(box);
            grid.appendChild(row);
          }});
          editSec.appendChild(grid);

          const actions = document.createElement('div');
          actions.className = 'oct-actions';

          const applyBtn = document.createElement('button');
          applyBtn.type = 'button';
          applyBtn.className = 'oct-btn oct-btn-primary';
          applyBtn.textContent = ctx.t('settings.apply');
          applyBtn.addEventListener('click', () => {{
            updateCustom({{}}, true);
            if (statusEl) statusEl.textContent = ctx.t('settings.applied');
          }});

          const resetBtn = document.createElement('button');
          resetBtn.type = 'button';
          resetBtn.className = 'oct-btn';
          resetBtn.textContent = ctx.t('settings.reset');
          resetBtn.addEventListener('click', () => {{
            const def = {{ ...normalizeFlatTheme(BUILTIN_PRESETS[0]), id: 'custom', name: 'Custom' }};
            setCustomFlat(def);
            saveCustom(def);
            syncEditorFrom(def);
            switchDesktopTheme(pluginPrefix + 'custom');
          }});

          const exportBtn = document.createElement('button');
          exportBtn.type = 'button';
          exportBtn.className = 'oct-btn';
          exportBtn.textContent = ctx.t('settings.export');
          exportBtn.addEventListener('click', () => {{
            const json = JSON.stringify(customFlat(), null, 2);
            if (navigator.clipboard && navigator.clipboard.writeText) {{
              navigator.clipboard.writeText(json).catch(() => {{}});
            }}
            if (statusEl) statusEl.textContent = ctx.t('settings.copied');
          }});

          const importBtn = document.createElement('button');
          importBtn.type = 'button';
          importBtn.className = 'oct-btn';
          importBtn.textContent = ctx.t('settings.import');
          importBtn.addEventListener('click', () => {{
            const raw = window.prompt('Paste theme JSON (flat object or opencode theme.json):');
            if (!raw) return;
            try {{
              const parsed = JSON.parse(raw);
              const next = normalizeFlatTheme({{ ...parsed, id: 'custom' }});
              setCustomFlat(next);
              saveCustom(next);
              syncEditorFrom(next);
              switchDesktopTheme(pluginPrefix + 'custom');
              if (statusEl) statusEl.textContent = ctx.t('settings.applied');
            }} catch (_) {{
              if (statusEl) statusEl.textContent = 'Invalid JSON';
            }}
          }});

          statusEl = document.createElement('span');
          statusEl.className = 'oct-msg';

          actions.appendChild(applyBtn);
          actions.appendChild(resetBtn);
          actions.appendChild(exportBtn);
          actions.appendChild(importBtn);
          actions.appendChild(statusEl);
          editSec.appendChild(actions);

          const hint = document.createElement('p');
          hint.className = 'oct-sub';
          hint.textContent = ctx.t('settings.hint');
          editSec.appendChild(hint);

          editSec.appendChild(document.createElement('div'));
          root.appendChild(editSec);
          return root;
        }},
      }}));
    }}

    return () => {{
      revokeObjectUrl();
      if (typeof document !== 'undefined') {{
        const layer = document.getElementById('oct-wallpaper-layer');
        if (layer && layer.parentNode) layer.parentNode.removeChild(layer);
        if (document.documentElement && document.documentElement.classList) {{
          document.documentElement.classList.remove('oct-has-wallpaper');
        }}
      }}
    }};
  }},
}};

module.exports = typeof Plugin === 'object' && Plugin && typeof Plugin.define === 'function'
  ? Plugin.define(definition)
  : definition;
"#,
        themes_array = themes_array,
        presets_array = presets_array,
        polish_css = json_quote(polish_css),
        i18n_en = i18n_en,
        i18n_vi = i18n_vi,
        plugin_id = PLUGIN_ID,
    )
}

/// Minimal zero-dependency OpenCode server plugin shim (v1 + v2 compatible).
pub fn render_server_entry_mjs() -> String {
    format!(
        "// Auto-generated by {id} build.\n\
export async function OpenCodeCustomThemePlugin() {{\n\
  return {{}};\n\
}}\n\
\n\
export default {{\n\
  id: {id_q},\n\
  setup: async () => {{}},\n\
  server: OpenCodeCustomThemePlugin,\n\
}};\n",
        id = PLUGIN_ID,
        id_q = json_quote(PLUGIN_ID),
    )
}

/// Build `dist/theme_payload.js`, `dist/gui-experimental.cjs`, and `dist/server.mjs`.
pub fn build_all(root: &Path) -> io::Result<BuildOutput> {
    let started = Instant::now();
    let themes = theme::load_all_themes(root);
    let core = fs::read_to_string(root.join("engine").join("core.js"))?;
    let engine_cfg = build_engine_config(&themes);

    let payload = format!(
        "(function(){{window.__OPENCODE_THEME_CONFIG__={};\n{}\n}})();",
        engine_cfg, core
    );
    if payload.len() > 512 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "theme_payload.js exceeds the 512 KiB budget — move heavy assets behind the media server",
        ));
    }

    let dist = root.join("dist");
    fs::create_dir_all(&dist)?;

    let payload_path = dist.join("theme_payload.js");
    fs::write(&payload_path, &payload)?;

    let gui_cjs = render_gui_plugin_cjs(&themes);
    let gui_plugin_path = dist.join("gui-experimental.cjs");
    fs::write(&gui_plugin_path, &gui_cjs)?;

    let server_mjs = render_server_entry_mjs();
    let server_entry_path = dist.join("server.mjs");
    fs::write(&server_entry_path, &server_mjs)?;

    println!(
        "built {} theme(s) in {:?}:",
        themes.len(),
        started.elapsed()
    );
    println!(
        "  payload:    {} ({} bytes)",
        payload_path.display(),
        payload.len()
    );
    println!(
        "  gui plugin: {} ({} bytes)",
        gui_plugin_path.display(),
        gui_cjs.len()
    );
    println!("  server:     {}", server_entry_path.display());

    Ok(BuildOutput {
        payload_path,
        payload_bytes: payload.len(),
        gui_plugin_path,
        gui_plugin_bytes: gui_cjs.len(),
        server_entry_path,
        theme_count: themes.len(),
    })
}

pub fn build_payload(root: &Path) -> io::Result<PathBuf> {
    Ok(build_all(root)?.payload_path)
}

pub fn cmd_build() -> io::Result<()> {
    build_all(&crate::daemon::project_root())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_valid_gui_plugin_and_server_shim() {
        let themes = vec![ThemeDef::default_ember()];
        let cjs = render_gui_plugin_cjs(&themes);
        assert!(cjs.contains("require('@opencode/plugin/gui')"));
        assert!(cjs.contains("require('solid-js')"));
        assert!(cjs.contains("ctx.add(Theme, BUILTIN_THEMES[i])"));
        assert!(cjs.contains("ctx.add(SettingsPage"));
        assert!(cjs.contains("oct-wallpaper-layer"));
        assert!(cjs.contains("toggle-wallpaper"));
        assert!(cjs.contains("opts.themes"));
        assert!(cjs.contains("opts.css"));
        assert!(cjs.contains("opts.background"));
        assert!(cjs.contains("\"id\":\"ember\""));
        assert!(cjs.contains("cycle-theme"));

        let srv = render_server_entry_mjs();
        assert!(srv.contains("id: \"opencode-custom-theme\""));
        assert!(srv.contains("export default"));
    }
}
