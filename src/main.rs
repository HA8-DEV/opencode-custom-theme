//! opencode-custom-theme CLI: custom OpenCode theme suite (TUI + native Desktop
//! GUI plugin + CDP daemon) and startup loading companion.
//!
//! Std-only on purpose: no external crates, so `cargo build` works offline.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use opencode_custom_theme::cdp::json_quote;
use opencode_custom_theme::theme::{self, ThemeDef, DEFAULT_THEME_ID};
use opencode_custom_theme::{builder, daemon};

const SLOW_GAP_MS: i64 = 250;
const BAR_WIDTH: usize = 30;

fn themes_dir() -> PathBuf {
    daemon::opencode_config_dir().join("themes")
}

fn tui_config_path() -> PathBuf {
    daemon::opencode_config_dir().join("tui.json")
}

fn default_log_path() -> PathBuf {
    daemon::home_dir()
        .join(".local")
        .join("share")
        .join("opencode")
        .join("log")
        .join("opencode.log")
}

/// Update or insert `"theme": "<name>"` inside `~/.config/opencode/tui.json`
/// without external JSON libraries or shelling out to PowerShell.
fn set_tui_theme_in_json(text: &str, theme_id: &str) -> String {
    let quoted_val = json_quote(theme_id);
    if let Some(key_pos) = text.find("\"theme\"") {
        let after_key = &text[key_pos + "\"theme\"".len()..];
        if let Some(colon_rel) = after_key.find(':') {
            let after_colon = &after_key[colon_rel + 1..];
            let ws_len = after_colon.len() - after_colon.trim_start().len();
            let val_part = &after_colon[ws_len..];
            if let Some(rest) = val_part.strip_prefix('"') {
                let mut esc = false;
                for (off, ch) in rest.char_indices() {
                    if esc {
                        esc = false;
                    } else if ch == '\\' {
                        esc = true;
                    } else if ch == '"' {
                        let val_start =
                            key_pos + "\"theme\"".len() + colon_rel + 1 + ws_len;
                        let val_end = val_start + 1 + off + 1;
                        let mut out = String::with_capacity(text.len() + quoted_val.len());
                        out.push_str(&text[..val_start]);
                        out.push_str(&quoted_val);
                        out.push_str(&text[val_end..]);
                        return out;
                    }
                }
            }
        }
    }
    if let Some(close) = text.rfind('}') {
        let before = text[..close].trim_end();
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let empty_obj = before.ends_with('{');
        let comma = if empty_obj || before.ends_with(',') {
            ""
        } else {
            ","
        };
        let mut out = String::with_capacity(text.len() + quoted_val.len() + 24);
        out.push_str(before);
        out.push_str(comma);
        out.push_str(newline);
        out.push_str("  \"theme\": ");
        out.push_str(&quoted_val);
        out.push_str(newline);
        out.push_str(&text[close..]);
        return out;
    }
    format!("{{\n  \"theme\": {}\n}}\n", quoted_val)
}

fn update_tui_json_theme(theme_id: &str) -> io::Result<()> {
    let path = tui_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let updated = set_tui_theme_in_json(&existing, theme_id);
    fs::write(&path, updated)?;
    println!("tui.json updated: {} -> theme = \"{}\"", path.display(), theme_id);
    Ok(())
}

fn cmd_apply(name: Option<&str>, apply_all: bool, set_active: bool) -> io::Result<()> {
    let root = daemon::project_root();
    let dir = themes_dir();
    fs::create_dir_all(&dir)?;

    if apply_all {
        let themes = theme::load_all_themes(&root);
        for t in &themes {
            let file = dir.join(format!("{}.json", t.id));
            fs::write(&file, t.to_tui_json())?;
            println!("theme written: {} ({})", file.display(), t.display_name);
        }
        if set_active {
            let target = name.unwrap_or(DEFAULT_THEME_ID);
            let chosen = theme::find_theme(&root, target)?;
            update_tui_json_theme(&chosen.id)?;
        }
        return Ok(());
    }

    let chosen_name = name.unwrap_or(DEFAULT_THEME_ID);
    let t = theme::find_theme(&root, chosen_name)?;
    let file = dir.join(format!("{}.json", t.id));
    fs::write(&file, t.to_tui_json())?;
    println!("theme written: {} ({})", file.display(), t.display_name);
    if set_active {
        update_tui_json_theme(&t.id)?;
    } else {
        println!(
            "restart OpenCode (or pass `--set`) and select \"{}\" as the TUI theme.",
            t.id
        );
    }
    Ok(())
}

