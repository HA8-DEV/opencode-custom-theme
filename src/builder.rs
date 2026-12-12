//! Artifact builder (std-only, zero external crates):
//!
//! Produces all three runtime artifacts from `themes/*.json` + `engine/core.js`:
//!   1. `dist/theme_payload.js`      — CDP injection bundle (<= 512 KiB budget)
//!   2. `dist/gui-experimental.cjs`  — Native OpenCode Desktop GUI plugin
//!      - Registers all built-in presets in Settings › Appearance › Theme
//!      - Supports user-defined themes via `opencode.jsonc` plugin options (`themes: [...]`)
//!      - Adds a native **Settings › Custom Theme** visual color editor (live preview,
//!        preset cloning, hex inputs, Export/Import JSON, persisted to localStorage)
//!      - Adds scoped scrollbar/selection polish CSS and Command Palette shortcuts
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
\"open.title\":\"Customize Theme Colors\",\
\"open.desc\":\"Open the live Custom Theme color editor in Settings\",\
\"group\":\"Custom Theme\",\
\"settings.title\":\"Custom Theme\",\
\"settings.desc\":\"Pick a preset or customize colors live without editing files\",\
\"settings.presets\":\"Presets\",\
\"settings.editor\":\"Live Custom Theme Editor\",\
\"settings.name\":\"Theme Name\",\
\"settings.apply\":\"Apply Custom Theme\",\
\"settings.reset\":\"Reset\",\
\"settings.export\":\"Copy JSON\",\
\"settings.import\":\"Import JSON\",\
\"settings.copied\":\"Copied!\",\
\"settings.applied\":\"Applied!\",\
\"settings.hint\":\"Changes update live when Custom is active. You can also define extra themes in opencode.jsonc plugin options.\",\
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
\"open.title\":\"Tùy chỉnh màu giao diện\",\
\"open.desc\":\"Mở trình chỉnh màu trực tiếp trong Cài đặt\",\
\"group\":\"Giao diện tùy chỉnh\",\
\"settings.title\":\"Giao diện tùy chỉnh\",\
\"settings.desc\":\"Chọn preset hoặc tự chỉnh màu trực tiếp ngay trong OpenCode\",\
\"settings.presets\":\"Bộ màu có sẵn\",\
\"settings.editor\":\"Trình chỉnh màu trực tiếp\",\
\"settings.name\":\"Tên theme\",\
\"settings.apply\":\"Áp dụng theme tùy chỉnh\",\
\"settings.reset\":\"Đặt lại\",\
\"settings.export\":\"Sao chép JSON\",\
\"settings.import\":\"Nhập JSON\",\
\"settings.copied\":\"Đã chép!\",\
\"settings.applied\":\"Đã áp dụng!\",\
\"settings.hint\":\"Màu cập nhật trực tiếp khi chọn Custom. Bạn cũng có thể thêm nhiều theme trong opencode.jsonc.\",\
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
        "/* opencode-custom-theme polish & settings layout */\n",
        ":root[data-theme^='opencode-custom-theme:'] *::-webkit-scrollbar{width:8px;height:8px;}\n",
        ":root[data-theme^='opencode-custom-theme:'] *::-webkit-scrollbar-thumb{background:var(--border-base,rgba(255,255,255,.16));border-radius:4px;}\n",
        ":root[data-theme^='opencode-custom-theme:'] *::-webkit-scrollbar-thumb:hover{background:var(--border-selected,rgba(255,180,84,.55));}\n",
        ":root[data-theme^='opencode-custom-theme:'] ::selection{background:color-mix(in srgb,var(--border-selected,#ffb454) 30%,transparent);}\n",
        ".oct-wrap{padding:24px 28px;max-width:760px;display:flex;flex-direction:column;gap:20px;color:var(--text-base,#e8ddcb);}\n",
        ".oct-h1{font-size:20px;font-weight:600;margin:0;color:var(--text-strong,#fff);}\n",
        ".oct-sub{font-size:13px;color:var(--text-weak,#9a8b74);margin:4px 0 0;}\n",
        ".oct-section{background:var(--surface-base,rgba(255,255,255,.03));border:1px solid var(--border-base,rgba(255,255,255,.1));border-radius:10px;padding:16px 18px;display:flex;flex-direction:column;gap:12px;}\n",
        ".oct-label{font-size:12px;font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--text-weak,#9a8b74);}\n",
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
        ".oct-name{padding:6px 10px;border-radius:6px;border:1px solid var(--border-base,rgba(255,255,255,.14));background:var(--background-base,transparent);color:inherit;font-size:13px;width:220px;}\n",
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
  try {{
    window.localStorage.setItem(CUSTOM_STORAGE_KEY, JSON.stringify(flat));
  }} catch (_) {{}}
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

const definition = {{
  i18n: {{
    en: {{{i18n_en}}},
    vi: {{{i18n_vi}}},
  }},
  setup(ctx) {{
    const pluginPrefix = (ctx && ctx.id ? ctx.id : '{plugin_id}') + ':';
    const [customFlat, setCustomFlat] = createSignal(loadSavedCustom());

    // 1. Built-in presets
    const allThemes = BUILTIN_THEMES.slice();
    for (let i = 0; i < BUILTIN_THEMES.length; i++) {{
      ctx.add(Theme, BUILTIN_THEMES[i]);
    }}

    // 2. Extra user themes declared in opencode.jsonc plugin options:
    //    ["github:HA8-DEV/opencode-custom-theme", {{ "themes": [ ... ] }}]
    const optThemes = ctx && ctx.options && Array.isArray(ctx.options.themes) ? ctx.options.themes : [];
    for (let i = 0; i < optThemes.length; i++) {{
      const entry = optThemes[i];
      if (!entry || typeof entry !== 'object') continue;
      const dt = entry.dark && entry.light ? entry : toDesktopTheme(entry);
      if (!dt.id || !dt.name) continue;
      allThemes.push(dt);
      ctx.add(Theme, dt);
    }}

    // 3. Reactive live Custom theme (edited inside Settings > Custom Theme)
    ctx.add(Theme, () => toDesktopTheme(customFlat()));
    ctx.add(Style, POLISH_CSS);
    ctx.add(Style, () => customLiveOverrideCss(pluginPrefix, customFlat()));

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
          keywords: 'theme custom color palette ember appearance',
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

          // Section A: Presets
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

          // Section B: Live Editor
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
          nameInput.className = 'oct-name';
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

          root.appendChild(editSec);
          return root;
        }},
      }}));
    }}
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
        assert!(cjs.contains("ctx.options.themes"));
        assert!(cjs.contains("\"id\":\"ember\""));
        assert!(cjs.contains("cycle-theme"));

        let srv = render_server_entry_mjs();
        assert!(srv.contains("id: \"opencode-custom-theme\""));
        assert!(srv.contains("export default"));
    }
}
