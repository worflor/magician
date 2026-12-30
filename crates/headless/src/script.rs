//! What a script can say to a running server: console commands, and lines that begin with `@`.
//!
//! ```text
//! citadel_bot_shoot 1                      a console command, one a tick
//! @wait 64                                 let 64 ticks pass (`@wait 2s`: two seconds of game time)
//! @at 10s                                  let the game's own clock come to 10 seconds
//! @until player m_iHealth < 100 640        go on when it is so, or fail after 640 ticks
//! @watch player m_iHealth m_vecVelocity    record these from now on
//! @take                                    record all a camera needs of every hero (`@take hero_lash`: of one)
//! @mark reload                             a word in the record at this tick
//! @step 8                                  let 8 ticks pass, then stand still until there is another line
//! @entities                                list every entity in the record
//! @fields CCitadelPlayerPawn               list a class's fields in the record
//! @ray 0 0 100 0 0 -100                    what is along this line
//! @scan player 2                           where the first of them can be hit, a ray every 2 units
//! ```

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Console(String),
    Wait(u64),
    /// Until the game's clock is there, in ticks.
    At(u64),
    Until { who: String, path: String, test: Test, value: f64, limit: u64 },
    Watch { who: String, paths: Vec<String> },
    Mark(String),
    Step(u64),
    Entities,
    Fields(String),
    /// Cast one ray at everything.
    Ray([f32; 3], [f32; 3]),
    /// Cast a grid of rays at the first entity that is `who`.
    Scan { who: String, step: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Test {
    Less,
    More,
    Same,
    Other,
}

impl Test {
    pub fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Test::Less => a < b,
            Test::More => a > b,
            Test::Same => a == b,
            Test::Other => a != b,
        }
    }
}

/// What a camera needs of a hero: which model, where it stands, which way it looks, which side it is on, and how each of its bones is held.
pub const TAKE: [&str; 6] = [
    "m_CBodyComponent.m_skeletonInstance.m_modelState.m_ModelName",
    "m_CBodyComponent.m_skeletonInstance.m_vecAbsOrigin",
    "m_CBodyComponent.m_skeletonInstance.m_angAbsRotation",
    "m_lifeState",
    "m_iTeamNum",
    "bones",
];

/// Ticks to a second.
pub const RATE: u64 = 64;
/// How long an `@until` waits when it doesn't say: ten seconds.
pub const UNTIL: u64 = 10 * RATE;

fn ticks(s: &str) -> Result<u64, String> {
    let bad = || format!("{s:?} is not a number of ticks, or of seconds (2s)");
    match s.strip_suffix('s') {
        Some(t) => t.parse::<f64>().ok().filter(|t| (0.0..=86400.0).contains(t)).map(|t| (t * RATE as f64).round() as u64).ok_or_else(bad),
        None => s.parse().map_err(|_| bad()),
    }
}