fn color_block(hex: &str) -> String {
    let (r, g, b) = theme::hex_to_rgb(hex);
    format!("\x1b[48;2;{};{};{}m  \x1b[0m", r, g, b)
}

fn bar(filled_pct: f64, width: usize) -> String {
    let filled = ((filled_pct.clamp(0.0, 1.0)) * width as f64).round() as usize;
    let mut s = String::new();
    for i in 0..width {
        s.push(if i < filled { '#' } else { '-' });
    }
    s
}

fn cmd_themes() {
    let root = daemon::project_root();
    let themes = theme::load_all_themes(&root);
    println!("opencode-custom-theme :: available themes ({})", themes.len());
    println!();
    for t in &themes {
        println!(
            "  {}{}{}{}{}  {:<16} {:<16} primary={} bg={}",
            color_block(&t.bg),
            color_block(&t.panel),
            color_block(&t.primary),
            color_block(&t.accent),
            color_block(&t.text),
            t.id,
            t.display_name,
            t.primary,
            t.bg
        );
    }
}

fn cmd_preview(name: Option<&str>) -> io::Result<()> {
    let root = daemon::project_root();
    let t: ThemeDef = match name {
        Some(n) => theme::find_theme(&root, n)?,
        None => theme::find_theme(&root, DEFAULT_THEME_ID)
            .unwrap_or_else(|_| ThemeDef::default_ember()),
    };
    println!(
        "opencode-custom-theme :: {} ({}) palette preview",
        t.display_name, t.id
    );
    for (token, hex) in t.def_pairs() {
        println!("{} {:<14} {}", color_block(hex), token, hex);
    }
    println!();
    let (pr, pg, pb) = theme::hex_to_rgb(&t.primary);
    for pct in [0.0f64, 0.25, 0.5, 0.75, 1.0] {
        println!(
            "{} {} {:>3}%",
            format!("\x1b[38;2;{};{};{}m{}\x1b[0m", pr, pg, pb, bar(pct, BAR_WIDTH)),
            "loading",
            (pct * 100.0) as i64
        );
    }
    Ok(())
}

/// Days-from-civil (Howard Hinnant's algorithm); input is a proleptic
/// Gregorian date. Returns days since 1970-01-01.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u32;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u32;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Parse an ISO-8601 UTC timestamp ("2026-12-12T07:41:14.646Z") to epoch ms.
fn parse_ts_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |range: std::ops::Range<usize>| s.get(range)?.parse::<i64>().ok();
    let year = num(0..4)?;
    let month = num(5..7)? as u32;
    let day = num(8..10)? as u32;
    let hour = num(11..13)?;
    let min = num(14..16)?;
    let sec = num(17..19)?;
    let mut ms: i64 = 0;
    if b.len() > 20 && b[19] == b'.' {
        let frac: String = s[20..].chars().take_while(|c| c.is_ascii_digit()).collect();
        let mut digits = frac;
        while digits.len() < 3 {
            digits.push('0');
        }
        ms = digits[..3].parse().ok()?;
    }
    let days = days_from_civil(year, month, day);
    Some((((days * 24 + hour) * 60 + min) * 60 + sec) * 1000 + ms)
}

/// Extract a log field value: `key="quoted value"` or `key=token`.
fn field_token<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{}=", key);
    let mut search = 0;
    while let Some(rel) = line[search..].find(&needle) {
        let pos = search + rel;
        let boundary_ok = pos == 0
            || line.as_bytes()[pos - 1].is_ascii_whitespace();
        if boundary_ok {
            let start = pos + needle.len();
            let rest = &line[start..];
            return if let Some(stripped) = rest.strip_prefix('"') {
                let end = stripped.find('"')?;
                Some(&stripped[..end])
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                Some(&rest[..end])
            };
        }
        search = pos + 1;
    }
    None
}

fn unescape_token(token: &str) -> String {
    token.replace("\\\\", "\\")
}

/// Basename of a possibly-quoted path/id token.
fn label_of(token: &str) -> String {
    let t = unescape_token(token);
    t.split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or(&t)
        .to_string()
}

#[derive(Clone)]
struct EventRow {
    kind: &'static str,
    label: String,
    offset_ms: i64,
    gap_ms: i64,
    slow: bool,
}

struct Report {
    run: String,
    started_at: String,
    total_ms: i64,
    watcher_starts: usize,
    rows: Vec<EventRow>,
    failures: Vec<(String, usize)>,
}

fn msg_of(line: &str) -> &str {
    field_token(line, "msg")
        .or_else(|| field_token(line, "message"))
        .unwrap_or("")
}

