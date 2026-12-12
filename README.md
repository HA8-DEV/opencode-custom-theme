# opencode-custom-theme

Custom theme pack + startup loading companion for **OpenCode Desktop & TUI**.

- **Works natively on stock OpenCode Desktop** (Windows, macOS, Linux) — **no `app.asar` patching**, **no CDP flags**, **zero runtime dependencies**.
- **5 curated themes** with both **Dark** and derived **Light** variants, registered directly inside **Settings › Appearance › Theme**.
- **Command Palette shortcuts** to switch or cycle themes live (English & Vietnamese).
- **Optional Rust CLI** (std-only, builds offline) for installing TUI themes, previewing palettes in terminal, monitoring OpenCode startup timing (`opencode.log`), and running a CDP/media daemon on dev builds.

---

## Included Themes

| ID | Theme Name | Primary Accent | Dark Background | Panel |
|---|---|---|---|---|
| `ember` | **Ember** | `#ffb454` | `#12100e` | `#1a1712` |
| `midnight-jade` | **Midnight Jade** | `#38d9a9` | `#0b1210` | `#111b18` |
| `nordic-frost` | **Nordic Frost** | `#66d9ef` | `#0f141c` | `#151c27` |
| `crimson-noir` | **Crimson Noir** | `#ff4d6d` | `#110c0e` | `#1a1114` |
| `sakura-dusk` | **Sakura Dusk** | `#f78fb3` | `#141019` | `#1d1724` |

---

## Quick Install (OpenCode Desktop — 1 Command)

### Option 1: Install from GitHub (Recommended — no Rust required)

```bash
opencode plugin add github:HA8-DEV/opencode-custom-theme
```

### Option 2: Install from npm (if published)

```bash
opencode plugin add opencode-custom-theme
```

### Option 3: Manual `opencode.jsonc`

Add the package specifier to the `"plugin"` array in `~/.config/opencode/opencode.jsonc`:

```jsonc
{
  "plugin": [
    "github:HA8-DEV/opencode-custom-theme"
  ]
}
```

### Activate Your Theme

1. **Restart OpenCode Desktop** completely so the plugin loads.
2. Open **Settings › Appearance › Theme** and select **Ember**, **Midnight Jade**, **Nordic Frost**, **Crimson Noir**, or **Sakura Dusk**.
3. Or open the **Command Palette** (`Ctrl+Shift+P` / `Cmd+Shift+P`) and run **`Cycle Custom Theme`** (or **`Apply Theme: <Name>`**) to switch themes instantly.

---

## Install TUI Themes & Full Local CLI (Optional)

If you also want the **OpenCode TUI themes**, terminal palette preview, startup loading monitor, or want to build custom themes yourself, clone the repository and build with Rust (`cargo`):

```bash
git clone https://github.com/HA8-DEV/opencode-custom-theme.git
cd opencode-custom-theme
cargo build --release
```

### Windows Quick Setup

```powershell
# Install native Desktop plugin + all TUI themes (recommended):
.\scripts\install-win.ps1

# Or open the interactive bilingual (EN/VI) menu:
.\'opencode custom theme.bat'

# Or pass any CLI subcommand directly through the launcher:
.\'opencode custom theme.bat' status
```

### CLI Commands Reference

```bash
# List all presets with truecolor swatches
opencode-custom-theme themes

# Preview a specific theme palette + loading bar
opencode-custom-theme preview midnight-jade

# Install all TUI themes to ~/.config/opencode/themes/ and set ember active in tui.json
opencode-custom-theme apply --all --set

# Install a single TUI theme and set it active
opencode-custom-theme apply nordic-frost --set

# Rebuild dist/gui-experimental.cjs, dist/server.mjs, and dist/theme_payload.js
opencode-custom-theme build

# Install ONLY the native OpenCode Desktop GUI plugin locally
opencode-custom-theme install-plugin

# Full install: GUI plugin + TUI themes + background CDP/media daemon + Windows ONLOGON task
opencode-custom-theme install

# Check installed themes, plugin registration, CDP port, and media server health
opencode-custom-theme status
opencode-custom-theme verify

# Watch OpenCode startup timeline from ~/.local/share/opencode/log/opencode.log
opencode-custom-theme loading          # live view (Ctrl+C to stop)
opencode-custom-theme loading --once   # one-shot summary (slow gaps >= 250ms flagged)
```

