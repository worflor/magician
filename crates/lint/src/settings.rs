//! Files that hold settings, commands or code and no picture or sound: a cfg, a script, a list of key binds, a
//! compiled shader. A skin needs none, so each one in a pak is named with what it holds (M179), and with
//! whether the game reads that kind from an addon where that has been seen.

/// The most of a file that is read, and the most lines quoted from it.
const MAX_READ: usize = 256 * 1024;
const QUOTED: usize = 4;

/// What kind of settings or code a path holds, or `None` for anything else.
pub fn kind(path: &str) -> Option<&'static str> {
    let p = path.to_ascii_lowercase();
    let file = p.rsplit('/').next().unwrap_or(&p);
    let ext = file.rsplit_once('.').map_or("", |(_, e)| e);
    Some(match ext {
        "vjs_c" | "vts_c" => "a compiled Panorama script",
        "js" | "ts" | "vjs" | "vts" => "a Panorama script",
        "lua" | "nut" | "vlua_c" | "vpulse_c" => "a game script",
        "vcs" => "a compiled shader",
        "gi" => "the game's mount and engine settings",
        "cfg" | "vcfg" | "rc" | "ini" => "a config file of console commands, settings or key binds",
        _ if p.starts_with("cfg/") => "a config file of console commands, settings or key binds",
        "txt" | "lst" | "kv3" | "vdf" | "gameevents" | "res" | "json" if p.starts_with("scripts/") || p.starts_with("panorama/") || ext == "gameevents" => "a settings file",
        _ => return None,
    })
}

/// Whether the game reads the file from an addon's pak, as far as it has been seen: a pak of nine cfg files and a script
/// on the game's own server (`magician headless run`, 6965). `cfg/server.cfg` ran by itself, any other when `exec` named it.
pub fn read_by_the_game(path: &str) -> &'static str {
    let p = path.to_ascii_lowercase();
    if p.ends_with(".vjs_c") || p.ends_with(".vts_c") {
        "the game runs it when a layout names it"
    } else if p == "cfg/server.cfg" {
        "a server that has this pak runs it by itself as it starts (seen on 6965)"
    } else if p.starts_with("cfg/") && p.ends_with(".cfg") {
        "the game's exec command reads it from an addon (seen on 6965); whether anything execs it by itself is not known"
    } else {
        "whether the game reads it from an addon is not known"
    }
}

/// The commands, settings and binds a text names: up to `QUOTED` of its lines, and how many there are.
pub fn holds(data: &[u8]) -> Option<String> {
    let head = &data[..data.len().min(MAX_READ)];
    if head.contains(&0) {
        return None; // not a text
    }
    let text = String::from_utf8_lossy(head);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with(['{', '}', '#']) && *l != "\"config\"").collect();
    if lines.is_empty() {
        return Some("nothing but comments".into());
    }
    let cut = |l: &str| {
        let l: String = l.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        if l.chars().count() > 80 { format!("{}...", l.chars().take(80).collect::<String>()) } else { l }
    };
    // a bind first: it is what a player's keys do
    let mut quoted: Vec<&str> = lines.iter().copied().filter(|l| l.to_ascii_lowercase().trim_start_matches('"').starts_with("bind")).take(QUOTED).collect();
    for l in &lines {
        if quoted.len() < QUOTED && !quoted.contains(l) {
            quoted.push(l);
        }
    }
    let more = lines.len().saturating_sub(quoted.len());
    let more = if more > 0 { format!(" and {more} more line(s)") } else { String::new() };
    Some(format!("{}{more}", quoted.iter().map(|l| format!("'{}'", cut(l))).collect::<Vec<_>>().join(", ")))
}

/// Calls in a script that reach the console or the player's settings, by the names Panorama gives them.
pub fn console_calls(data: &[u8]) -> Vec<&'static str> {
    const CALLS: &[&str] = &["ConsoleCommand", "SetSettingString", "SetSettingFloat", "SetSettingInt", "SetSettingBool", "SetConvar"];
    let has = |n: &str| data.windows(n.len()).any(|w| w == n.as_bytes());
    CALLS.iter().copied().filter(|n| has(n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_are_quoted_first_and_nothing_long_or_odd_gets_through() {
        let text = format!("// hello\n{}bind w \"+left\"\n", "r_shadows 0\n\tfps_max\u{7} 60\n".repeat(400));
        let says = holds(text.as_bytes()).unwrap();
        assert!(says.starts_with("'bind w \"+left\"'") && says.contains("'fps_max 60'") && says.contains("more line(s)"), "{says}");
        assert!(holds("x".repeat(5000).as_bytes()).unwrap().len() < 100);
        assert_eq!(holds(b"\0\x01").as_deref(), None);
        assert_eq!(holds(b"// only this\n").as_deref(), Some("nothing but comments"));
        assert_eq!(console_calls(b"GameInterfaceAPI.SetSettingFloat('fov', 150)"), ["SetSettingFloat"]);
    }
}