fn parse_log(text: &str) -> Option<Report> {
    // Group lines by run id, preserving file order of first appearance.
    // Skip non-structured lines (blank lines, stack traces, etc.) cleanly.
    let mut order: Vec<String> = Vec::new();
    let mut runs: HashMap<String, Vec<(i64, &str)>> = HashMap::new();
    for line in text.lines() {
        let Some(ts_tok) = field_token(line, "timestamp") else {
            continue;
        };
        let Some(ts) = parse_ts_ms(ts_tok) else {
            continue;
        };
        let Some(run_tok) = field_token(line, "run") else {
            continue;
        };
        let run = run_tok.to_string();
        if !runs.contains_key(&run) {
            order.push(run.clone());
        }
        runs.entry(run).or_default().push((ts, line));
    }
    // Newest run that actually loaded plugins.
    let mut chosen: Option<(&String, &Vec<(i64, &str)>)> = None;
    for id in &order {
        let entries = &runs[id];
        if entries.iter().any(|(_, l)| msg_of(l) == "loading plugin") {
            chosen = Some((id, entries));
        }
    }
    let (run_id, entries) = chosen?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut raw: Vec<(i64, &'static str, String)> = Vec::new();
    let mut failures: HashMap<String, (i64, usize)> = HashMap::new();
    let mut watcher_starts = 0usize;
    for &(ts, line) in entries.iter() {
        let msg = msg_of(line);
        match msg {
            "loading plugin" => {
                if let Some(tok) = field_token(line, "id") {
                    let label = label_of(tok);
                    if seen.insert(format!("plugin:{}", label)) {
                        raw.push((ts, "plugin", label));
                    }
                }
            }
            "failed to load plugin" => {
                let label = field_token(line, "target")
                    .map(label_of)
                    .unwrap_or_else(|| "(unknown)".into());
                let e = failures.entry(label).or_insert((ts, 0));
                e.1 += 1;
            }
            "watcher started" => watcher_starts += 1,
            _ => {
                let lower = msg.to_lowercase();
                if lower.contains("mcp") && lower.contains("connect") {
                    let name = field_token(line, "name")
                        .or_else(|| field_token(line, "server"))
                        .or_else(|| field_token(line, "transport"))
                        .or_else(|| field_token(line, "id"))
                        .map(label_of)
                        .unwrap_or_default();
                    let key = format!("mcp:{}", name);
                    if seen.insert(key) {
                        raw.push((
                            ts,
                            "mcp",
                            if name.is_empty() {
                                "mcp connected".into()
                            } else {
                                format!("mcp: {}", name)
                            },
                        ));
                    }
                } else if lower.contains("mcp") && lower.contains("error") {
                    let name = field_token(line, "name")
                        .or_else(|| field_token(line, "server"))
                        .or_else(|| field_token(line, "transport"))
                        .or_else(|| field_token(line, "id"))
                        .map(label_of)
                        .unwrap_or_default();
                    let key = format!("mcperr:{}", name);
                    if seen.insert(key) {
                        raw.push((
                            ts,
                            "mcp",
                            if name.is_empty() {
                                "mcp transport error".into()
                            } else {
                                format!("mcp error: {}", name)
                            },
                        ));
                    }
                }
            }
        }
    }
    if raw.is_empty() && failures.is_empty() {
        return None;
    }
    raw.sort_by_key(|e| e.0);
    let start = raw
        .first()
        .map(|e| e.0)
        .unwrap_or_else(|| failures.values().map(|v| v.0).min().unwrap_or(0));
    let last = raw.last().map(|e| e.0).unwrap_or(start);
    let mut prev = start;
    let mut rows = Vec::new();
    for (ts, kind, label) in &raw {
        let gap = ts - prev;
        rows.push(EventRow {
            kind,
            label: label.clone(),
            offset_ms: ts - start,
            gap_ms: gap,
            slow: gap >= SLOW_GAP_MS,
        });
        prev = *ts;
    }
    let mut failure_rows: Vec<(String, usize, i64)> = failures
        .into_iter()
        .map(|(k, (first, count))| (k, count, first - start))
        .collect();
    failure_rows.sort_by_key(|r| r.2);
    Some(Report {
        run: run_id.clone(),
        started_at: entries.first().map(|e| iso_of(e.0)).unwrap_or_default(),
        total_ms: last - start,
        watcher_starts,
        rows,
        failures: failure_rows.into_iter().map(|(k, c, _)| (k, c)).collect(),
    })
}

/// Reformat epoch ms back to an ISO-8601 UTC string (seconds precision).
fn iso_of(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn render_report(rep: &Report) -> String {
    let (pr, pg, pb) = theme::hex_to_rgb("#ffb454");
    let primary = format!("\x1b[38;2;{};{};{}m", pr, pg, pb);
    let red = "\x1b[38;2;255;95;86m";
    let reset = "\x1b[0m";
    let mut out = String::new();
    out.push_str(&format!(
        "{}opencode startup{}  run {}  started {}\n",
        primary, reset, rep.run, rep.started_at
    ));
    out.push_str(&format!(
        "span {:.1}s  ·  watcher starts: {}  ·  slow gaps >= {}ms flagged\n",
        rep.total_ms as f64 / 1000.0,
        rep.watcher_starts,
        SLOW_GAP_MS
    ));
    for section in ["plugin", "mcp"] {
        let rows: Vec<&EventRow> = rep.rows.iter().filter(|r| r.kind == section).collect();
        if rows.is_empty() {
            continue;
        }
        out.push_str(&format!("\n[{}]\n", section));
        for row in rows {
            let pct = if rep.total_ms > 0 {
                row.offset_ms as f64 / rep.total_ms as f64
            } else {
                1.0
            };
            let slow = if row.slow {
                format!("{}SLOW{}", red, reset)
            } else {
                "    ".to_string()
            };
            out.push_str(&format!(
                "  {:<28} {}{} {} +{:>6}ms gap {:>6}ms {}\n",
                row.label,
                primary,
                bar(pct, BAR_WIDTH),
                reset,
                row.offset_ms,
                row.gap_ms,
                slow
            ));
        }
    }
    if !rep.failures.is_empty() {
        out.push_str("\n[failed plugins]\n");
        for (target, count) in &rep.failures {
            out.push_str(&format!("  {}x{}{} {}\n", red, count, reset, target));
        }
    }
    out
}

fn cmd_loading(once: bool, log_path: &Path) -> io::Result<()> {
    loop {
        let text = fs::read_to_string(log_path).unwrap_or_default();
        match parse_log(&text) {
            Some(rep) => {
                if !once {
                    print!("\x1b[2J\x1b[H");
                }
                print!("{}", render_report(&rep));
            }
            None => {
                if !once {
                    print!("\x1b[2J\x1b[H");
                }
                println!("waiting for startup events in {}", log_path.display());
            }
        }
        io::stdout().flush()?;
        if once {
            break;
        }
        sleep(Duration::from_millis(500));
    }
    Ok(())
}

fn usage() {
    println!("opencode-custom-theme — custom OpenCode theme suite + startup loading companion");
    println!();
    println!("USAGE:");
    println!("  opencode-custom-theme themes                       list all theme presets with swatches");
    println!("  opencode-custom-theme preview [name]               show palette swatches + sample loading bars");
    println!("  opencode-custom-theme apply [name|--all] [--set]   write TUI theme JSON(s) (optionally set active in tui.json)");
    println!("  opencode-custom-theme build                        build dist/theme_payload.js + native GUI plugin");
    println!("  opencode-custom-theme install                      install native GUI plugin, TUI themes, daemon + ONLOGON task");
    println!("  opencode-custom-theme install-plugin               install ONLY the native OpenCode Desktop GUI plugin");
    println!("  opencode-custom-theme uninstall                    remove native GUI plugin, ONLOGON task, and stop daemon");
    println!("  opencode-custom-theme uninstall-plugin             remove ONLY the native OpenCode Desktop GUI plugin");
    println!("  opencode-custom-theme daemon                       run CDP injection daemon + media server (foreground)");
    println!("  opencode-custom-theme status                       show themes, plugin, payload, CDP, and media status");
    println!("  opencode-custom-theme verify                       verify native plugin / live CDP injection");
    println!("  opencode-custom-theme loading [--once] [--log <p>] live startup timeline from opencode.log");
    println!("  opencode-custom-theme auto-preview [--theme <id>] [--out <png>]");
    println!("                                                     restart OpenCode with theme active and capture screenshot");
    println!("  opencode-custom-theme shot [--out <png>]           capture screenshot via CDP (dev builds)");
    println!("  opencode-custom-theme help                         show this help");
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    let result: io::Result<()> = match cmd {
        "themes" => {
            cmd_themes();
            Ok(())
        }
        "apply" => {
            let mut name: Option<&str> = None;
            let mut apply_all = false;
            let mut set_active = false;
            for arg in args.iter().skip(1) {
                match arg.as_str() {
                    "--all" => apply_all = true,
                    "--set" => set_active = true,
                    other if other.starts_with('-') => {
                        eprintln!("unknown option: {}", other);
                        usage();
                        std::process::exit(2);
                    }
                    other => name = Some(other),
                }
            }
            cmd_apply(name, apply_all, set_active)
        }
        "preview" => {
            let name = args.get(1).map(|s| s.as_str());
            cmd_preview(name)
        }
        "loading" => {
            let mut once = false;
            let mut log_path = default_log_path();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--once" => once = true,
                    "--log" => {
                        if let Some(p) = args.get(i + 1) {
                            log_path = PathBuf::from(p);
                            i += 1;
                        }
                    }
                    other => {
                        eprintln!("unknown option: {}", other);
                        usage();
                        std::process::exit(2);
                    }
                }
                i += 1;
            }
            cmd_loading(once, &log_path)
        }
        "build" => builder::cmd_build(),
        "daemon" => {
            daemon::run();
            Ok(())
        }
        "install" => daemon::install(),
        "install-plugin" => daemon::install_gui_plugin(&daemon::project_root()).map(|_| ()),
        "uninstall" => daemon::uninstall(),
        "uninstall-plugin" => daemon::uninstall_gui_plugin(),
        "status" => daemon::status(),
        "verify" => daemon::verify(),
        "--auto-preview-worker" => {
            let mut out = daemon::project_root()
                .join("preview")
                .join("desktop-theme.png");
            let mut theme_id = DEFAULT_THEME_ID.to_string();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        if let Some(p) = args.get(i + 1) {
                            out = PathBuf::from(p);
                            i += 1;
                        }
                    }
                    "--theme" => {
                        if let Some(t) = args.get(i + 1) {
                            theme_id = t.clone();
                            i += 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            daemon::auto_preview_worker(&out, &theme_id);
            Ok(())
        }
        "auto-preview" => {
            let mut out = daemon::project_root()
                .join("preview")
                .join("desktop-theme.png");
            let mut theme_id = DEFAULT_THEME_ID.to_string();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        if let Some(p) = args.get(i + 1) {
                            out = PathBuf::from(p);
                            i += 1;
                        }
                    }
                    "--theme" => {
                        if let Some(t) = args.get(i + 1) {
                            theme_id = t.clone();
                            i += 1;
                        }
                    }
                    other => {
                        eprintln!("unknown option: {}", other);
                        usage();
                        std::process::exit(2);
                    }
                }
                i += 1;
            }
            daemon::auto_preview(&out, &theme_id)
        }
        "shot" => {
            let mut out = daemon::project_root()
                .join("preview")
                .join("desktop-theme.png");
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        if let Some(p) = args.get(i + 1) {
                            out = PathBuf::from(p);
                            i += 1;
                        }
                    }
                    other => {
                        eprintln!("unknown option: {}", other);
                        usage();
                        std::process::exit(2);
                    }
                }
                i += 1;
            }
            daemon::screenshot(&out)
        }
        "help" | "--help" | "-h" => {
            usage();
            Ok(())
        }
        other => {
            eprintln!("unknown command: {}", other);
            usage();
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_log_tolerates_unstructured_lines_and_stack_traces() {
        let log = "\n\
Error: random stack trace line without timestamp\n\
  at foo.js:12:4\n\
timestamp=2026-12-12T10:00:00.000Z run=r1 msg=\"loading plugin\" id=alpha\n\
malformed middle line\n\
timestamp=2026-12-12T10:00:00.400Z run=r1 msg=\"loading plugin\" id=beta\n\
timestamp=2026-12-12T10:00:00.900Z run=r1 msg=\"mcp connected\" name=rea\n\
timestamp=2026-12-12T10:00:01.000Z run=r1 msg=\"watcher started\"\n";
        let rep = parse_log(log).expect("should parse valid run despite noisy lines");
        assert_eq!(rep.run, "r1");
        assert_eq!(rep.watcher_starts, 1);
        assert_eq!(rep.rows.len(), 3);
        assert_eq!(rep.rows[1].label, "beta");
        assert!(rep.rows[1].slow);
        assert_eq!(rep.total_ms, 900);
    }

    #[test]
    fn roundtrips_timestamps() {
        let ms = parse_ts_ms("2026-12-12T11:45:58.646Z").unwrap();
        assert_eq!(iso_of(ms), "2026-12-12T11:45:58Z");
    }

    #[test]
    fn updates_tui_json_theme_cleanly() {
        let existing = "{\n  \"plugin\": [\"oh-my-openagent\"],\n  \"theme\": \"ember\"\n}\n";
        let next = set_tui_theme_in_json(existing, "midnight-jade");
        assert!(next.contains("\"theme\": \"midnight-jade\""));
        assert!(next.contains("oh-my-openagent"));

        let no_theme = "{\n  \"plugin\": []\n}\n";
        let added = set_tui_theme_in_json(no_theme, "nordic-frost");
        assert!(added.contains("\"theme\": \"nordic-frost\""));
    }
}
