//! Background daemon, native OpenCode Desktop GUI plugin installer,
//! status/verify diagnostics, and automatic preview capture.
//!
//! Two complementary desktop integration paths:
//!   1. Native OpenCode GUI Plugin (`dist/gui-experimental.cjs` + `dist/server.mjs`):
//!      installed into `~/.config/opencode/plugins-pkg/opencode-custom-theme/` and
//!      registered in `~/.config/opencode/opencode.jsonc`. Works on stock signed
//!      production OpenCode Desktop builds with zero `app.asar` modification and
//!      zero CDP flags required.
//!   2. CDP Injection Daemon (`opencode-custom-theme-daemon.exe`):
//!      attaches to dev/custom Electron builds exposing `DevToolsActivePort` (or
//!      `OPENCODE_CDP_PORT`), injects `dist/theme_payload.js`, hot-reloads on edit,
//!      and serves media/themes on `127.0.0.1:47822`.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{builder, cdp, media, theme};

pub fn home_dir() -> PathBuf {
    env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn opencode_config_dir() -> PathBuf {
    home_dir().join(".config").join("opencode")
}

pub fn installed_plugin_dir() -> PathBuf {
    opencode_config_dir()
        .join("plugins-pkg")
        .join(builder::PLUGIN_ID)
}

pub fn plugin_file_uri(dir: &Path) -> String {
    let raw = dir.to_string_lossy().replace('\\', "/");
    let encoded = raw.replace(' ', "%20");
    if encoded.starts_with('/') {
        format!("file://{}", encoded)
    } else {
        format!("file:///{}", encoded)
    }
}

pub fn project_root() -> PathBuf {
    if let Ok(v) = env::var("OPENCODE_THEME_ROOT") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..6 {
            let Some(d) = dir else { break };
            if d.join("engine").join("core.js").exists() {
                return d;
            }
            dir = d.parent().map(|p| p.to_path_buf());
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn daemon_exe_path() -> PathBuf {
    let name = if cfg!(windows) {
        "opencode-custom-theme-daemon.exe"
    } else {
        "opencode-custom-theme-daemon"
    };
    if let Ok(exe) = env::current_exe() {
        let sibling = exe.with_file_name(name);
        if sibling.exists() {
            return sibling;
        }
    }
    project_root().join("target").join("release").join(name)
}

fn log_line(root: &Path, msg: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("daemon.log"))
    {
        let _ = writeln!(f, "{} {}", secs, msg);
    }
}

fn payload_signature(root: &Path) -> Option<(u128, u64)> {
    let meta = fs::metadata(root.join("dist").join("theme_payload.js")).ok()?;
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((modified_ns, meta.len()))
}

fn load_payload(root: &Path) -> String {
    if builder::build_all(root).is_err() {
        log_line(root, "initial payload build failed");
    }
    fs::read_to_string(root.join("dist").join("theme_payload.js")).unwrap_or_default()
}

fn inject(url: &str, payload: &str) -> io::Result<()> {
    let mut ws = cdp::connect(url)?;
    cdp::send_json(&mut ws, 1, "Page.enable", "{}")?;
    let _ = cdp::read_until_id(&mut ws, 1, 2000);
    cdp::send_json(
        &mut ws,
        2,
        "Page.addScriptToEvaluateOnNewDocument",
        &format!("{{\"source\":{}}}", cdp::json_quote(payload)),
    )?;
    let _ = cdp::read_until_id(&mut ws, 2, 2000);
    cdp::send_json(
        &mut ws,
        3,
        "Runtime.evaluate",
        &format!("{{\"expression\":{}}}", cdp::json_quote(payload)),
    )?;
    let _ = cdp::read_until_id(&mut ws, 3, 3000);
    Ok(())
}

pub fn run() {
    let root = project_root();
    media::spawn(root.clone());
    let mut payload = load_payload(&root);
    let mut signature = payload_signature(&root);
    let mut injected: HashSet<String> = HashSet::new();
    log_line(&root, "daemon started");
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let cur_sig = payload_signature(&root);
        if cur_sig != signature {
            signature = cur_sig;
            if let Ok(text) = fs::read_to_string(root.join("dist").join("theme_payload.js")) {
                if !text.is_empty() {
                    payload = text;
                    injected.clear();
                    log_line(&root, "payload reloaded");
                }
            }
        }
        let Some(port) = cdp::discover_port() else {
            if !injected.is_empty() {
                injected.clear();
            }
            continue;
        };
        let live_urls = cdp::list_ws_urls(port);
        let live_set: HashSet<&str> = live_urls.iter().map(|s| s.as_str()).collect();
        injected.retain(|u| live_set.contains(u.as_str()));
        for url in live_urls {
            if injected.contains(&url) {
                continue;
            }
            match inject(&url, &payload) {
                Ok(()) => {
                    log_line(&root, &format!("injected target {}", url));
                    injected.insert(url);
                }
                Err(e) => log_line(&root, &format!("inject failed: {}", e)),
            }
        }
    }
}

fn find_opencode_config_file() -> PathBuf {
    let dir = opencode_config_dir();
    let jsonc = dir.join("opencode.jsonc");
    if jsonc.exists() {
        return jsonc;
    }
    let json = dir.join("opencode.json");
    if json.exists() {
        return json;
    }
    jsonc
}

/// Insert `entry_uri` into the `"plugin": [...]` array of an OpenCode JSON/JSONC file.
/// Preserves existing comments and formatting. Idempotent.
pub fn insert_plugin_uri_in_jsonc(text: &str, entry_uri: &str) -> (String, bool) {
    let quoted = cdp::json_quote(entry_uri);
    if text.contains(&quoted) {
        return (text.to_string(), false);
    }

    // Locate `"plugin"` followed by `:` and `[` ... matching `]`.
    if let Some(key_pos) = text.find("\"plugin\"") {
        let after_key = &text[key_pos + "\"plugin\"".len()..];
        if let Some(colon_rel) = after_key.find(':') {
            let after_colon = &after_key[colon_rel + 1..];
            if let Some(open_rel) = after_colon.find('[') {
                let open_abs = key_pos + "\"plugin\"".len() + colon_rel + 1 + open_rel;
                let mut in_str = false;
                let mut esc = false;
                let mut depth = 0usize;
                let mut close_abs = None;
                for (off, ch) in text[open_abs..].char_indices() {
                    if in_str {
                        if esc {
                            esc = false;
                        } else if ch == '\\' {
                            esc = true;
                        } else if ch == '"' {
                            in_str = false;
                        }
                        continue;
                    }
                    match ch {
                        '"' => in_str = true,
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                close_abs = Some(open_abs + off);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(close_idx) = close_abs {
                    let inner = &text[open_abs + 1..close_idx];
                    let trimmed = inner.trim_end();
                    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
                    let mut out = String::with_capacity(text.len() + quoted.len() + 16);
                    if trimmed.is_empty() {
                        out.push_str(&text[..open_abs + 1]);
                        out.push_str(newline);
                        out.push_str("    ");
                        out.push_str(&quoted);
                        out.push_str(newline);
                        out.push_str("  ");
                        out.push_str(&text[close_idx..]);
                    } else {
                        let insert_pos = open_abs + 1 + trimmed.len();
                        out.push_str(&text[..insert_pos]);
                        if !trimmed.ends_with(',') {
                            out.push(',');
                        }
                        out.push_str(newline);
                        out.push_str("    ");
                        out.push_str(&quoted);
                        out.push_str(&text[insert_pos..]);
                    }
                    return (out, true);
                }
            }
        }
    }

    // No `"plugin"` array yet: inject after the opening `{` if valid object, else create new file.
    if let Some(brace) = text.find('{') {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let after = text[brace + 1..].trim_start();
        let comma = if after.starts_with('}') { "" } else { "," };
        let mut out = String::with_capacity(text.len() + quoted.len() + 48);
        out.push_str(&text[..brace + 1]);
        out.push_str(newline);
        out.push_str("  \"plugin\": [");
        out.push_str(newline);
        out.push_str("    ");
        out.push_str(&quoted);
        out.push_str(newline);
        out.push_str("  ]");
        out.push_str(comma);
        out.push_str(&text[brace + 1..]);
        return (out, true);
    }

    (
        format!(
            "{{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"plugin\": [\n    {}\n  ]\n}}\n",
            quoted
        ),
        true,
    )
}

/// Remove any line referencing `opencode-custom-theme` inside `opencode.jsonc`.
pub fn remove_plugin_uri_in_jsonc(text: &str) -> (String, bool) {
    let mut changed = false;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"file://")
            && (trimmed.contains("opencode-custom-theme")
                || trimmed.contains("opencode%20custom%20theme")
                || trimmed.contains("opencode custom theme"))
        {
            changed = true;
            continue;
        }
        lines.push(line);
    }
    if !changed {
        return (text.to_string(), false);
    }
    let mut out = lines.join(newline);
    if text.ends_with('\n') {
        out.push_str(newline);
    }
    (out, true)
}

/// Package the built native GUI plugin into `~/.config/opencode/plugins-pkg/opencode-custom-theme`
/// and register its `file:///` URI in `~/.config/opencode/opencode.jsonc` (with backup).
pub fn install_gui_plugin(root: &Path) -> io::Result<PathBuf> {
    let built = builder::build_all(root)?;
    let pkg_dir = installed_plugin_dir();
    let dist_dir = pkg_dir.join("dist");
    fs::create_dir_all(&dist_dir)?;

    let pkg_json = format!(
        "{{\n  \"name\": \"{id}\",\n  \"version\": \"0.2.0\",\n  \"type\": \"module\",\n  \"main\": \"./dist/server.mjs\",\n  \"exports\": {{\n    \".\": \"./dist/server.mjs\",\n    \"./server\": \"./dist/server.mjs\",\n    \"./gui-experimental\": \"./dist/gui-experimental.cjs\",\n    \"./package.json\": \"./package.json\"\n  }}\n}}\n",
        id = builder::PLUGIN_ID
    );
    fs::write(pkg_dir.join("package.json"), pkg_json)?;
    fs::copy(&built.gui_plugin_path, dist_dir.join("gui-experimental.cjs"))?;
    fs::copy(&built.server_entry_path, dist_dir.join("server.mjs"))?;

    let cfg_path = find_opencode_config_file();
    if let Some(parent) = cfg_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = fs::read_to_string(&cfg_path).unwrap_or_default();
    let uri = plugin_file_uri(&pkg_dir);
    let (updated, changed) = insert_plugin_uri_in_jsonc(&existing, &uri);
    if changed {
        if cfg_path.exists() {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let backup = cfg_path.with_file_name(format!(
                "{}.custom-theme-{}.backup",
                cfg_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("opencode.jsonc"),
                stamp
            ));
            let _ = fs::copy(&cfg_path, &backup);
        }
        fs::write(&cfg_path, updated)?;
        println!("registered native GUI plugin in {}", cfg_path.display());
    } else {
        println!("native GUI plugin already registered in {}", cfg_path.display());
    }
    println!("plugin package installed: {}", pkg_dir.display());
    Ok(pkg_dir)
}

pub fn uninstall_gui_plugin() -> io::Result<()> {
    let cfg_path = find_opencode_config_file();
    if let Ok(existing) = fs::read_to_string(&cfg_path) {
        let (updated, changed) = remove_plugin_uri_in_jsonc(&existing);
        if changed {
            fs::write(&cfg_path, updated)?;
            println!("removed native GUI plugin entry from {}", cfg_path.display());
        }
    }
    let pkg_dir = installed_plugin_dir();
    if pkg_dir.exists() {
        fs::remove_dir_all(&pkg_dir)?;
        println!("removed plugin package: {}", pkg_dir.display());
    }
    Ok(())
}

/// Check whether the native GUI plugin is registered in `opencode.jsonc`.
pub fn is_gui_plugin_registered() -> bool {
    let cfg_path = find_opencode_config_file();
    fs::read_to_string(&cfg_path)
        .map(|s| s.contains(builder::PLUGIN_ID))
        .unwrap_or(false)
}

pub fn media_server_listening() -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], media::port()));
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