---

## Create Your Own Theme

You can add new themes without touching any Rust or JavaScript code:

1. Duplicate any file in [`themes/`](themes/) — for example `themes/ember.json` → `themes/ocean-glow.json`.
2. Edit `"name"` (lowercase letters, digits, hyphens), `"displayName"`, and the hex values in `"defs"`:
   ```json
   {
     "$schema": "https://opencode.ai/theme.json",
     "name": "ocean-glow",
     "displayName": "Ocean Glow",
     "defs": {
       "bg": "#0a131c",
       "panel": "#101e2b",
       "element": "#182d40",
       "text": "#e2f0fa",
       "muted": "#7ea2bd",
       "primary": "#38bdf8",
       "accent": "#2dd4bf",
       "success": "#4ade80",
       "warning": "#facc15",
       "error": "#f87171",
       "info": "#60a5fa",
       "border": "#213c54",
       "diffAdded": "#22c55e",
       "diffRemoved": "#ef4444",
       "diffContext": "#64829c"
     },
     "theme": {
       "primary": "primary",
       "secondary": "muted",
       "accent": "accent",
       "error": "error",
       "warning": "warning",
       "success": "success",
       "info": "info",
       "text": "text",
       "textMuted": "muted",
       "background": "bg",
       "backgroundPanel": "panel",
       "backgroundElement": "element",
       "border": "border",
       "borderActive": "primary",
       "borderSubtle": "border",
       "diffAdded": "diffAdded",
       "diffRemoved": "diffRemoved",
       "diffContext": "diffContext"
     }
   }
   ```
3. Rebuild and reinstall:
   ```bash
   opencode-custom-theme install-plugin
   opencode-custom-theme apply --all
   ```
4. Restart OpenCode Desktop — **Ocean Glow** (with automatic dark & light variants) appears in **Settings › Appearance › Theme** and the Command Palette.

---

## Uninstall

If you installed via `opencode plugin add`:

```bash
opencode plugin remove github:HA8-DEV/opencode-custom-theme
# or (if installed from npm):
opencode plugin remove opencode-custom-theme
```

If you installed via the local CLI:

```bash
opencode-custom-theme uninstall-plugin   # remove Desktop GUI plugin only
opencode-custom-theme uninstall          # remove GUI plugin, Windows ONLOGON task, and stop daemon
```

---

## How It Works

1. **Native OpenCode Desktop Plugin (`dist/gui-experimental.cjs` + `dist/server.mjs`)**:
   OpenCode Desktop natively loads any active plugin's prebuilt CommonJS `./gui-experimental` bundle via `package.json` `exports`. This plugin registers all themes from `themes/*.json` through `@opencode/plugin/gui`'s `Theme` registry (computing full v1/v2 OKLCH color scales and preloading cached backgrounds into `localStorage` for flicker-free startup), adds subtle scoped scrollbar/selection styling via `Style`, and registers theme-switching commands via `Command`.
2. **CDP Daemon & Media Server (for dev/custom Electron builds)**:
   Stock production builds of OpenCode Desktop strip `--remote-debugging-port`. If you run a dev build with remote debugging enabled (or set `OPENCODE_CDP_PORT`), `opencode-custom-theme-daemon` injects `dist/theme_payload.js` with live hot-reload and serves assets/themes on `http://127.0.0.1:47822` (`/health`, `/themes`, `/payload`, `/gui-plugin`, `/assets/*`, `/user_media/*` with RFC 7233 `Range` support).

---

## Troubleshooting

- **Themes don't appear in Settings › Appearance › Theme**:
  - Make sure you fully quit and relaunched OpenCode Desktop (check the system tray on Windows).
  - Verify your `~/.config/opencode/opencode.jsonc` includes the plugin entry in `"plugin": [...]`.
  - If using a local clone, run `opencode-custom-theme verify` to check installation status.
- **Want to verify the prebuilt bundle locally**:
  ```bash
  cargo test
  ```

## License

[MIT](LICENSE)
