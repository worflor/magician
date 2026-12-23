# What a label says

Each case is a folder with a `case.json` for programs and a `README.md` for people. `index.json` has one entry for each case, with the parts most tools need. All text is UTF-8. Every field in a table here is always there, and `null` or an empty list means there is nothing to say. New fields can appear at any time. The number in `schema` goes up when one changes its meaning or goes away.

## Words

- A **pak** is a VPK archive, Valve's own format. The game loads `pak01_dir.vpk` to `pak99_dir.vpk` from its `addons` folder, and the lowest number wins when two hold the same file.
- A **compiled file** has a name that ends in `_c`, such as `body.vmat_c`. The game reads only those.
- A **build** is the number of a version of Deadlock. Updates break mods, so every label says which one it was checked against.
- [Magician](https://github.com/worflor/magician) is the tool that makes the cases. Its linter has a code for each thing it looks for, such as `M030`, and `magician rules` explains them.

## The truth

| Field | What it holds |
|---|---|
| `truth.effect` | What the player gets when the pak is installed as it is |
| `truth.fault` | What is wrong, in one word. `null` when nothing is. When more than one thing is, this is the one that takes more to put right, so a pak's name or number never comes first |
| `truth.also_wrong` | More words, when more than one thing is wrong |
| `truth.game` | What the game does |
| `truth.manager` | What a mod manager should do |
| `truth.also_fine` | Other answers that are good too |
| `truth.result` | What should be in the `addons` folder once a tool did right: the releases or cases whose `files.json` lists it, a pak for each. `null` when no pak should be there, or when the player has to pick one of two mods |
| `truth.why` | The reason |
| `hazard` | What installing it can cost you, when that is more than a wrong picture |

For the group `downloads`, `effect` is what the player gets once the mod is out of the download. It is `no-change` when there is no whole pak in there to take out.

For the group `conflicts`, `manager` is for a player who has the first download and adds the second. `refuse` means that the second one is turned away.

{{groups}}

{{effects}}

The rule for `manager`, the first that fits from the top:

{{actions}}

`also_fine` has every other answer that this makes good. It is the same rule for every case:

| Answer | It is good too when |
|---|---|
{{also_fine}}

{{faults}}

## How it is known

| Field | What it holds |
|---|---|
| `evidence.kind` | `game`: this very pak was in the game and somebody looked. `game-alike`: another mod with the same thing done to it was. `released`: its maker made and played it on an older build, and nothing in it is out of date on this one. `format`: it follows from how the files work |
| `evidence.build` | The build of the look, or for `released` the one in the release's own notes |
| `evidence.like` | For `game-alike`, the case that was looked at. `seen.tsv` in the repository has a line for every look |
| `evidence.how` | What was seen, or how it is known |

## How it was made

| Field | What it holds |
|---|---|
| `mods` | The release, or the two in a conflict |
| `made.from_sha256` | The release's own checksum, the same as GitHub gives for it. An `as-released` download is that file, byte for byte |
| `made.changed` | The one thing that was done, naming the file |
| `made.pak_sha256` | The checksum of the pak in it. `null` when there is no pak |
| `made.version` | The version of Magician that made it |
| `downloads` | The files to give your tool: `file` is the path in a set with zips, then `bytes` and `sha256` |
| `members` | What is in the zip, in order. A zip of more than 60 files says how many instead |
| `paths` | The files it is about, as the case has them: paths in the pak, or names in the zip. One that ends in `/` is a folder, one that was left out is under the path it should have, and the list is empty when it's about the whole download. For a conflict, the ones both paks hold with different bytes, or for `unused-file` the ones the first changes for nothing |
| `wins` | Only for a conflict: the release whose files the game takes where both have one. `null` when the numbers are the same, or when no file is in both |

A conflict has two downloads. They are the `as-released` zips of the two mods where nothing had to change.

Every release has a `files.json` beside its cases, with the SHA-256 of each file in its pak. So has every case whose own pak is the right one to install and isn't the released one. Hold what your tool makes against that: `score.py --fixed` does.

## What Magician says

This is one tool's opinion, kept apart from the truth. A conflict has none.

| Field | What it holds |
|---|---|
| `magician.build` | The build it was checked against |
| `magician.new_codes` | What the linter says. For a copy that was changed, only what it doesn't say about the release itself |
| `magician.stops_with` | Its words when it can't read the pak |
| `magician.expected` | The code the case should get. `null` when there is none for it |

## index.json

`cases` repeats `id`, `mods`, `group`, `title`, `hazard` and `downloads`, and has the words from `truth` and `evidence` without the folder around them. It adds:

| Field | What it holds |
|---|---|
| `case` | The kind of case, the same for every mod |
| `wins` | The same as in the case. `null` for a case with one download |
| `families` | The mods without their versions |
| `heroes` | The heroes, by the game's own names for them |
| `split` | `dev` or `test`. All cases of the hero with the most releases are `dev`, and every other hero's are `test`. Every way to break one mod is in both halves. Not every kind of pair is: [CASES.md](CASES.md) counts each kind in each half. `null` for a pair with a hero from each |

`updates` has pairs of releases: a game update broke part of `broken`, and `fixed` is the next one that no update has broken.