pub fn install() -> io::Result<()> {
    let root = project_root();
    // 1. Build + install native OpenCode Desktop GUI plugin (works on stock builds).
    install_gui_plugin(&root)?;

    // 2. Install all TUI theme presets into ~/.config/opencode/themes/.
    let tui_dir = opencode_config_dir().join("themes");
    fs::create_dir_all(&tui_dir)?;
    let themes = theme::load_all_themes(&root);
    for t in &themes {
        fs::write(tui_dir.join(format!("{}.json", t.id)), t.to_tui_json())?;
    }
    println!(
        "installed {} TUI theme(s) into {}",
        themes.len(),
        tui_dir.display()
    );

    // 3. Start background CDP/media daemon if binary exists and isn't already running.
    let exe = daemon_exe_path();
    if !exe.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "daemon binary not found: {} (run `cargo build --release` first)",
                exe.display()
            ),
        ));
    }
    if media_server_listening() {
        println!(
            "daemon already running (media server active on 127.0.0.1:{})",
            media::port()
        );
    } else {
        Command::new(&exe).spawn()?;
        println!("daemon started: {}", exe.display());
    }

    #[cfg(windows)]
    {
        let tr = format!("\"{}\"", exe.display());
        let status = Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                "OpenCodeCustomTheme",
                "/SC",
                "ONLOGON",
                "/TR",
                &tr,
                "/F",
            ])
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("scheduled task registered: OpenCodeCustomTheme (ONLOGON)")
            }
            _ => println!(
                "scheduled task registration skipped/failed — start the daemon manually if needed"
            ),
        }
    }
    println!("restart OpenCode Desktop and open Settings > Appearance > Theme to pick Ember (or any installed preset).");
    Ok(())
}