pub fn parse(line: &str) -> Result<Line, String> {
    let line = line.trim();
    let Some(d) = line.strip_prefix('@') else { return Ok(Line::Console(line.to_string())) };
    let mut words = d.split_whitespace();
    let what = words.next().unwrap_or("");
    let rest: Vec<&str> = words.collect();
    match (what, rest.as_slice()) {
        ("wait", [n]) => ticks(n).map(Line::Wait),
        ("at", [n]) => ticks(n).map(Line::At),
        ("step", [n]) => ticks(n).map(Line::Step),
        ("mark", [_, ..]) => Ok(Line::Mark(rest.join(" "))),
        ("entities", []) => Ok(Line::Entities),
        ("fields", [c]) => Ok(Line::Fields(c.to_string())),
        ("ray", [a, b, c, d, e, f]) => {
            let v = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("@ray's ends are numbers, not {s:?}"));
            Ok(Line::Ray([v(a)?, v(b)?, v(c)?], [v(d)?, v(e)?, v(f)?]))
        }
        ("scan", [who, step @ ..]) if step.len() < 2 => Ok(Line::Scan { who: who.to_string(), step: step.first().map_or(Ok(crate::scan::DEFAULT_STEP), |s| s.parse().map_err(|_| format!("@scan's spacing is a number, not {s:?}")))? }),
        ("watch", [who, paths @ ..]) if !paths.is_empty() => Ok(Line::Watch { who: who.to_string(), paths: paths.iter().map(|p| p.to_string()).collect() }),
        ("take", who) if who.len() < 2 => Ok(Line::Watch { who: who.first().unwrap_or(&"CCitadelPlayerPawn").to_string(), paths: TAKE.map(String::from).to_vec() }),
        ("until", [who, path, op, value, limit @ ..]) if limit.len() < 2 => Ok(Line::Until {
            who: who.to_string(),
            path: path.to_string(),
            test: match *op {
                "<" => Test::Less,
                ">" => Test::More,
                "=" | "==" => Test::Same,
                "!=" => Test::Other,
                o => return Err(format!("@until compares with <, >, = or !=, not {o:?}")),
            },
            value: match *value {
                "true" => 1.0,
                "false" => 0.0,
                "null" => -1.0,
                v => v.parse().map_err(|_| format!("@until compares with a number, true, false or null, not {v:?}"))?,
            },
            limit: limit.first().map_or(Ok(UNTIL), |l| ticks(l))?,
        }),
        _ => Err(format!("{line:?} is not a line a script can have (`@wait`, `@at`, `@until`, `@watch`, `@take`, `@mark`, `@step`, `@entities`, `@fields`, `@ray`, `@scan`)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_a_command_unless_it_begins_with_an_at_sign() {
        assert_eq!(parse(" say hi "), Ok(Line::Console("say hi".into())));
        assert_eq!(parse("@wait 64"), Ok(Line::Wait(64)));
        assert_eq!(parse("@wait 1.5s"), Ok(Line::Wait(96)));
        assert_eq!(parse("@at 10s"), Ok(Line::At(640)));
        assert_eq!(parse("@step 1"), Ok(Line::Step(1)));
        assert_eq!(parse("@mark two words"), Ok(Line::Mark("two words".into())));
        assert_eq!(parse("@watch player a b.c"), Ok(Line::Watch { who: "player".into(), paths: vec!["a".into(), "b.c".into()] }));
        assert_eq!(parse("@take #3"), Ok(Line::Watch { who: "#3".into(), paths: TAKE.map(String::from).to_vec() }));
        assert!(matches!(parse("@take"), Ok(Line::Watch { who, .. }) if who == "CCitadelPlayerPawn"));
        assert_eq!(parse("@until #3 m_bInReload = true"), Ok(Line::Until { who: "#3".into(), path: "m_bInReload".into(), test: Test::Same, value: 1.0, limit: UNTIL }));
        assert_eq!(parse("@until player m_iHealth < 5 2s"), Ok(Line::Until { who: "player".into(), path: "m_iHealth".into(), test: Test::Less, value: 5.0, limit: 128 }));
        assert_eq!(parse("@ray 1 2 3 4 5 6"), Ok(Line::Ray([1.0, 2.0, 3.0], [4.0, 5.0, 6.0])));
        assert_eq!(parse("@scan player"), Ok(Line::Scan { who: "player".into(), step: 2.0 }));
        assert_eq!(parse("@scan #3 4"), Ok(Line::Scan { who: "#3".into(), step: 4.0 }));
        for bad in ["@ray 1 2 3 4 5", "@ray a 2 3 4 5 6", "@scan", "@scan a b", "@scan a 2 3", "@", "@wait", "@wait x", "@wait -1", "@wait -1s", "@wait 1e99s", "@watch player", "@take a b", "@until a b ~ 1", "@until a b < x", "@until a b < 1 2 3", "@mark", "@nope 1"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn comparisons_are_what_they_say() {
        assert!(Test::Less.holds(1.0, 2.0) && !Test::Less.holds(2.0, 2.0) && Test::More.holds(3.0, 2.0) && Test::Same.holds(2.0, 2.0) && Test::Other.holds(1.0, 2.0));
    }
}
