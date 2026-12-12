# opencode-custom-theme

Custom theme pack, **live Custom CSS editor**, **image / animated GIF / video wallpaper** engine, and startup loading companion for **OpenCode Desktop & TUI**.

- **Works natively on stock OpenCode Desktop** (Windows, macOS, Linux) — **no `app.asar` patching**, **no CDP flags**, **zero runtime dependencies**.
- **Custom Background Wallpaper** — use any local file or URL: **PNG / JPG / WebP / AVIF**, **animated GIF / animated WebP**, or looping **MP4 / WebM video** with live opacity, panel translucency, blur, and fit sliders (stored in IndexedDB so large files work offline without any extra server).
- **Live Custom CSS Editor** — write and apply any custom CSS directly inside **Settings › Custom Theme** (with 1-click starter snippets and `Ctrl+Enter` live apply).
- **5 curated themes** with both **Dark** and derived **Light** variants, registered directly inside **Settings › Appearance › Theme**.
- **Command Palette shortcuts** to cycle themes or toggle wallpaper live (English & Vietnamese).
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

Add the package specifier to the `"plugins"` array in `~/.config/opencode/opencode.jsonc`:

```jsonc
{
  "plugins": [
    "github:HA8-DEV/opencode-custom-theme"
  ]
}
```

### Activate Your Theme

1. **Restart OpenCode Desktop** completely so the plugin loads.
2. Open **Settings › Appearance › Theme** and select **Ember**, **Midnight Jade**, **Nordic Frost**, **Crimson Noir**, **Sakura Dusk**, or **Custom**.
3. Open **Settings › Custom Theme** to pick presets or edit colors live with native color pickers (no config files or restarts needed).
4. Or open the **Command Palette** (`Ctrl+Shift+P` / `Cmd+Shift+P`) and run **`Cycle Custom Theme`** (or **`Apply Theme: <Name>`**) to switch themes instantly.

---

## Customize Wallpapers, CSS & Colors (3 Ways)

### 1. Live In-App Editor in `Settings › Custom Theme` (Easiest — No Code, No Restart)

Open **Settings › Custom Theme** inside OpenCode Desktop:

- **Background Wallpaper (Image / Animated GIF / WebP / Video)**:
  - Click **Choose Local File** to upload any local `PNG`, `JPG`, `GIF` (animated), `WebP` (static or animated), `MP4`, or `WebM` looping video — saved locally in IndexedDB (handles large files, persists across restarts).
  - Or paste any direct `https://...` image / GIF / video URL and click **Use URL**.
  - Tune **Wallpaper Brightness**, **Card & Panel Opacity**, **Wallpaper Blur**, **Fit Mode** (`cover` / `contain` / `fill`), **Wallpaper Area** (*Chat area only (below tabs)* vs *Full window*), and **Boost text contrast** live.
  - Toggle wallpaper anytime from the Command Palette via **`Toggle Background Wallpaper`**.
- **Live Custom CSS**:
  - Write any CSS in the **Custom CSS** editor and press `Ctrl+Enter` (or click **Apply CSS**) to see changes immediately.
  - Use the 1-click **Starter Snippets** (*Glass Panels*, *Neon Focus*, *Rounded UI*, *Custom Font*) to get started fast.
- **Live Color Palette**:
  - Click any preset card to clone it, tweak the 8 color tokens with pickers or hex codes, and **Copy JSON** / **Import JSON** anytime.

### 2. Declarative Config in `opencode.jsonc` (No Fork / No Rust Required)

Configure custom `themes`, `background` wallpaper, and `css` directly in `~/.config/opencode/opencode.jsonc`:

```jsonc
{
  "plugins": [
    [
      "github:HA8-DEV/opencode-custom-theme",
      {
        "background": {
          "url": "https://example.com/animated-wallpaper.gif",
          "opacity": 0.55,
          "surfaceOpacity": 0.78,
          "blur": 2,
          "fit": "cover"
        },
        "css": ":root { --radius-md: 10px; }",
        "themes": [
          {
            "id": "cyber-mint",
            "name": "Cyber Mint",
            "bg": "#090b12",
            "panel": "#101422",
            "element": "#181e33",
            "text": "#e4ecff",
            "muted": "#8292b8",
            "primary": "#00f5d4",
            "accent": "#ff4d94",
            "border": "#242e4d"
          }
        ]
      }
    ]
  ]
}
```

Both **Dark** and **Light** variants are generated automatically and listed in **Settings › Appearance › Theme** + the **Command Palette**.

### 3. Custom Theme JSON Files (for TUI + Repo Builds)

Drop any OpenCode TUI theme JSON into [`themes/`](themes/) (e.g. copy `themes/ember.json` → `themes/ocean-glow.json`), edit `"name"`, `"displayName"`, and hex colors in `"defs"`, then run `opencode-custom-theme build` / `apply --all`.

---

## Install TUI Themes & Full Local CLI (Optional)

If you also want the **OpenCode TUI themes**, terminal palette preview, or startup loading monitor, clone the repository and build with Rust (`cargo`):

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

## Theme File Schema Example (`themes/<name>.json`)

For TUI themes or forked builds, each file in [`themes/`](themes/) follows the OpenCode theme schema:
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