pub fn uninstall() -> io::Result<()> {
    uninstall_gui_plugin()?;
    #[cfg(windows)]
    {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/TN", "OpenCodeCustomTheme", "/F"])
            .status();
        let _ = Command::new("taskkill")
            .args(["/IM", "opencode-custom-theme-daemon.exe", "/F"])
            .status();
    }
    println!("uninstalled: native GUI plugin removed, scheduled task removed (if present), daemon stopped (if running).");
    Ok(())
}

pub fn status() -> io::Result<()> {
    let root = project_root();
    let themes = theme::load_all_themes(&root);
    let ids: Vec<&str> = themes.iter().map(|t| t.id.as_str()).collect();
    println!("themes ({}): {}", themes.len(), ids.join(", "));

    let payload_file = root.join("dist").join("theme_payload.js");
    match fs::metadata(&payload_file) {
        Ok(m) => println!("CDP payload: {} ({} bytes)", payload_file.display(), m.len()),
        Err(_) => println!(
            "CDP payload: not built yet (run: opencode-custom-theme build)"
        ),
    }

    let gui_file = root.join("dist").join("gui-experimental.cjs");
    match fs::metadata(&gui_file) {
        Ok(m) => println!("GUI plugin bundle: {} ({} bytes)", gui_file.display(), m.len()),
        Err(_) => println!(
            "GUI plugin bundle: not built yet (run: opencode-custom-theme build)"
        ),
    }

    let pkg_dir = installed_plugin_dir();
    println!(
        "native desktop plugin: {} (installed: {}, registered in opencode.jsonc: {})",
        pkg_dir.display(),
        pkg_dir.join("dist").join("gui-experimental.cjs").exists(),
        is_gui_plugin_registered()
    );

    let tui_dir = opencode_config_dir().join("themes");
    let tui_count = fs::read_dir(&tui_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
                .count()
        })
        .unwrap_or(0);
    println!("TUI themes dir: {} ({} json file(s))", tui_dir.display(), tui_count);

    match cdp::discover_port() {
        Some(port) => {
            let urls = cdp::list_ws_urls(port);
            println!("CDP port: {} ({} page target(s))", port, urls.len());
        }
        None => println!(
            "CDP port: not discovered (note: stock prod OpenCode builds strip --remote-debugging-port; use the native GUI plugin above)"
        ),
    }

    if media_server_listening() {
        println!("media server: listening on 127.0.0.1:{}", media::port());
    } else {
        println!(
            "media server: not reachable on 127.0.0.1:{} (daemon not running?)",
            media::port()
        );
    }
    println!("daemon binary: {}", daemon_exe_path().display());
    Ok(())
}

