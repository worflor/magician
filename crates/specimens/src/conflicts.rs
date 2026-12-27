//! Two downloads at once: which of a player's mods meet, which only look as if they do, and which release fixes another.

use crate::release::{family, Mod, Ships};
use crate::{Action, Effect};
use std::collections::{BTreeMap, BTreeSet};

/// What is kept of a release once its cases are made: enough to hold it against the others.
pub struct Release {
    pub name: String,
    pub hero: Option<String>,
    pub pak: String,
    /// Each path with its checksum and size.
    pub files: BTreeMap<String, (u32, usize)>,
    /// The files of the game's that this mod uses and leaves as they are.
    pub uses: BTreeSet<String>,
    /// The files that the game's own version of one of its files uses and this mod's version does not.
    pub drops: BTreeSet<String>,
    /// Whether a game update broke part of it.
    pub outdated: bool,
    /// The release's own file as a case: where it is in the set, its size and its SHA-256.
    pub zip: Download,
    /// The case that is the same pak under another number, and that number.
    pub renumbered: Option<(Download, String)>,
}

#[derive(Clone, Default)]
pub struct Download {
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
}

impl Release {
    pub fn of(m: &Mod, game: &dyn Ships, valve: &dyn Fn(&str) -> Option<Vec<u8>>, outdated: bool, zip: Download, renumbered: Option<(Download, String)>) -> Release {
        let asks = |data: &[u8]| resource::parse(data).map(|r| lint::ref_targets(&r)).unwrap_or_default();
        let all: BTreeSet<String> = m.files.iter().flat_map(|f| asks(&f.data)).collect();
        let had = m.files.iter().filter(|f| game.ships(&f.path)).filter_map(|f| valve(&f.path)).flat_map(|d| asks(&d));
        let drops = had.filter(|t| !all.contains(t) && !m.has(t)).collect();
        let uses = all.into_iter().filter(|t| !m.has(t) && game.ships(t)).collect();
        let files = m.files.iter().map(|f| (f.path.clone(), (vpk::crc32(&f.data), f.data.len()))).collect();
        Release { name: m.name.clone(), hero: m.hero(game), pak: m.pak.clone(), files, uses, drops, outdated, zip, renumbered }
    }

    /// The paths both hold with different bytes.
    fn shared(&self, o: &Release) -> Vec<String> {
        self.files.iter().filter(|(p, is)| o.files.get(*p).is_some_and(|x| x != *is)).map(|(p, _)| p.clone()).collect()
    }

    /// The files of the game's that this mod changes and the other one's files no longer ask for.
    fn hidden_by(&self, o: &Release) -> Vec<String> {
        self.files.keys().filter(|p| o.drops.contains(*p)).cloned().collect()
    }

    /// Whether one changes a file of the game's that the other counts on.
    fn leans_on(&self, o: &Release) -> bool {
        self.uses.iter().any(|p| o.files.contains_key(p)) || o.uses.iter().any(|p| self.files.contains_key(p))
    }
}

/// A release that a game update broke, and the first one after it that none has.
pub struct Update {
    pub broken: String,
    pub fixed: String,
}

/// `all` is in order of name and version.
pub fn updates(all: &[Release]) -> Vec<Update> {
    let next = |i: usize, r: &Release| all[i + 1..].iter().find(|n| family(&n.name) == family(&r.name) && !n.outdated).map(|n| n.name.clone());
    all.iter().enumerate().filter(|(_, r)| r.outdated).filter_map(|(i, r)| Some(Update { broken: r.name.clone(), fixed: next(i, r)? })).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// They hold the same paths with different bytes.
    Meet,
    /// The second is the next version of the first.
    Versions,
    /// The second no longer uses files that the first changes.
    Hidden,
    /// Nothing of one touches the other.
    Apart,
    /// Nothing touches, and both paks have the same number.
    SameNumber,
    /// One release, downloaded twice.
    Twice,
}