pub fn verify() -> io::Result<()> {
    let pkg_ok = installed_plugin_dir()
        .join("dist")
        .join("gui-experimental.cjs")
        .exists();
    let reg_ok = is_gui_plugin_registered();
    println!(
        "{} nativeDesktopPlugin: installed={} registered={}",
        if pkg_ok && reg_ok { "PASS" } else { "INFO" },
        pkg_ok,
        reg_ok
    );

    let Some(port) = cdp::discover_port() else {
        if pkg_ok && reg_ok {
            println!("PASS (native GUI plugin is installed; CDP port not present on stock prod builds)");
        } else {
            println!("FAIL: neither native GUI plugin nor CDP DevToolsActivePort is active — run `opencode-custom-theme install`");
        }
        return Ok(());
    };
    let urls = cdp::list_ws_urls(port);
    let Some(url) = urls.first() else {
        println!("FAIL: no page targets on CDP port {}", port);
        return Ok(());
    };
    let mut ws = cdp::connect(url)?;
    cdp::send_json(
        &mut ws,
        99,
        "Runtime.evaluate",
        &format!(
            "{{\"expression\":{}}}",
            cdp::json_quote("!!document.getElementById('opencode-theme-style')")
        ),
    )?;
    let active = cdp::read_until_id(&mut ws, 99, 3000)
        .map(|m| m.contains("true"))
        .unwrap_or(false);
    println!(
        "{} cdpThemeActive: {}",
        if active { "PASS" } else { "FAIL" },
        active
    );
    Ok(())
}