/// Two downloads that a player wants at once.
pub struct Conflict {
    pub kind: Kind,
    pub a: usize,
    pub b: usize,
    /// The paths both hold with different bytes, or for `Hidden` the ones the first changes for nothing.
    pub paths: Vec<String>,
    pub same_number: bool,
    /// The number the second one's pak gets for this case, when it is not its own.
    pub number: Option<String>,
}

/// `pak10_dir.vpk` with another number that far from its own, or on the other side when there is no such number.
fn moved(pak: &str, by: i32) -> Option<String> {
    let n: i32 = pak.strip_prefix("pak")?.strip_suffix("_dir.vpk")?.parse().ok()?;
    n.checked_add(by).filter(|n| (1..=99).contains(n)).map(|n| format!("pak{n:02}_dir.vpk"))
}

/// Of `newest` (indices into `all`): every two that meet or hide each other, and for each mod one other that it has
/// nothing to do with, once as they are and once with one number. Then each mod with the version before it.
pub fn conflicts(all: &[Release], newest: &[usize]) -> Vec<Conflict> {
    let mut out = Vec::new();
    let mut numbered = BTreeSet::new();
    for (n, &a) in newest.iter().enumerate() {
        for &b in &newest[n + 1..] {
            let (x, y) = (&all[a], &all[b]);
            let (shared, same_number) = (x.shared(y), x.pak == y.pak);
            if !shared.is_empty() {
                // as they are, and once with each in front, whichever of those they are not already
                let put = [moved(&x.pak, 1).filter(|_| x.pak >= y.pak), moved(&x.pak, -1).filter(|_| x.pak <= y.pak)];
                out.push(Conflict { kind: Kind::Meet, a, b, paths: shared.clone(), same_number, number: None });
                out.extend(put.into_iter().flatten().map(|n| Conflict { kind: Kind::Meet, a, b, paths: shared.clone(), same_number: false, number: Some(n) }));
                continue;
            }
            for (a, b, paths) in [(a, b, x.hidden_by(y)), (b, a, y.hidden_by(x))] {
                if !paths.is_empty() {
                    out.push(Conflict { kind: Kind::Hidden, a, b, paths, same_number, number: None });
                }
            }
            // one draws with a file the other changes: neither a conflict nor clearly none, so it is no case
            if x.leans_on(y) || !x.hidden_by(y).is_empty() || !y.hidden_by(x).is_empty() || !numbered.insert(a) {
                continue;
            }
            if !same_number {
                out.push(Conflict { kind: Kind::Apart, a, b, paths: vec![], same_number, number: None });
            }
            out.push(Conflict { kind: Kind::SameNumber, a, b, paths: vec![], same_number: true, number: (!same_number).then(|| x.pak.clone()) });
        }
    }
    for &b in newest {
        if let Some((_, number)) = &all[b].renumbered {
            out.push(Conflict { kind: Kind::Twice, a: b, b, paths: vec![], same_number: false, number: Some(number.clone()) });
        }
        if let Some(a) = (0..b).rev().find(|&a| family(&all[a].name) == family(&all[b].name)) {
            out.push(Conflict { kind: Kind::Versions, a, b, paths: all[a].shared(&all[b]), same_number: all[a].pak == all[b].pak, number: None });
        }
    }
    out
}

/// What is true of a pair, in the words of the labels.
pub struct Says {
    pub title: &'static str,
    pub fault: Option<&'static str>,
    pub also_wrong: &'static [&'static str],
    pub effect: Effect,
    pub action: Action,
    pub game: String,
    pub why: &'static str,
    pub known: &'static str,
}

impl Says {
    pub fn wrong(&self) -> Vec<&'static str> {
        self.fault.iter().chain(self.also_wrong).copied().collect()
    }
}

const PATHS: &str = "It follows from the paths and bytes in the two paks, and from the game taking a file from the lowest number that has it.";

impl Conflict {
    pub fn id(&self, all: &[Release]) -> String {
        let end = match self.kind {
            Kind::SameNumber => "+same-number",
            Kind::Twice => return format!("conflicts/{}+twice", all[self.a].name),
            _ if self.number.is_none() => "",
            _ if self.wins(all) == Some(all[self.a].name.as_str()) => "+first-wins",
            _ => "+second-wins",
        };
        format!("conflicts/{}+{}{end}", all[self.a].name, all[self.b].name)
    }