fn base64_decode(s: &str) -> Vec<u8> {
    let mut table = [255u8; 256];
    for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter()
        .enumerate()
    {
        table[*c as usize] = i as u8;
    }
    let vals: Vec<u8> = s
        .bytes()
        .filter(|b| *b != b'=' && table[*b as usize] != 255)
        .collect();
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        let mut acc = 0u32;
        for &v in chunk {
            acc = (acc << 6) | v as u32;
        }
        acc <<= 6 * (4 - chunk.len());
        out.push((acc >> 16) as u8);
        if chunk.len() > 2 {
            out.push((acc >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(acc as u8);
        }
    }
    out
}

fn extract_data_field(msg: &str) -> Option<String> {
    let idx = msg.find("\"data\":\"")?;
    let rest = &msg[idx + 8..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Capture a real screenshot of the themed desktop UI via CDP:
/// ensures the payload is injected on the page, then asks the browser
/// for a PNG through Page.captureScreenshot and saves it to `out`.
pub fn screenshot(out: &Path) -> io::Result<()> {
    let root = project_root();
    let payload = load_payload_text(&root);
    let Some(port) = cdp::discover_port() else {
        println!("FAIL: DevToolsActivePort not found — launch a dev OpenCode build with --remote-debugging-port=0 or use `auto-preview`");
        return Ok(());
    };
    let urls = cdp::list_ws_urls(port);
    let Some(url) = urls.first() else {
        println!("FAIL: no page targets on CDP port {}", port);
        return Ok(());
    };
    let mut ws = cdp::connect(url)?;
    let Some(bytes) = capture_on(&mut ws, &payload) else {
        println!("FAIL: screenshot timed out or returned no data");
        return Ok(());
    };
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out, &bytes)?;
    println!("screenshot written: {} ({} bytes)", out.display(), bytes.len());
    Ok(())
}

fn find_desktop_exe() -> Option<PathBuf> {
    if let Ok(v) = env::var("OPENCODE_DESKTOP_EXE") {
        let p = PathBuf::from(v);
        if p.exists() {
            return Some(p);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)"] {
        if let Some(base) = env::var_os(var).map(PathBuf::from) {
            candidates.push(
                base.join("Programs")
                    .join("@opencode-aidesktop")
                    .join("OpenCode.exe"),
            );
            candidates.push(
                base.join("Programs")
                    .join("ai.opencode.desktop")
                    .join("OpenCode.exe"),
            );
            candidates.push(base.join("Programs").join("opencode").join("OpenCode.exe"));
            candidates.push(base.join("OpenCode").join("OpenCode.exe"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

fn load_payload_text(root: &Path) -> String {
    fs::read_to_string(root.join("dist").join("theme_payload.js")).unwrap_or_else(|_| {
        let _ = builder::build_all(root);
        fs::read_to_string(root.join("dist").join("theme_payload.js")).unwrap_or_default()
    })
}

fn capture_on(ws: &mut crate::ws::WsClient, payload: &str) -> Option<Vec<u8>> {
    cdp::send_json(ws, 1, "Page.enable", "{}").ok()?;
    let _ = cdp::read_until_id(ws, 1, 3000);
    cdp::send_json(
        ws,
        2,
        "Page.addScriptToEvaluateOnNewDocument",
        &format!("{{\"source\":{}}}", cdp::json_quote(payload)),
    )
    .ok()?;
    let _ = cdp::read_until_id(ws, 2, 3000);
    cdp::send_json(
        ws,
        3,
        "Runtime.evaluate",
        &format!("{{\"expression\":{}}}", cdp::json_quote(payload)),
    )
    .ok()?;
    let _ = cdp::read_until_id(ws, 3, 5000);
    std::thread::sleep(Duration::from_millis(1200));
    cdp::send_json(ws, 42, "Page.captureScreenshot", "{\"format\":\"png\"}").ok()?;
    let msg = cdp::read_until_id(ws, 42, 10000)?;
    let data = extract_data_field(&msg)?;
    Some(base64_decode(&data))
}

fn kill_by_image(name: &str) {
    let _ = Command::new("taskkill").args(["/IM", name, "/F"]).status();
}

/// Fallback when CDP never appears (stock prod builds strip the debugging
/// switch by design): capture the relaunched app's main window with
/// scripts/capture-window.ps1 (PrintWindow / CopyFromScreen) and open the image.
fn capture_window_fallback(pid: u32, out: &Path) {
    let root = project_root();
    let script = root.join("scripts").join("capture-window.ps1");
    if let Some(parent) = out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script.display().to_string(),
            "-ProcessId",
            &pid.to_string(),
            "-OutPath",
            &out.display().to_string(),
        ])
        .status();
    match status {
        Ok(s) if s.success() && out.exists() => {
            log_line(
                &root,
                &format!("auto-preview worker: window capture saved {}", out.display()),
            );
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &out.display().to_string()])
                .spawn();
        }
        _ => log_line(&root, "auto-preview worker: window capture fallback failed"),
    }
}

fn bun_exe() -> PathBuf {
    if let Ok(v) = env::var("BUN_EXE") {
        let p = PathBuf::from(v);
        if p.exists() {
            return p;
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) {
        candidates.push(home.join(".bun").join("bin").join("bun.exe"));
    }
    if let Some(appdata) = env::var_os("APPDATA").map(PathBuf::from) {
        candidates.push(
            appdata
                .join("npm")
                .join("node_modules")
                .join("bun")
                .join("bin")
                .join("bun.exe"),
        );
    }
    if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        candidates.push(local.join("bun").join("bun.exe"));
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("bun"))
}

/// Detached worker launcher for automatic themed desktop preview.
pub fn auto_preview(out: &Path, theme_id: &str) -> io::Result<()> {
    let exe = env::current_exe()?;
    let mut cmd = Command::new(&exe);
    cmd.args([
        "--auto-preview-worker",
        "--out",
        &out.display().to_string(),
        "--theme",
        theme_id,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: survive the parent
        // service being killed, and never flash a console window.
        cmd.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    let child = cmd.spawn()?;
    println!(
        "auto-preview worker detached (pid {}): OpenCode will restart with theme '{}', screenshot will open at {}",
        child.id(),
        theme_id,
        out.display()
    );
    Ok(())
}

pub fn auto_preview_worker(out: &Path, theme_id: &str) {
    let root = project_root();
    std::thread::sleep(Duration::from_secs(3));
    log_line(
        &root,
        &format!(
            "auto-preview worker: starting for theme '{}' -> {}",
            theme_id,
            out.display()
        ),
    );
    let _ = fs::remove_file(out);

    // Ensure the native GUI plugin & TUI theme are installed before restart.
    let _ = install_gui_plugin(&root);
    if let Ok(me) = env::current_exe() {
        let _ = Command::new(&me).args(["apply", theme_id, "--set"]).status();
    }

    kill_by_image("OpenCode.exe");
    kill_by_image("opencode-cli.exe");
    std::thread::sleep(Duration::from_secs(2));

    // Set the desktop theme id in Chromium localStorage (LevelDB) while closed
    // using the native plugin theme key `opencode-custom-theme:<theme_id>`.
    let full_theme_id = format!("{}:{}", builder::PLUGIN_ID, theme::sanitize_id(theme_id));
    let set_script = root.join("scripts").join("set-localstorage-theme.mjs");
    match Command::new(bun_exe())
        .args([set_script.display().to_string(), full_theme_id])
        .current_dir(&root)
        .output()
    {
        Ok(o) => log_line(
            &root,
            &format!(
                "set desktop theme: status={} {}",
                o.status,
                String::from_utf8_lossy(&o.stdout).trim()
            ),
        ),
        Err(e) => log_line(
            &root,
            &format!("set desktop theme script failed to run: {}", e),
        ),
    }

    let Some(exe) = find_desktop_exe() else {
        log_line(&root, "auto-preview worker: desktop exe not found");
        return;
    };
    let Ok(child) = Command::new(&exe).arg("--remote-debugging-port=0").spawn() else {
        log_line(&root, "auto-preview worker: failed to relaunch OpenCode");
        return;
    };
    let pid = child.id();
    log_line(&root, &format!("auto-preview worker: relaunched OpenCode pid {}", pid));

    let payload = load_payload_text(&root);
    let deadline = SystemTime::now() + Duration::from_secs(12);
    let mut port: Option<u16> = None;
    while SystemTime::now() < deadline {
        if let Some(p) = cdp::discover_port() {
            port = Some(p);
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let Some(port) = port else {
        log_line(
            &root,
            "auto-preview worker: CDP port absent (expected on prod builds), capturing window",
        );
        std::thread::sleep(Duration::from_secs(5));
        capture_window_fallback(pid, out);
        return;
    };

    let deadline = SystemTime::now() + Duration::from_secs(25);
    let mut urls: Vec<String> = Vec::new();
    while SystemTime::now() < deadline {
        urls = cdp::list_ws_urls(port);
        if !urls.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    std::thread::sleep(Duration::from_secs(2));
    for url in &urls {
        let Ok(mut ws) = cdp::connect(url) else { continue };
        if let Some(bytes) = capture_on(&mut ws, &payload) {
            if let Some(parent) = out.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::write(out, &bytes).is_ok() {
                log_line(
                    &root,
                    &format!(
                        "auto-preview worker: screenshot {} ({} bytes)",
                        out.display(),
                        bytes.len()
                    ),
                );
                let _ = Command::new("cmd")
                    .args(["/C", "start", "", &out.display().to_string()])
                    .spawn();
            }
            break;
        }
    }
    if !out.exists() {
        log_line(
            &root,
            "auto-preview worker: CDP capture produced no image, falling back to window capture",
        );
        capture_window_fallback(pid, out);
    }
    log_line(&root, "auto-preview worker: done (app left running)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonc_plugin_insert_and_remove_preserves_existing_entries() {
        let src = "{\n  \"plugin\": [\n    \"opencode-wakatime\",\n    \"file:///D:/opencode-swarm\",\n  ],\n  \"snapshots\": true\n}\n";
        let uri = "file:///C:/Users/Test/.config/opencode/plugins-pkg/opencode-custom-theme";
        let (added, changed) = insert_plugin_uri_in_jsonc(src, uri);
        assert!(changed);
        assert!(added.contains(uri));
        assert!(added.contains("opencode-wakatime"));
        assert!(added.contains("file:///D:/opencode-swarm"));

        // Second insert is idempotent.
        let (again, changed2) = insert_plugin_uri_in_jsonc(&added, uri);
        assert!(!changed2);
        assert_eq!(again, added);

        // Removal strips only our entry.
        let (removed, removed_changed) = remove_plugin_uri_in_jsonc(&added);
        assert!(removed_changed);
        assert!(!removed.contains("opencode-custom-theme"));
        assert!(removed.contains("opencode-wakatime"));
        assert!(removed.contains("file:///D:/opencode-swarm"));
    }

    #[test]
    fn jsonc_plugin_insert_creates_array_when_missing() {
        let src = "{\n  \"snapshots\": true\n}\n";
        let uri = "file:///C:/Users/Test/.config/opencode/plugins-pkg/opencode-custom-theme";
        let (added, changed) = insert_plugin_uri_in_jsonc(src, uri);
        assert!(changed);
        assert!(added.contains("\"plugin\": ["));
        assert!(added.contains(uri));
        assert!(added.contains("\"snapshots\": true"));
    }

    #[test]
    fn formats_windows_and_unix_file_uris() {
        assert_eq!(
            plugin_file_uri(Path::new(r"C:\Users\A B\.config\opencode\plugins-pkg\opencode-custom-theme")),
            "file:///C:/Users/A%20B/.config/opencode/plugins-pkg/opencode-custom-theme"
        );
    }
}