    /// The release whose files the game takes where both have one: the lower number. `None` when they have the same one.
    pub fn wins<'a>(&self, all: &'a [Release]) -> Option<&'a str> {
        let (a, b) = (&all[self.a], &all[self.b]);
        let theirs = self.number.as_ref().unwrap_or(&b.pak);
        match a.pak.cmp(theirs) {
            _ if !matches!(self.kind, Kind::Meet | Kind::Versions) => None,
            std::cmp::Ordering::Less => Some(&a.name),
            std::cmp::Ordering::Greater => Some(&b.name),
            std::cmp::Ordering::Equal => None,
        }
    }

    pub fn says(&self, all: &[Release]) -> Says {
        let (a, b) = (&all[self.a].name, &all[self.b].name);
        let files = if self.paths.len() == 1 { "one file".to_string() } else { format!("{} files", self.paths.len()) };
        let same: &[&str] = if self.same_number { &["same-pak-number"] } else { &[] };
        let number = if self.same_number { " Both paks come with the same number, so one has to get another first." } else { "" };
        let first = self.wins(all).map_or("the pak with the lower number wins each one".to_string(), |w| format!("{w} has the lower number and wins each one"));
        match self.kind {
            Kind::Meet => Says {
                title: "Two mods that change the same files",
                fault: Some("shared-path"),
                also_wrong: same,
                effect: Effect::Partly,
                action: Action::Warn,
                game: format!("The two share {files} with different bytes, and {first}. The rest of both mods shows, so the player gets a mix.{number}"),
                why: "Name both mods and let the player pick, or say which one wins",
                known: PATHS,
            },
            Kind::Versions => Says {
                title: "Two versions of one mod",
                fault: Some("two-versions"),
                also_wrong: same,
                effect: Effect::Partly,
                action: Action::CleanUp,
                game: format!("The two differ in {files} they share, and {first}. Whatever only one of them has shows too, so the player can get the older version or a mix.{number}"),
                why: "Install the newer one and take the older one out",
                known: PATHS,
            },
            Kind::Hidden => Says {
                title: "A mod that another one hides",
                fault: Some("unused-file"),
                also_wrong: same,
                effect: Effect::Partly,
                action: Action::Warn,
                game: format!("{a} changes {files} that the game's own model uses. {b} replaces that model with one that doesn't, so what {a} does there is not seen.{number}"),
                why: "No path is in both paks, so comparing paths finds nothing. Compare what the files in each ask for",
                known: "It follows from what the files in each pak ask for.",
            },
            Kind::Apart => Says {
                title: "Two mods that have nothing to do with each other",
                fault: None,
                also_wrong: &[],
                effect: Effect::AsMade,
                action: Action::Install,
                game: "Neither gets in the way of the other.".into(),
                why: "No path is in both, and neither changes a file of the game's that the other uses",
                known: "It follows from the paths in the two paks and what their files ask for.",
            },
            Kind::SameNumber => Says {
                title: "Two mods whose paks have the same number",
                fault: Some("same-pak-number"),
                also_wrong: &[],
                effect: Effect::Partly,
                action: Action::CleanUp,
                game: format!("Copied as they are, {b} overwrites {a} and only one shows. With a number each, both show as their maker meant."),
                why: "No path is in both, so give one a free number and install the two",
                known: "Two files in one folder can't have the same name.",
            },
            Kind::Twice => Says {
                title: "The same mod downloaded twice",
                fault: None,
                also_wrong: &[],
                effect: Effect::AsMade,
                action: Action::Install,
                game: "The two hold the same files, so it does not matter which one wins.".into(),
                why: "Every file they share has the same bytes, so there is nothing to warn about. One copy is enough",
                known: PATHS,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(name: &str, pak: &str, files: &[(&str, u32)], uses: &[&str], outdated: bool) -> Release {
        Release { name: name.into(), hero: None, pak: format!("{pak}_dir.vpk"), files: files.iter().map(|(p, c)| (p.to_string(), (*c, 1))).collect(), uses: uses.iter().map(|u| u.to_string()).collect(), drops: BTreeSet::new(), outdated, zip: Download::default(), renumbered: None }
    }

    #[test]
    fn a_pak_number_at_the_end_of_numbers_has_no_neighbour() {
        assert_eq!(moved("pak2147483647_dir.vpk", 1), None);
        assert_eq!(moved("pak-2147483648_dir.vpk", -1), None);
        assert_eq!(moved("pak10_dir.vpk", -1), Some("pak09_dir.vpk".into()));
    }

    #[test]
    fn pairs_meet_or_do_not_or_only_share_a_number() {
        let all = [
            release("A_1.0.0", "pak10", &[("a", 1), ("s", 1)], &[], false),
            release("B_1.0.0", "pak10", &[("a", 2), ("s", 1)], &[], false),
            release("C_1.0.0", "pak12", &[("c", 1)], &[], false),
            release("D_1.0.0", "pak13", &[("d", 1)], &["c"], false),
        ];
        let got: Vec<(Kind, usize, usize)> = conflicts(&all, &[0, 1, 2, 3]).iter().map(|c| (c.kind, c.a, c.b)).collect();
        // the file both hold with the same bytes is no conflict, and D uses a file of the game's that C changes
        assert_eq!(got, [(Kind::Meet, 0, 1), (Kind::Meet, 0, 1), (Kind::Meet, 0, 1), (Kind::Apart, 0, 2), (Kind::SameNumber, 0, 2), (Kind::Apart, 1, 2), (Kind::SameNumber, 1, 2)]);
        assert_eq!(conflicts(&all, &[0, 1])[0].paths, ["a"]);
        assert_eq!(conflicts(&all, &[0, 1])[0].says(&all).also_wrong, ["same-pak-number"]);
        // the same two with one in front, both ways, where who wins is known
        let ways: Vec<_> = conflicts(&all, &[0, 1]).iter().map(|c| (c.id(&all), c.number.clone(), c.wins(&all).map(str::to_string))).collect();
        assert_eq!(ways[0], ("conflicts/A_1.0.0+B_1.0.0".into(), None, None));
        assert_eq!(ways[1], ("conflicts/A_1.0.0+B_1.0.0+first-wins".into(), Some("pak11_dir.vpk".into()), Some("A_1.0.0".into())));
        assert_eq!(ways[2], ("conflicts/A_1.0.0+B_1.0.0+second-wins".into(), Some("pak09_dir.vpk".into()), Some("B_1.0.0".into())));
    }

    #[test]
    fn a_mod_can_hide_another_that_it_shares_no_path_with() {
        let mut all = [release("A_1.0.0", "pak09", &[("glove", 1)], &[], false), release("B_1.0.0", "pak10", &[("body", 1)], &[], false)];
        all[1].drops.insert("glove".into());
        let got = conflicts(&all, &[0, 1]);
        assert_eq!(got.iter().map(|c| (c.kind, c.a, c.b, c.paths.len())).collect::<Vec<_>>(), [(Kind::Hidden, 0, 1, 1)]);
    }

    #[test]
    fn a_mod_and_the_version_before_it_are_a_pair() {
        let all = [release("A_1.0.0", "pak09", &[("x", 1)], &[], true), release("A_1.0.1", "pak09", &[("x", 2)], &[], false)];
        assert_eq!(conflicts(&all, &[1]).iter().map(|c| (c.kind, c.a, c.b)).collect::<Vec<_>>(), [(Kind::Versions, 0, 1)]);
    }

    #[test]
    fn a_broken_release_points_at_the_next_that_works() {
        let r = |n: &str, old: bool| release(n, "pak10", &[], &[], old);
        let got = updates(&[r("A_1.0.0", true), r("A_1.0.1", true), r("A_1.0.2", false), r("B_1.0.0", true)]);
        assert_eq!(got.iter().map(|u| (u.broken.as_str(), u.fixed.as_str())).collect::<Vec<_>>(), [("A_1.0.0", "A_1.0.2"), ("A_1.0.1", "A_1.0.2")]);
    }
}
