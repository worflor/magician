//! magician: Deadlock mod toolkit CLI.

use lint::{Baseline, Input, ModFile, Severity, RULES};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

/// Human-readable output. `--json` turns it off: stdout then carries one JSON document and nothing else.
static TEXT: AtomicBool = AtomicBool::new(true);
/// Set while one command runs another's work for its result (`check` running a grade): their reports stay unsaid.
static QUIET: AtomicBool = AtomicBool::new(false);

/// `println!` for the human report: silent under `--json`. Defined before the modules so they can use it.
macro_rules! say {
    ($($t:tt)*) => {
        if crate::TEXT.load(std::sync::atomic::Ordering::Relaxed) && !crate::QUIET.load(std::sync::atomic::Ordering::Relaxed) {
            outln!($($t)*)
        }
    };
}

/// `println!` and `print!` that survive a reader closing the pipe (`magician ... | head`): see out.rs.
macro_rules! outln {
    () => {
        crate::out::stdout("\n")
    };
    ($($t:tt)*) => {
        crate::out::stdout(&format!("{}\n", format_args!($($t)*)))
    };
}
macro_rules! out {
    ($($t:tt)*) => {
        crate::out::stdout(&format!($($t)*))
    };
}
/// `eprintln!` the same way.
macro_rules! errln {
    ($($t:tt)*) => {
        crate::out::stderr(&format!("{}\n", format_args!($($t)*)))
    };
}

mod archive;
mod build;
mod cli;
mod changescmd;
mod checkcmd;
mod diffcmd;
mod clothcmd;
mod csdk;
mod corpuscmd;
mod witness;
mod doctor;
mod frontdoor;
mod gamefiles;
mod gone;
mod gameinfo;
mod headlesscheck;
mod headlesshit;
mod headlesskept;
mod headlessos;
mod headlesscmd;
mod help;
mod heroes;
mod initcmd;
mod install;
mod jsonout;
mod lock;
mod markcmd;
mod exprcmd;
mod materialcmd;
mod meshcmd;
mod manifest;
mod modctx;
mod newcmd;
mod out;
mod patchcmd;
mod patchday;
mod paths;
mod progress;
mod proofs;
mod rehearse;
mod says;
mod resolve;
mod resources;
mod scene;
mod matte;
mod sightcmd;
mod specimenscmd;
mod style;
mod update;
mod updateapply;

/// The usage text up to the section on the options several commands take. Each command's paragraphs name the options
/// only it takes, and those are the options it accepts (cli.rs): an option the code reads belongs in its command's
/// paragraphs, or in `SHARED` when several commands take it.
const USAGE_HEAD: &str = "\
Magician is a compiler for Deadlock mods. It builds a mod, checks it, tests it, and says what broke when Valve patches the game.

Start here:
  magician doctor [--mod mod.toml] [--updates] [--source LOCATION] [--json]
                                                this machine's setup, one line each with its fix: the toolchain, the game
                                                and its build, the baseline, the viewer, the CSDK, the policy, the mod of
                                                this folder; --updates adds the update check (the only thing doctor
                                                does online; without it doctor never touches the network)
  magician new <hero> [--slug NAME] [--dir DIR] [--name NAME] [--author NAME] [--json]
                                                start a skin from nothing: a mod folder (DIR/<slug>, default
                                                <hero>-skin) with a mod.toml whose [target] is the hero's real model and
                                                skeleton, an addon folder at the game's paths with .gitignore files that
                                                keep Valve-derived files out of git, a package for tools/bundle.py, two
                                                in-game scenarios and a README with the next commands. Into a folder
                                                that is there (sketches before a manifest) it writes only the files it
                                                lacks and names the rest; never over a mod, never copies a Valve file
  magician init [<pak>... | <archive>... | <addon dir>] [--out DIR] [--hero HERO] [--slug SLUG] [--name NAME] [--force] [--json]
                                                write a mod.toml for paks (or the paks here) or an addon's sources: the
                                                hero from the files it replaces, slug and name from the folder. A pak
                                                is described where it lies, its mod.toml beside it; with --out it is
                                                copied into that folder instead. The paks in a download (.zip; .7z and
                                                .rar through bsdtar) are taken out into --out, else a new folder named
                                                for the download; with nothing named, the one download in this folder
                                                is its mod and its paks come out here. Each copy is proven the same
                                                bytes; a pak whose every file another ships byte for byte is left out
  magician check [<folder> | <mod.toml> | --mod <mod.toml>] [--light] [--verbose] [--baseline FILE] [--json]
                                                the mod's one verdict on the installed build: its paks linted and graded
                                                together, drift since its last proven build, its scene patches; exit 1
                                                broken, 4 re-prove (not proven on this build), 0 clean; --baseline
                                                judges against a baseline file instead of the installed build's

The toolkit's Python, through the same door (everything after the verb is the tool's own, --help included, with its
stdio and exit code; the toolkit folder is MAGICIAN_HOME, `home =`, else the one above this binary holding
ingame/mod_session.py; Python is MAGICIAN_PYTHON, `python =`, else python, python3 (or py -3 on Windows); exit 2 when
either is not there):
  magician session qa --mod <folder> --out <dir> [scenario]...
                                                ingame/mod_session.py: a mod's in-game session (up, run, film, down,
                                                sheets, index, all, qa, sweep, where, join, group); `magician session --help`
                                                for the rest
  magician reprove [--mod <folder>]... [--plan] | reprove accept <pass dir>
                                                ingame/reprove.py: patch day in game: the patch-day check, then each mod
                                                that needs it gets a vanilla pass (when the build has no baseline) and
                                                its own pass, and one report gives each a state (exit 0 ready, 4 look,
                                                1 failed); `accept` records a pass that was looked at with `prove`
  magician camera check <shots.txt> --take <take.dem> [--fix OUT.txt]
  magician camera find|cover|live|matte <what to see> --take <take.dem> --beat B | views|home | seen|compare <shots.txt> <film folder>...
                                                cinema/look.py: what a take's cameras will see before anything is
                                                filmed (what hides it, who stands in front, where to film from
                                                instead), a shot from what you want to see, a camera that follows as
                                                the take plays (`live`), matte paks, still-view and standing-spot checks
                                                (`views`, `home`), and what a film really showed, with the retake; a take
                                                is a recording or a `headless run` with `@take` in its script;
                                                `magician camera --help` for the rest
  magician bundle <bundle.json> [--zip] [--out DIR] [--target divine]
                                                tools/bundle.py: the release, one zip of paks, readme, changelog and
                                                previews for the store, DMM and Divine alike, its facts beside it; or
                                                the Divine Skins page kit for it; `magician bundle --help`
  magician source <source.json> [--out DIR] [--prune]
                                                tools/source.py: a static Deadlock Mod Manager mod source from bundles;
                                                `magician source --help`
  magician publish nexus <bundle.json> [--zip FILE] [--mod mod.toml] [--page] [--dry-run] [--ignore-gate]
                                                tools/publish.py: the bundle's zip onto a Nexus Mods page made on the
                                                site, as a new version of its file or, the first time, as a new file
                                                (the page and file in bundle.json's nexus block, the key in
                                                NEXUSMODS_API_KEY); --page also sets the page's summary and description
                                                from files; refused (exit 3) when the release gate on the zip's own paks
                                                has a blocker; --dry-run says what would go where and sends nothing;
                                                `magician publish --help`

Inside a mod's folder (one with a mod.toml, or below one) check, ls, lint, grade, drift, release, install, uninstall,
prove, footprint and scene check|install need nothing after the verb: the paks, hero, addon, allowances, last proven
build and scene patches come from the mod.toml (its [mod] paks, else the paks beside it, else the ones installed for it),
and what was used is said on stderr. Anything given explicitly wins. A hero is named any way: lash, Lash, hero_lash,
\"Lady Geist\" or its model's path.

Every other command:
  magician baseline [--game DIR] [--out FILE]   snapshot the installed build's file table (citadel + core) and, beside it,
                                                rig.tsv (every skeleton's bones, every anim graph's control parameters)
                                                engine.tsv (size and sha256 of every executable, library and shader
                                                archive the build ships, and gameinfo.gi as shipped) and classes.tsv
                                                (every class the game's libraries describe, with its fields)
  magician ls <vpk> [prefix] [--json]           list files: path, crc, size
  magician diff <a.vpk> <b.vpk> [--gone] [--verbose] [--json]
                                                whether two paks are the same mod: the same file, or each path only in
                                                one, the same bytes, recompiled (only the compiler's record differs) or
                                                different, with what differs in it: a material's parameters, a texture's
                                                pixels, a model's surfaces, bones, hitboxes and cloth, the values of an
                                                effect, a sound, a clip or a data file (a few of each; --verbose lists
                                                them all); exit 0 when no file differs in what it holds, 1 when one does;
                                                --gone lists only what the second no longer has: files, and a model's
                                                meshes, cloth, face shapes, bones, hitboxes and the like; exit 1 when it
                                                has fewer of something, 0 when things only have other names
  magician refs <vpk> <path> [--with <vpk>]... [--baseline FILE] [--json]
                                                what a compiled resource depends on, and where each is found: in the
                                                pak(s) given, then in the game (the installed one, or the one
                                                --baseline holds), as lint resolves; with no game it is said to be
                                                unknown, never missing (a path in a pak, here and for dump, mesh and
                                                cloth, can be given as its source: models/x.vmdl for models/x.vmdl_c)
  magician dump <vpk> <path> [--block TAG | --hitboxes] [--json]
                                                a compiled resource block, a texture's header, a sound's length and
                                                level, or native hitbox records (JSON)
  magician dump --text FILE                     re-print a KV3 text file (e.g. a decompile) in the same form, to diff
  magician index [--game DIR] [--out FILE] [--json]
                                                build the users index (who uses each game file) for shared-file lint
  magician corpus [--game DIR] [--only SECTION] [--out FILE]
                                                calibrate the rules on Valve's own content: how often each calibrated
                                                rule's test fires on the installed build's heroes, which are known to
                                                work (cloth in the air, voice line length, attachments); --only runs
                                                attachments, cloth, voice, mesh, readable or effects (comma-separated,
                                                no corpus.tsv overwrite unless --out is given); writes
                                                <reference>/<build>/corpus.tsv, which `rules` reads
  magician specimens --mod <release>... --out DIR [--only CASE]... [--labels] [--replace] [--seen FILE] [--verify INDEX]
                                                working mods broken on purpose, with labels, for people who build mod
                                                tools. Takes releases as players get them (.zip, .vpk or a folder of
                                                them). The newest of each mod is broken in every way it has a place
                                                for, one at a time, beside harmless look-alikes; mods are tried two at a
                                                time; and a release that a game update broke is paired with its fix.
                                                Each label says what was done, what the game does with it, how that is
                                                known, what a manager should do and what lint says. The same releases
                                                on the same build make the same bytes. --labels leaves the zips out,
                                                --replace takes an older set out of DIR first, --verify compares with
                                                an index.json, --seen has a line for each pak somebody looked at in
                                                game (case, the pak's SHA-256, build, what was seen; tabs). Exit 1:
                                                lint missed a fault it has a rule for, or --verify found a difference
  magician kv <vpk> <prefix> <key> [--block TAG] [--json]
                                                every scalar under a key containing <key>, across files (evidence)
  magician textures <vpk> [prefix] [--list] [--json]
                                                texture formats and non-power-of-two sizes, per top folder
  magician scan <vpk> [prefix] [--with <vpk>]... [--baseline FILE] [--json]
                                                parse every compiled resource under a prefix: parse failures and
                                                references found neither in the pak(s) given nor in the game (the
                                                installed build, or the one --baseline holds). Exits 1 when a file
                                                is damaged or doesn't parse
  magician mesh <vpk> <model path> [--against valve|none] [--with <vpk>]... [--out DIR] [--glb FILE] [--no-png]
                [--fairplay VIEW] [--fairplay-unit U] [--json-out FILE] [--json]
                                                a compiled model's mesh verdict against Valve's (mesh rules M100-M148 and M183),
                                                silhouettes (the five straight views, and the least of
                                                seventeen other angles), x-ray sheet; --glb proves the native decode against an
                                                export; --json-out writes the verdict to a file as JSON; --fairplay
                                                draws one view twice from the same camera, the model shaded and what
                                                fair play tests (the hitboxes, both outlines, the surface past the
                                                lines), at U units a pixel (0.1)
  magician cloth <vpk> <model path> [--against valve|none] [--shapes] [--zeta RATIO] [--json]
                                                what the compiler made of a model's cloth, read from the compiled
                                                FeModel (PHYS): per chain static/free counts, goal and vertex attraction,
                                                gravity, collision and stray radii, rods, shapes and their layers, beside
                                                Valve's model at the same path, and the goal_strength and goal_damping
                                                each joint was given; --zeta works out the goal_damping to type for the
                                                damping ratio wanted (0.35 swings once and settles, 0.1 rings on)
  magician changes <a> [<b> | --against valve] [--verbose] [--json]
                                                what a mod changed in an effect, a sound, a sound event file, a
                                                particle snapshot, an animation clip or a game data file, against Valve's
                                                file at the same path (or against b): every value that differs, by its path, with both, and
                                                for an effect what a player reads from each (layers, reach, strength,
                                                time). A file is <pak.vpk>:<path>, valve:<path> or a compiled file; a
                                                pak alone is every such file it replaces. Exit 1 when they differ
  magician cache [stats|clear]                  the findings cache (MAGICIAN_CACHE, else the platform's cache folder;
                                                `magician paths` shows it); any command takes --no-cache
  magician lint <mod.vpk>... [--baseline FILE] [--built-against FILE] [--allow FILE]... [--deep] [--timings]
                [--findings-out FILE] [--json-out FILE] [--sources DIR]... [--addon-root DIR] [--users FILE] [--json]
                                                check a mod against a game build (exit 1 on errors); --findings-out
                                                writes the run down for a grade to judge (what release does); --json
                                                prints the run as one JSON document (magician.lint/1) instead of the
                                                report; --sources and --addon-root name addon content trees, and a
                                                referenced file with no source left in them is M032; with no --allow,
                                                the allowances are the addon root's magician.allow, else those of the
                                                mod.toml at or above the pak (install's --project); --users names the
                                                users index (default: the build's, which `magician index` writes)
  magician witness <pak>... --log FILE [--vanilla FILE] [--pass NAME]
                                                hold the paks' lint findings (with lint's options) against what the game
                                                said in an in-game pass: --log is that pass's console.log (snd_showstart
                                                on), --vanilla the same scenarios' log without the mod; each finding is
                                                confirmed, contradicted, not reached (with what would reach it), a
                                                frame's (with the probe) or a file fact, and the game's complaints no
                                                finding predicted are listed; every outcome is added to
                                                <reference>/<build>/witness.tsv under --pass (default: the log's folder)
  magician pack <src>... <out/pakNN_dir.vpk> [--only PATH]... [--json]
                                                deterministic single-file VPK from folders laid out at the game's
                                                paths and paks (several: merged; a path two sources hold with
                                                different bytes is refused, exit 1), then lint it (with lint's options);
                                                --only keeps the files it names (a path, or a folder ending in /) and
                                                every file they reference that the sources hold, each listed with
                                                what pulled it in: a smaller mod cut from a bigger one's pak
  magician unpack <vpk> <out_dir> [prefix] [--json]
                                                every file of a pak (or those under prefix) into a new or empty folder,
                                                at its paths: what pack takes back
  magician rules [<rule>...] [--json]           list lint rules and what each means in-game, with each rule's record
                                                on the installed build: Valve's own content it fires on (`corpus`) and
                                                what the game confirmed or contradicted (`witness`); a code or name
                                                (`rules M062`, `rules floating-shell`) shows only that rule
  magician footprint <hero> [--list] [--json]   everything a hero is made of, from the game's own data
  magician heroes [<hero>...] [--json]           the installed build's hero table and resolved model paths
  magician project [--mod mod.toml] [--json]     the project's declared identity, owners and local archives
  magician inspect [--mod mod.toml] [--part NAME] [--over MOD] [--json]
                                                inspect a material path or a mesh of the effective hero
  magician rehearse [--mod mod.toml] [--part NAME] [--over MOD]... --out DIR
                                                render selected parts on stock or with each supplied mod overlay
  magician grade <pak>... [--hero <hero> | --mod <mod.toml>] [--target BUILD] [--light | --findings FILE] [--allow FILE]...
                [--sources DIR]... [--addon-root DIR]... [--scene-root DIR]... [--gate] [--json] [--record-out FILE] [--baseline FILE]
                [--users FILE]                  grade a hero mod (every pak it ships, together; the lower pak number wins
                                                a shared path): what kind of mod it is and which of the hero's look,
                                                effects and sound it makes its own, broken (lint errors), fair play
                                                (ranked-safe, freeform, fair play not checked), freshness (stale(N): the
                                                builds a proof holds these paks on), rights and the release gate, as a
                                                label (`Echo (look, some effects) · stale(6864)`) and, with --json, the
                                                record (magician.grade/3; --record-out writes it to a file too);
                                                lints deep unless --light (against --baseline, with the --users index,
                                                as lint does), or judges --findings, a lint run lint wrote down (what
                                                release does); UI scene map VPKs count when carried beside a pak or
                                                under a --scene-root; exit 0 whatever the grade, or 1 with --gate when
                                                the release gate has a blocker
  magician rubric [--json]                      the grading criteria, their groups, weights per archetype, the lines that
                                                name a group, and the fair-play classes of the policy in force
  magician policy [--policy FILE] [--json]
                                                every judgement value in force (fair-play limits, allowance limits,
                                                gate, weights, group lines, identity, coverage), where each came from, and
                                                the fingerprint a grade records
  magician install <pakNN_dir.vpk>... [--as pakNN_dir.vpk] [--mod NAME] [--project mod.toml] [--force] [--holder NAME] [--ignore-game]
                                                lint (with lint's options), back up gameinfo.gi, add the addons search
                                                path (idempotent), copy the VPK into game/citadel/addons (ledger-tracked,
                                                with the mod it is for); refuses to replace another mod's pak of the same
                                                name (--as installs under another slot, --force replaces); refuses while
                                                deadlock.exe runs unless the caller holds the game lock (--holder NAME
                                                or MAGICIAN_GAME_HOLDER); --ignore-game overrides
  magician install <.../maps/ui/hero_prefabs/<hero>.vpk>
                                                a UI scene map goes to addons/maps/ui/hero_prefabs/ (same ledger and
                                                backup); nothing else under maps/ installs
  magician install --status [--json]            show the search path, backups, what we installed, and the paths two
                                                installed paks share with the one the game reads them from (the
                                                lowest number); --json as one document (magician.install-status/1:
                                                the build, whether the addons search path is there, the backup, each
                                                pak's name, crc, owner and state, shared_paths, unread_paks), for
                                                tools that read the ledger
  magician uninstall <pakNN_dir.vpk> [--force] [--holder NAME] [--ignore-game]
                                                remove a VPK we installed (never touches files we didn't, nor one whose
                                                bytes changed since, unless --force; a pak another tool renamed is
                                                followed by its crc)
  magician uninstall --all | --mod NAME [--force] [--holder NAME] [--ignore-game]
                                                roll back every install in the ledger, or one mod's; refused while
                                                deadlock.exe runs as install is (the game lock's holder, --ignore-game)
  magician scene make <scene.vpk> --out DIR [--mod NAME]   split a built hero-page scene into a patch: only our files, plus the
                                                crcs of the Valve files it keeps (nothing of Valve's is written)
  magician scene check|compose|install <patch> [--out FILE] [--mod NAME] [--force] [--holder NAME] [--ignore-game]
                [--json]                        (check)
                                                build the full scene from a patch and the player's own stock map (refuses
                                                when Valve's files differ from the patch's crcs); install adds the seat
                                                flags and, like install, is refused while deadlock.exe runs unless the
                                                caller holds the game lock; --game DIR, DEADLOCK_GAME or Steam's library
                                                list find the game
  magician build <addon> <out/pakNN_dir.vpk> [--csdk DIR] [--bin DIR] [--no-compile] [--force-compile] [--no-wait] [--lock-timeout SECS] [--timings]
                [--json]
                                                one build per addon at a time (lock file in the addon's game output
                                                folder): a second one waits, or fails at once with --no-wait
                                                compiler: --bin, else the addon's .magician-compiler (a bin folder
                                                name), else win64_nm when a clip uses CNmClipDocEvent_TaggedSound
                                                compile only the addon's real sources (PSDs through a temporary image
                                                list), package outputs that map to a live source (no build-only or
                                                stale outputs), lint (with lint's options; the addon's magician.allow
                                                unless --allow names one); path prefixes listed in the addon's
                                                magician.exclude are left out of the pak; --json prints it as one
                                                document (magician.build/1): the compiler and why, what compiled and
                                                what failed with its lines, what was left out, and the lint run
  magician release <addon> --hero <hero> [--with <addon>]... [--out FILE] [--scene-root DIR]... [--mod <mod.toml>]
                [--no-compile] [--force-compile] [--no-wait] [--lock-timeout SECS] [--baseline FILE] [--timings] [--json]
                                                one VPK from every department, lint (allow file), grade, and a
                                                release-report.txt beside it (with the grade record, grade.json), which
                                                also says what the pak no longer has that the one it replaces does (the
                                                mod's own in the game, else the one at --out); with
                                                sign = true under [mark] in the mod.toml it signs each addon's colour
                                                sources before compiling them, naming every file it writes, and is
                                                refused when MAGICIAN_MARK_SECRET is not set (sign = \"public\": the public
                                                mark alone, no secret needed); the binding of each model it packed goes
                                                in the magician.signed beside the pak, for verify; --json
                                                prints the release as one document (magician.release/1); each addon
                                                compiles and waits for its build lock as in build (its compiler from
                                                its own .magician-compiler), and the lint and the grade judge against
                                                --baseline when one is given
  magician sign <addon|dir> [--key NAME] [--mod NAME] [--date YYYY-MM-DD] [--profile stealth|fortress] [--legacy-v1] [--dry-run] [--force] [--json]
                                                put the maker's mark into the addon's colour sources under the author's
                                                key (--key, else the mod.toml's [mark] key, else its [mod] author, else
                                                the key the addon was signed with before; no key, no mark), the mod
                                                being --mod, else the mod.toml's slug, else the folder; with
                                                MAGICIAN_MARK_SECRET set, a second mark keyed by it goes on top (Mark
                                                v2; --legacy-v1 makes it the older kind); idempotent; writes the
                                                magician.signed manifest beside them
  magician verify <vpk> [--key NAME] [--prefix P] [--sample N] [--summary] [--against <unsigned.vpk>] [--mod NAME]... [--forensic] [--json]
                                                detect the mark in every compiled texture: z, p, payload, pooled p (the
                                                key as for sign, from the mod.toml beside the pak or of this folder;
                                                with MAGICIAN_MARK_SECRET set it reads the keyed mark too, and
                                                --forensic looks for it in a cropped, turned or warped copy)
  magician drift <mod.vpk>... --from <build> [--to <build>] [--json]
                                                what changed under a mod since the build it was proven on (bones and graph
                                                parameters too, when both builds have a rig.tsv); exit 1 broken, 4 re-prove
  magician patchday [--from <build>] [--capture] [--verify-engine] [--mod <mod.toml>]... [--json]
                                                the patch-day check: baseline for the installed build (--capture writes
                                                it), install state, every installed pak's drift grouped by mod and
                                                compared from the last build a proof holds its installed bytes on
                                                (proofs.tsv; owners it installs under other names in [mod] owners =
                                                [...]), `proven on N of M`, and per era whether the engine changed too
                                                (`data only` / `engine too`, from engine.tsv) and which classes and
                                                fields the game gained and lost (classes.tsv). --verify-engine measures
                                                the installed engine against the build's sidecar: a hotfix within the
                                                build re-proves every installed mod. Exit 1 broken, 4 re-prove, 0 clear.
                                                The mods: each --mod, else every mod under MAGICIAN_MODS (or
                                                `mods =`), else the nearest folder, from the working one upward, with
                                                mod.toml files one or two levels below it
  magician prove <mod.toml> [--evidence DIR] [--hold] [--build <build>] [--date YYYY-MM-DD] [--pak FILE]... [--json]
                                                after the in-game pass was looked at: record a proof of the mod's bytes in
                                                proofs.tsv beside the mod.toml (the build, the date, every file the install
                                                ledger holds for its owners with crc and sha256, or the files --pak names,
                                                and the pass folder with its index.md's sha256), and the build in
                                                [proven] builds; refused when nothing is installed for it or what is
                                                installed is not what the ledger installed. A session keeps what its pass
                                                filmed in the pass folder (--hold, which records no proof), and a proof
                                                with that folder as its evidence is of those files, installed or not.
                                                Proven anywhere means a proof holds the bytes judged: a rebuilt pak is
                                                unproven, and a build [proven] lists without one counts for nothing (said
                                                as \"claimed for other bytes or never recorded\")
  magician paths [--mod mod.toml] [--json]      where the game, reference folder, CSDK, Source 2 Viewer CLI, game lock,
                                                cache and config file resolved to, and why (tab-separated); for the mod
                                                (--mod, or the one of this folder) its hero, paks, addon, allowance files
                                                and scene patches, each with where it was found
  magician csdk [--json]                        which CSDK this is (12 on CS2's tools, 13 on Dota 2's), read from its own
                                                files: the evidence for the version, every binary set and which hold a
                                                resourcecompiler (with its date), the game build its files came from
                                                beside the installed one, its ModelDoc features, and each known gap with
                                                what it breaks and whether build works round it (magician.csdk/1)
  magician material inspect <material> [--json]
                                                a material as data: its shader, features, parameters, dynamic
                                                expressions, and each texture slot with its size, format and mips and
                                                what each channel holds (a source: each input and the slot and channel
                                                it compiles to), the images it was compiled from, and the names no Valve
                                                material of its shader sets (M150). A material is a file (x.vmat,
                                                x.vmat_c), <pak.vpk>:<path>, or valve:<path> (the installed game's)
  magician material diff <a> [<b> | --against valve] [--mode authored|layout|pixels] [--verbose] [--json]
                                                compare source values, compiled slots, or decoded texture mips;
                                                exit 0 when nothing differs, 1 when something does
  magician material export <material> [--out FILE] [--images DIR]
                                                a portable preset of the setup (shader, features, parameters, inputs
                                                with the slot and channel each fills, dynamic expressions, a .vtex input
                                                and an image's settings .txt), its paths written against the material's
                                                own ({base}_color.png); from a compiled file the inputs are guessed from
                                                the images it was compiled from, and say so. --images also writes each
                                                input image as a .png into DIR, cut back out of the compiled textures
                                                (mip 0; a source's own images are copied), under the game path the preset
                                                asks for; DIR is a mod's source/reference (git-ignored) or a new or
                                                empty folder outside a mod, and nothing there is written over (exit 3)
  magician material apply <preset> --to <.../materials/.../new.vmat> [--images DIR] [--force]
                                                write the preset's setup as a new .vmat, its paths rewritten for the new
                                                material, and name each image it still needs; --images puts the ones
                                                `export --images` wrote into DIR at their new names, listed in a
                                                .gitignore beside them since they may be Valve's; never over a file
                                                without --force (exit 3)
  magician material verify <addon | content folder> [--pak FILE] [--verbose] [--json]
                                                hold every compiled material of an addon (its CSDK game folder, or
                                                --pak) to its source: shader, features, parameters, dynamic expressions
                                                (and what `magician expr` finds wrong in one), each input in its slot,
                                                and the pixels of every packed channel against the source image's; exit
                                                1 when one does not hold
  magician sight <question.json | -> [--pictures DIR] [--passes DIR]
                [--matte OUT_dir.vpk]
                                                what the cameras of a take will see, worked out from the map's own
                                                geometry, the posed heroes and where they stood, and where to stand
                                                instead: JSON in, JSON out (docs/reference/camera.md). `magician camera`
                                                asks it for you. --pictures also draws each shot's telling moment;
                                                --passes writes each moment's object-ID and depth pass (320x180);
                                                --matte writes a copy of the first pak that paints what the first shot
                                                is of one flat colour and the rest of the hero another, to film the
                                                same take with
  magician headless run ['<console command>'...] [--script FILE] [--pak FILE]... [--map NAME] [--set '<cvar> <value>']...
                        [--limit SECONDS] [--realtime] [--stay] [--seats N] [--out DIR] [--json]
                                                Deadlock's own server with no window, from a private folder made for the
                                                run and removed after it: hard links to the game's paks and programs, its
                                                own copies of everything else, the --pak mods and no others. It is
                                                insecure, offline (loopback only) and apart from the player's Steam, and
                                                takes neither the game nor its seat. Once the map is up (default
                                                new_player_basics; --set sets a cvar before it) it is given the
                                                commands of --script, then the ones named here, and ends. A line may
                                                also be `@wait`, `@at`, `@until`, `@watch`, `@take`, `@mark`, `@step`,
                                                `@ray`, `@scan`, `@entities` or `@fields` (docs/reference/headless.md): it is
                                                carried out between two ticks, and what is watched is recorded tick by
                                                tick. It runs as fast as it can compute; --realtime keeps the wall
                                                clock's pace. Its console and ticks go to --out (default
                                                <headless>/runs/<time>, the last 10 kept). At most --seats at once (3),
                                                each on its own port; --limit ends one that hangs (600); --stay leaves
                                                it up, as `up` does. Exit 1 when the server died or its script failed, 3
                                                when no seat is free or Steam is updating the game (one that is running
                                                then ends itself). On Linux it needs Wine. What a server can't show:
                                                materials, colours, particles, sound and flicker; a run says nothing
                                                about how a mod looks
  magician headless check [<mod folder | mod.toml | pak>...] [--hero NAME] [--pak FILE]... [--map NAME] [--seats N]
                          [--limit SECONDS] [--out DIR] [--fresh] [--json]
                                                what a mod changes for the game's own server: the same scene with the
                                                mod and without, both at once, where the hero shoots, reloads, swings,
                                                jumps and uses each ability. Does it load, do the hero's model and
                                                animation graph resolve, what does the console complain of that it
                                                doesn't without the mod, and does every action fall on the ticks it did.
                                                Exit 1 when something differs, 4 when nothing does but the hitboxes could
                                                not be judged, never on how it looks: a server can't see
  magician headless up [the options of run]     the same server, left running on its own: up when this returns, gone after
                                                `down` or --limit; `send <seat> '<command>'... [--script FILE]` types into its
                                                console, `status [--json]` lists what is running, `down [<seat> | --all]`
                                                ends it and removes its folder. Every one of them clears what a killed
                                                run left
  magician update --check [--source LOCATION] [--json]
                                                is there a newer Magician? Reads the release's VERSION from the update
                                                source and compares it with this build (version, then commit): current,
                                                behind (an update is available), ahead (this build is newer than the
                                                latest release), or unknown (the source could not be read, said as
                                                \"could not check\"). Also says whether updating would change judgement:
                                                the grading rubric, the built-in policy and the lint rule set, so grades
                                                and lint are re-run. Changes nothing; exit 0 current or ahead, 5 an update
                                                is available, 3 could not check. This, `update` and `doctor --updates`
                                                are the only commands that touch the network, each step bounded to 10 s,
                                                besides `publish`, whose whole job is an upload
  magician update [--dry-run] [--source LOCATION] [--json]
                                                apply it, only when asked. A release install (the folder its archive
                                                unpacks to): fetch the archive and SHA256SUMS, check its SHA-256, unpack
                                                beside the toolkit, swap the files in keeping the previous ones, roll
                                                everything back if a step fails. A git checkout: refuse with local
                                                changes, no upstream or no fast-forward, else fast-forward and rebuild
                                                it with cargo (release profile), putting the program and the tree back
                                                if the build fails. Refused while a game session holds the seat. Exit 0
                                                updated or already current, 3 refused or could not fetch (nothing
                                                changed), 1 failed after the swap began and was rolled back; --dry-run
                                                says what it would do
  magician update --describe [--json]           this build's own VERSION (what a release says about itself); no network
                                                --source LOCATION (or MAGICIAN_UPDATE_SOURCE, or `update_source =`; for
                                                doctor's update check too) is where a release is: a folder, local or on
                                                the network, or an https URL, holding magician-<platform>.zip|.tar.gz,
                                                SHA256SUMS and VERSION; default is the latest release of this build's
                                                repository
  magician expr '<expression>' | --vmat <material> [--attr name=lo:hi]... [--cap PARAM=max]... [--json]
                                                prove a material expression's output range, cost and safety, or every
                                                one a material has. A material is a file (x.vmat, x.vmat_c),
                                                <pak.vpk>:<path>, or valve:<path>: a compiled expression is read back
                                                as text (magician.expr/1)";

/// The usage text from the exit codes on, after the section on the shared options (`SHARED`).
const USAGE_TAIL: &str = "\
Exit codes: 0 clean, nothing to do; 1 broken, a contract or rule failed and someone must act (lint errors, a mesh
FAIL, drift or patchday BROKEN, a scene patch that no longer fits the game, an expression that fails its proof, a
release whose lint failed, `grade --gate` with a blocker); 2 usage error (bad arguments, a missing file, a tool that is
not there); 3 refused on purpose, nothing changed (lint errors at install, a game seat or build lock someone else
holds, a slot another mod owns, an update that could not be fetched or verified, a publish the release gate blocks);
4 re-prove: it loads, but must be proven in game on this build (check, drift, patchday), a reprove pass has warnings
to read, or part of it couldn't be judged (headless check, camera compare); 5 an update is available (`update --check`,
and nothing else).
`magician help --json` (or `help <command> --json`) is every command as data: its usage, purpose, options and exit
codes.
The reason for 1, 2 and 3 follows `magician:` on stderr; with --json, a command that stops on one prints it as the one
document on stdout too (schema magician.error/1). `--help` (or -h) after any command prints its usage and
exits 0 without doing anything; `--version` prints the toolchain version.

Locations: the game is --game, DEADLOCK_GAME, `game =` in the config file, else found through Steam; the reference
folder (baselines, indexes, work/) is --reference, MAGICIAN_REFERENCE, `reference =`, else magician/reference in
the platform's data folder (%LOCALAPPDATA% on Windows, ~/.local/share on Linux); the CSDK is --csdk, MAGICIAN_CSDK
or `csdk =` (its compiler is a Windows program; elsewhere Wine runs it: MAGICIAN_WINE or `wine =`); the Source 2 Viewer CLI is --vrf,
MAGICIAN_VRF, `vrf =`, else Source2Viewer-CLI on PATH; the headless servers' folder is MAGICIAN_HEADLESS,
`headless =`, else work/headless in the reference folder (it must be on the game's own drive); the update source is --source, MAGICIAN_UPDATE_SOURCE,
`update_source =`, else the latest release of this build's repository. `magician paths` prints what each resolved to
and where the config file is.";

use cli::{Shared, Takers};

/// The commands that read the game folder (the game itself, its build, its ledger or its hero table).
const GAME_TAKERS: &[&str] = &[
    "doctor", "new", "init", "check", "baseline", "index", "corpus", "specimens", "witness", "refs", "scan", "diff", "mesh", "cloth", "changes", "lint", "pack", "footprint", "grade", "install", "uninstall", "scene", "build", "release",
    "drift", "patchday", "prove", "paths", "csdk", "material", "heroes", "inspect", "rehearse", "headless", "sight",
];

/// The options several commands take, declared once: the usage text's section on them and every command's help are
/// written from this, and the option check reads it. A command named here takes the option; no other does.
const SHARED: &[Shared] = &[
    Shared { name: "--reference", value: "DIR", takers: Takers::Every, what: "use another reference folder for baselines, rig sidecars and indexes (or MAGICIAN_REFERENCE)" },
    Shared { name: "--no-cache", value: "", takers: Takers::Every, what: "run without the findings cache (or MAGICIAN_NO_CACHE=1); the results are the same either way" },
    Shared {
        name: "--policy",
        value: "FILE",
        takers: Takers::Only(&["doctor", "check", "mesh", "lint", "pack", "grade", "rubric", "policy", "install", "build", "release", "paths"]),
        what: "judge by a policy file instead of the built-in lines (or MAGICIAN_POLICY, or `policy =`); an unknown key or an out-of-range value is a usage error naming it",
    },
    Shared { name: "--game", value: "DIR", takers: Takers::Only(GAME_TAKERS), what: "Deadlock's game folder (Locations, below)" },
    Shared { name: "--csdk", value: "DIR", takers: Takers::Only(&["doctor", "new", "check", "lint", "grade", "build", "release", "sign", "paths", "csdk", "material"]), what: "Valve's CSDK, for its addons and its compiler (Locations, below)" },
    Shared { name: "--vrf", value: "FILE", takers: Takers::Only(&["doctor", "check", "index", "footprint", "grade", "patchday", "paths", "rehearse"]), what: "the Source 2 Viewer CLI (Locations, below)" },
    Shared { name: "--source", value: "LOCATION", takers: Takers::Only(&["doctor", "update", "paths"]), what: "where a release is, for the update check (`magician help update`; Locations, below)" },
];

/// Commands that run another command's work with their own arguments, and so take its options too: pack, build and
/// install lint the pak they made or were given.
const INHERITS: &[(&str, &str)] = &[("pack", "lint"), ("install", "lint"), ("build", "lint"), ("witness", "lint")];

/// The whole usage text, with the section on the shared options written from `SHARED`.
static USAGE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("{USAGE_HEAD}\n\n{}\n{USAGE_TAIL}", cli::shared_section(SHARED)));

/// The command line's declaration, as the option check and `magician help` read it.
fn spec() -> cli::Spec<'static> {
    cli::Spec { usage: USAGE.as_str(), shared: SHARED, inherits: INHERITS, passthrough: frontdoor::VERB_NAMES }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    // A copy of this program in a headless seat is that seat's server (headlesscmd.rs), and nothing else.
    if let [first, config] = raw.as_slice() {
        if first == "--headless-host" {
            return headlesscmd::host(config);
        }
    }
    // The front door: `session`, `reprove`, `camera`, `bundle`, `source` and `publish` hand everything after the verb to the toolkit's Python tool
    // (frontdoor.rs), `--help` and `--json` included: those are the tool's own.
    if let Some(verb) = raw.first().filter(|v| frontdoor::script_of(v).is_some()) {
        return match frontdoor::run(verb, &raw[1..]) {
            Ok(c) => c,
            Err(e) => stop(&e, verb, false),
        };
    }
    let mut args: Vec<String> = cli::command_first(&raw, SHARED);
    // `--help` and `--version` answer and stop: nothing else runs, whatever the rest of the line says.
    if cli::wants_help(&args) {
        let cmd = args.iter().find(|a| !a.starts_with('-') && *a != "help").map(String::as_str);
        if args.iter().any(|a| a == "--json") {
            TEXT.store(false, Ordering::Relaxed);
            return match help::document(&spec(), cmd, SWITCHES) {
                Ok(doc) => {
                    outln!("{doc}");
                    ExitCode::SUCCESS
                }
                Err(e) => stop(&Stop::Usage(e), "help", true),
            };
        }
        out!("{}{}", spec().help(cmd), cmd.map(help::in_short).unwrap_or_default());
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version") {
        outln!("{}", cli::version());
        return ExitCode::SUCCESS;
    }
    let wants_json = args.iter().any(|a| a == "--json");
    let command = args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_default();
    if let Err(e) = cli::check_options(&args, &spec()).and_then(|()| cli::check_values(&args, SWITCHES, &USAGE)).and_then(|()| check_count(&args)) {
        return stop(&Stop::Usage(e), &command, wants_json);
    }
    if args.iter().any(|a| a == "--json") {
        TEXT.store(false, Ordering::Relaxed);
    }
    // `--no-cache` is a switch on every command; taken out here so it can't swallow a positional argument.
    let no_cache = args.iter().any(|a| a == "--no-cache");
    args.retain(|a| a != "--no-cache" && a != "--json");
    configure_cache(no_cache);
    // `--reference DIR` points every command at another reference folder (baselines, rig sidecars, indexes).
    if let Some(i) = args.iter().position(|a| a == "--reference") {
        if let Some(d) = args.get(i + 1).cloned() {
            std::env::set_var("MAGICIAN_REFERENCE", d);
            args.drain(i..=i + 1);
        }
    }
    if args.is_empty() {
        // No command: a screen that says where things stand and what to run next; the reference is `magician help`.
        // Still exit 2, so a script whose command came out empty does not read as one that ran.
        if wants_json {
            return stop(&Stop::Usage("no command (`magician help --json` lists them)".into()), "", true);
        }
        errln!("{}", orientation());
        return ExitCode::from(cli::USAGE);
    }
    // A verb with nothing after it, run inside a mod's folder, is completed from the mod (modctx.rs).
    let runs = match modctx::fill(&args) {
        Ok(r) => r,
        Err(e) => return stop(&e, &command, wants_json),
    };
    // A mod with several paks makes `ls` several runs, and `--json` promises one document.
    if wants_json && command == "ls" && runs.len() > 1 {
        let paks: Vec<String> = runs.iter().filter_map(|r| r.get(1).cloned()).collect();
        let prefix = positional(&args[1..]).first().map(|s| s.to_string()).unwrap_or_default();
        return match ls_json(&paks, &prefix) {
            Ok(c) => c,
            Err(e) => stop(&e, &command, true),
        };
    }
    let mut code = ExitCode::SUCCESS;
    for run in &runs {
        match dispatch(run) {
            Ok(c) => code = worst(code, c),
            Err(e) => return stop(&e, &command, wants_json),
        }
    }
    code
}

fn dispatch(args: &[String]) -> R {
    match args.first().map(String::as_str) {
        Some("baseline") => cmd_baseline(&args[1..]),
        Some("ls") => cmd_ls(&args[1..]),
        Some("diff") => diffcmd::cmd_diff(&args[1..]),
        Some("refs") => cmd_refs(&args[1..]),
        Some("dump") => cmd_dump(&args[1..]),
        Some("kv") => cmd_kv(&args[1..]),
        Some("index") => cmd_index(&args[1..]),
        Some("corpus") => cmd_corpus(&args[1..]),
        Some("specimens") => specimenscmd::cmd_specimens(&args[1..]),
        Some("witness") => cmd_witness(&args[1..]),
        Some("textures") => cmd_textures(&args[1..]),
        Some("mesh") => cmd_mesh(&args[1..]),
        Some("cloth") => compare_game(&args[1..]).and_then(|g| clothcmd::cmd_cloth(&args[1..], &g)).map_err(Stop::from),
        Some("lint") => cmd_lint(&args[1..]),
        Some("cache") => cmd_cache(&args[1..]),
        Some("pack") => cmd_pack(&args[1..]),
        Some("unpack") => cmd_unpack(&args[1..]),
        Some("rules") => cmd_rules(&args[1..]),
        Some("scan") => cmd_scan(&args[1..]),
        Some("footprint") => cmd_footprint(&args[1..]),
        Some("heroes") => cmd_heroes(&args[1..]),
        Some("project") => modctx::cmd_project(&args[1..]),
        Some("inspect") => rehearse::inspect(&args[1..]),
        Some("rehearse") => rehearse::rehearse(&args[1..]),
        Some("grade") => cmd_grade(&args[1..]),
        Some("rubric") => cmd_rubric(&args[1..]),
        Some("policy") => cmd_policy(&args[1..]),
        Some("expr") => exprcmd::run(&args[1..]),
        Some("build") => cmd_build(&args[1..]),
        Some("release") => cmd_release(&args[1..]),
        Some("drift") => cmd_drift(&args[1..]),
        Some("patchday") => patchcmd::cmd_patchday(&args[1..]),
        Some("prove") => patchcmd::cmd_prove(&args[1..]),
        Some("install") => cmd_install(&args[1..]),
        Some("uninstall") => cmd_uninstall(&args[1..]),
        Some("headless") => headlesscmd::cmd_headless(&args[1..]),
        Some("scene") => scene::cmd_scene(&args[1..]),
        Some("sight") => sightcmd::cmd_sight(&args[1..]),
        Some("sign") => markcmd::cmd_sign(&args[1..]).map_err(Stop::from),
        Some("paths") => cmd_paths(&args[1..]),
        Some("csdk") => csdk::cmd_csdk(&args[1..]),
        Some("material") => materialcmd::cmd_material(&args[1..]),
        Some("changes") => changescmd::cmd_changes(&args[1..]),
        Some("init") => initcmd::cmd_init(&args[1..]),
        Some("new") => newcmd::cmd_new(&args[1..]),
        Some("doctor") => doctor::cmd_doctor(&args[1..]),
        Some("check") => checkcmd::cmd_check(&args[1..]),
        Some("update") => update::cmd_update(&args[1..]),
        Some("verify") => markcmd::cmd_verify(&args[1..]).map_err(Stop::from),
        Some(other) => Err(Stop::Usage(format!("unknown command {other:?}{}; `magician help` lists them", cli::did_you_mean(other, COMMANDS, |c| format!("`magician {c}`"))))),
        None => Err(Stop::Usage("no command".into())),
    }
}

/// What `magician` alone prints: this machine's game and build, the mod of this folder, and the few commands to run
/// next. Quick (it opens no pak): the reference is `magician help`.
fn orientation() -> String {
    let mut o = format!("{}\n\n", USAGE.lines().next().unwrap_or(""));
    match paths::game(None) {
        Ok(g) => {
            let build = game_build(&g.path).unwrap_or_else(|_| "?".into());
            let base = if default_baseline_path(&build).is_file() { "its baseline is on record" } else { "no baseline for it yet" };
            o += &format!("  game  Deadlock build {build}, {} ({}); {base}\n", g.path.display(), g.source);
        }
        Err(_) => o += "  game  not found: `magician doctor` says how to point Magician at it\n",
    }
    let (ctx, slip) = match modctx::ModCtx::discover() {
        Ok(ctx) => (ctx, None),
        Err(why) => (None, Some(why)),
    };
    let game = paths::game(None).ok().map(|g| g.path);
    let no_pak = ctx.as_ref().is_some_and(|m| m.paks(game.as_deref()).is_ok_and(|p| p.is_empty()));
    match &ctx {
        Some(m) if no_pak => o += &format!("  mod   {}, {} ({}); no pak yet\n", m.label(), m.toml.display(), m.found),
        Some(m) => o += &format!("  mod   {}, {} ({})\n", m.label(), m.toml.display(), m.found),
        None if slip.is_some() => o += &format!("  mod   {}\n", slip.as_deref().unwrap_or_default()),
        None => o += "  mod   none here (no mod.toml in this folder or above it)\n",
    }
    o += "\nNext:\n";
    o += "  magician doctor              is this machine ready? one line per part, each with its fix\n";
    if no_pak {
        o += "  magician release --out pak10_dir.vpk\n                               build its first pak from its addon (needs the CSDK; README.md says how to link it)\n";
        o += "  magician check               then this mod on the installed build: lint, grade, drift, scenes; one verdict\n";
        o += "  magician install             then put its pak in the game (lints first; never under a running game)\n";
    } else if ctx.is_some() {
        o += "  magician check               this mod on the installed build: lint, grade, drift, scenes; one verdict\n";
        o += "  magician install             put its pak in the game (lints first; never under a running game)\n";
    } else {
        o += "  magician new <hero>          start a skin from nothing: a mod folder for that hero\n";
        o += "  magician init <pak>          describe a mod in a mod.toml, then run magician from its folder\n";
        o += "  magician check <mod folder>  a mod on the installed build: lint, grade, drift, scenes; one verdict\n";
    }
    o += "  magician patchday --capture  after a game update: what it changed under every installed mod\n";
    o += "\n`magician help` lists every command and option; `magician help <command>` shows one.";
    o
}

/// The exit code of several runs of one command (a mod with several paks): broken over re-prove over clean.
fn worst(a: ExitCode, b: ExitCode) -> ExitCode {
    for c in [cli::BROKEN, cli::REPROVE] {
        if a == ExitCode::from(c) || b == ExitCode::from(c) {
            return ExitCode::from(c);
        }
    }
    if a == ExitCode::SUCCESS { b } else { a }
}


/// End the run on a `Stop`: its reason on stderr after `magician:`, and with `--json` the same as the one document on
/// stdout, so a script reading JSON always gets a document (`magician.error/1`), whatever went wrong.
fn stop(e: &Stop, command: &str, json: bool) -> ExitCode {
    errln!("magician: {e}");
    if json {
        let kind = match e {
            Stop::Usage(_) => "usage",
            Stop::Broken(_) => "broken",
            Stop::Refused(_) => "refused",
        };
        outln!("{}", jsonout::Obj::new().str("schema", "magician.error/1").str("command", command).int("exit", e.code() as i64).str("kind", kind).str("error", e.text()).build());
    }
    ExitCode::from(e.code())
}

use cli::Stop;

type R = Result<ExitCode, Stop>;

/// Where derived results are kept between runs (`paths::cache`). `--no-cache` or `MAGICIAN_NO_CACHE=1` turns it off for
/// the run (results are identical either way).
fn cache_dir() -> Option<PathBuf> {
    paths::cache().map(|f| f.path)
}

fn configure_cache(off: bool) {
    let off = off || std::env::var_os("MAGICIAN_NO_CACHE").is_some_and(|v| !v.is_empty() && v != "0");
    if off {
        // for the Magicians this one starts too (`release` runs `lint` and `grade`, `judge` one of itself a submission)
        std::env::set_var("MAGICIAN_NO_CACHE", "1");
    }
    lint::cache::set_dir(if off { None } else { cache_dir() });
}

/// `magician cache [stats|clear]`: the findings cache (see docs/TDD.md, Determinism and speed).
fn cmd_cache(args: &[String]) -> R {
    match args.first().map(String::as_str).unwrap_or("stats") {
        "clear" => {
            let n = lint::cache::clear();
            say!("cache cleared: {n} entr{}", if n == 1 { "y" } else { "ies" });
        }
        "stats" => {
            let (n, b) = lint::cache::usage();
            match lint::cache::dir() {
                Some(d) => say!("cache {}: {n} entr{}, {:.1} KB (code {})", d.display(), if n == 1 { "y" } else { "ies" }, b as f64 / 1024.0, lint::cache::CODE),
                None => say!("cache off"),
            }
        }
        other => return Err(format!("cache [stats|clear], not '{other}'").into()),
    }
    Ok(ExitCode::SUCCESS)
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}
/// Every command `main` dispatches, for "did you mean" on a typo.
const COMMANDS: &[&str] = &[
    "baseline", "ls", "diff", "refs", "dump", "kv", "index", "corpus", "specimens", "witness", "textures", "mesh", "cloth", "changes", "lint", "cache", "pack", "unpack", "rules", "scan", "footprint", "grade", "rubric",
    "policy", "expr", "build", "release", "drift", "patchday", "prove", "install", "uninstall", "scene", "sign", "paths", "project", "heroes", "inspect", "rehearse", "headless", "sight", "csdk", "material", "verify", "init", "new", "doctor", "check", "update", "help", "session", "reprove", "camera", "bundle", "source", "publish",
];

/// Options that take no value. Every other `--option` takes the argument after it, so `positional` skips that one.
const SWITCHES: &[&str] = &[
    "--labels", "--replace", "--deep", "--light", "--gate", "--timings", "--capture", "--verify-engine", "--all", "--force", "--status", "--no-compile", "--force-compile", "--no-wait",
    "--ignore-game", "--dry-run", "--summary", "--list", "--gone", "--shapes", "--no-png", "--verbose", "--check", "--describe", "--updates", "--hitboxes", "--realtime", "--stay", "--fresh", "--legacy-v1", "--forensic", "--hold",
];

/// The arguments that are not options or option values. A switch (`--deep`) takes no value, so `lint --deep x.vpk`
/// keeps `x.vpk`.
pub(crate) fn positional(args: &[String]) -> Vec<&String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a.starts_with("--") {
            skip = !SWITCHES.contains(&a.as_str()) && !cli::ALWAYS_SWITCHES.contains(&a.as_str());
            continue;
        }
        out.push(a);
    }
    out
}

/// How many arguments a command that takes a set number of them takes (its own name and its options aside). The rest
/// take as many as they are given.
const MOST: &[(&str, usize)] = &[
    ("doctor", 0), ("baseline", 0), ("index", 0), ("corpus", 0), ("specimens", 0), ("patchday", 0), ("project", 0), ("inspect", 0), ("rehearse", 0), ("rubric", 0), ("policy", 0), ("paths", 0), ("csdk", 0), ("update", 0),
    ("new", 1), ("check", 1), ("cache", 1), ("footprint", 1), ("uninstall", 1), ("release", 1), ("sign", 1), ("verify", 1), ("prove", 1), ("sight", 1), ("expr", 1),
    ("ls", 2), ("diff", 2), ("refs", 2), ("dump", 2), ("textures", 2), ("scan", 2), ("mesh", 2), ("cloth", 2), ("changes", 2), ("build", 2), ("scene", 2),
    ("kv", 3), ("unpack", 3), ("material", 3),
];

/// Refuse an argument more than the command reads. It was passed over in silence, and `check <mod> <another>` read as
/// a verdict on both.
fn check_count(args: &[String]) -> Result<(), String> {
    let Some((cmd, most)) = args.first().and_then(|c| MOST.iter().find(|(m, _)| m == c)) else { return Ok(()) };
    match positional(&args[1..]).get(*most) {
        None => Ok(()),
        Some(extra) => Err(format!("{} is one argument more than `magician {cmd}` reads ({}); `magician help {cmd}` shows its form", quoted_arg(extra), match most { 0 => "it takes only options".to_string(), 1 => "it takes one".to_string(), n => format!("it takes {n} at most") })),
    }
}

/// The arguments but for one word of `positional`'s: that word where it stands, and not another that reads the same
/// (`material export x.vmat --out export`).
fn without(args: &[String], word: &String) -> Vec<String> {
    args.iter().filter(|a| !std::ptr::eq(*a, word)).cloned().collect()
}

fn game_build(game: &Path) -> Result<String, String> {
    let inf = game.join("citadel").join("steam.inf");
    let text = std::fs::read_to_string(&inf).map_err(|e| format!("{}: {e}", inf.display()))?;
    text.lines()
        .find_map(|l| l.strip_prefix("ClientVersion="))
        .map(|s| s.trim().to_string())
        .ok_or_else(|| format!("no ClientVersion in {}", inf.display()))
}

fn open(p: &Path) -> Result<vpk::Vpk, String> {
    vpk::Vpk::open(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn installed_baseline(game: &Path) -> Result<Baseline, String> {
    let build = game_build(game)?;
    let citadel = open(&game.join("citadel").join("pak01_dir.vpk"))?;
    let core = open(&game.join("core").join("pak01_dir.vpk"))?;
    let nested: Vec<vpk::Vpk> = gamefiles::nested_map_vpks(game).into_iter().filter_map(|p| vpk::Vpk::open(&p).ok()).collect();
    let mut vpks: Vec<&vpk::Vpk> = vec![&citadel, &core];
    vpks.extend(nested.iter());
    Ok(Baseline::from_vpks(&build, &vpks))
}

/// The reference folder (baselines, rig sidecars, users indexes): `--reference DIR` or `MAGICIAN_REFERENCE`, else the
/// default. A drill points it at a scratch copy so nothing real is touched.
fn reference_root() -> PathBuf {
    paths::reference().path
}

/// Deadlock's `game` folder for this command (`--game`, `DEADLOCK_GAME`, the config file, Steam; see paths.rs).
fn game_dir(args: &[String]) -> Result<PathBuf, String> {
    paths::game(flag(args, "--game")).map(|f| f.path)
}

/// The game for `mesh` and `cloth`: required when they compare with Valve's model, optional with `--against none`
/// (an empty path then reads as a game with no files).
fn compare_game(args: &[String]) -> Result<PathBuf, String> {
    match game_dir(args) {
        Err(_) if flag(args, "--against").as_deref() == Some("none") => Ok(PathBuf::new()),
        r => r,
    }
}

/// `magician paths`: where every outside location resolved to, and why (flag, environment, config file, discovery).
/// One line of `magician paths`: a name, the path when there is one, and where it came from (or why there is none).
struct Location {
    name: &'static str,
    path: Option<String>,
    source: String,
}

impl Location {
    fn found(name: &'static str, path: &Path, source: impl Into<String>) -> Location {
        Location { name, path: Some(path.display().to_string()), source: source.into() }
    }
    fn none(name: &'static str, why: impl Into<String>) -> Location {
        Location { name, path: None, source: why.into() }
    }
    fn of(name: &'static str, f: Result<paths::Found, String>) -> Location {
        match f {
            Ok(f) => Location::found(name, &f.path, f.source),
            Err(e) => Location::none(name, format!("not found: {e}")),
        }
    }
    fn line(&self) -> String {
        format!("{}\t{}\t{}", self.name, self.path.as_deref().unwrap_or("-"), self.source)
    }
    fn json(&self) -> String {
        jsonout::Obj::new().str("name", self.name).opt_str("path", self.path.as_deref()).str("source", &self.source).build()
    }
}

/// Every location Magician would use, and the mod of this folder.
fn locations(args: &[String]) -> Vec<Location> {
    let mut v = vec![Location::of("game", paths::game(flag(args, "--game"))), Location::of("reference", Ok(paths::reference())), Location::of("csdk", paths::csdk(flag(args, "--csdk")))];
    match paths::wine() {
        Ok(Some((w, p))) => v.extend([Location::of("wine", Ok(w)), Location::of("wine_prefix", Ok(p))]),
        Ok(None) => {}
        Err(e) => v.push(Location::of("wine", Err(e))),
    }
    // the viewer's default is a name to look up on PATH: say where it is, or that it is not there, as doctor does
    let vrf = paths::vrf(flag(args, "--vrf"));
    v.push(Location::of(
        "vrf",
        if vrf.source == "PATH" {
            paths::on_path(&vrf.path.to_string_lossy()).map(|path| paths::Found { path, source: "PATH".into() }).ok_or_else(|| "no Source2Viewer-CLI on PATH; pass --vrf FILE, set MAGICIAN_VRF, or add `vrf = ...` to the config file (only grade, footprint and index need it)".to_string())
        } else {
            Ok(vrf)
        },
    ));
    v.push(Location::of("game_lock", Ok(paths::game_lock())));
    v.push(Location::of("headless", Ok(paths::headless())));
    v.push(match paths::mods() {
        Some(f) => Location::found("mods", &f.path, f.source),
        None => Location::none("mods", "not set: patchday looks below the working folder and the folders above it"),
    });
    v.push(Location::of("update_source", Ok(paths::update_source(flag(args, "--source")))));
    v.push(Location::of("toolkit", paths::toolkit()));
    v.push(Location::of("python", paths::python().map(|(f, _)| f)));
    v.push(match paths::policy(flag(args, "--policy")) {
        Some(f) => Location::found("policy", &f.path, f.source),
        None => Location::none("policy", "built-in"),
    });
    let from = if std::env::var_os("MAGICIAN_CACHE").is_some() { "MAGICIAN_CACHE" } else { "default" };
    v.push(match cache_dir() {
        Some(d) => Location::found("cache", &d, from),
        None => Location::none("cache", from),
    });
    v.push(match paths::config_file() {
        Some(c) => Location::found("config", &c, if c.is_file() { "present" } else { "absent" }),
        None => Location::none("config", "no location (set MAGICIAN_CONFIG)"),
    });
    v
}

fn cmd_paths(args: &[String]) -> R {
    let rows = locations(args);
    for r in &rows {
        say!("{}", r.line());
    }
    // The mod: --mod, else the one of this folder. Every answer a bare verb would take from it, with its source.
    let ctx = match flag(args, "--mod") {
        Some(m) => Some(modctx::ModCtx::load(Path::new(&m), "--mod")?),
        None => modctx::ModCtx::discover()?,
    };
    let mut mod_json = "null".to_string();
    if let Some(m) = ctx {
        let mut lines = vec![Location::found("mod", &m.toml, m.found.clone())];
        let hero = m.hero();
        lines.push(match &hero {
            Some(h) => Location { name: "hero", path: Some(h.clone()), source: "[mod] hero".into() },
            None => Location::none("hero", "none named ([mod] hero)"),
        });
        let game = paths::game(flag(args, "--game")).ok().map(|f| f.path);
        let paks: Vec<Location> = m.paks(game.as_deref())?.iter().map(|p| Location::found("pak", &p.path, p.source.clone())).collect();
        let csdk = paths::csdk(flag(args, "--csdk")).ok().map(|f| f.path);
        let addon = m.addon(csdk.as_deref()).map(|a| Location::found("addon", &a.path, a.source));
        let (found, looked) = paths::mod_allowances(&m.toml, &m.text, csdk.as_deref());
        let allow: Vec<Location> = found.iter().map(|f| Location::found("allow", &f.path, f.source.clone())).collect();
        let scenes: Vec<Location> = m.scenes().iter().map(|s| Location::found("scene", &s.path, s.source.clone())).collect();
        let list = |v: &[Location]| jsonout::arr(v.iter().map(Location::json));
        mod_json = jsonout::Obj::new()
            .str("toml", &m.toml.display().to_string())
            .str("source", &m.found)
            .opt_str("hero", hero.as_deref())
            .raw("paks", list(&paks))
            .raw("addon", addon.as_ref().map_or("null".into(), Location::json))
            .raw("allow", list(&allow))
            .raw("scenes", list(&scenes))
            .build();
        lines.extend(paks);
        if !lines.iter().any(|l| l.name == "pak") {
            lines.push(Location::none("pak", format!("none ([mod] paks, beside the mod.toml, or installed for {})", m.owners().join(", "))));
        }
        lines.extend(addon);
        if allow.is_empty() {
            lines.push(Location::none("allow", format!("none found (looked in {})", looked.iter().map(|l| l.display().to_string()).collect::<Vec<_>>().join("; "))));
        }
        lines.extend(allow);
        lines.extend(scenes);
        for l in &lines {
            say!("{}", l.line());
        }
    }
    if json_mode() {
        outln!("{}", jsonout::Obj::new().str("schema", "magician.paths/1").raw("locations", jsonout::arr(rows.iter().map(Location::json))).raw("mod", mod_json).build());
    }
    Ok(ExitCode::SUCCESS)
}

fn default_baseline_path(build: &str) -> PathBuf {
    reference_root().join(build).join("baseline.tsv")
}

fn cmd_baseline(args: &[String]) -> R {
    let game = game_dir(args)?;
    let b = installed_baseline(&game)?;
    let out = flag(args, "--out").map(PathBuf::from).unwrap_or_else(|| default_baseline_path(&b.build));
    write_era(&game, &b, &out)?;
    Ok(ExitCode::SUCCESS)
}

/// Write the baseline and, beside it, the rig sidecar (`rig.tsv`: every skeleton's bones, every AnimGraph's control
/// parameters) that lets a later `drift` say what changed in a rig file, not only that its CRC did.
fn write_era(game: &Path, b: &Baseline, out: &Path) -> Result<(), String> {
    for line in capture_era(game, b, out)? {
        say!("{line}");
    }
    Ok(())
}

/// `write_era` without the report: the lines it would print. Each file is written whole (a temporary name, then a
/// rename), so a run that stops halfway never leaves a baseline that reads as a short build.
fn capture_era(game: &Path, b: &Baseline, out: &Path) -> Result<Vec<String>, String> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut text = Vec::new();
    b.write(&mut text).map_err(|e| e.to_string())?;
    install::write_atomic(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut lines = vec![format!("build {} : {} files -> {}", b.build, b.files.len(), out.display())];
    lines.push(capture_rig(game, &b.build, &out.with_file_name("rig.tsv"))?);
    lines.push(capture_engine(game, &b.build, &out.with_file_name("engine.tsv"))?);
    // tables of a shape nobody has met are no reason to have no baseline
    lines.push(capture_classes(game, &b.build, &out.with_file_name("classes.tsv")).unwrap_or_else(|e| format!("classes {} : not captured ({e})", b.build)));
    Ok(lines)
}

/// The engine sidecar (`engine.tsv`): size and sha256 of every executable, library and shader archive the build ships
/// (patchday.rs, `Engine`), and of `gameinfo.gi` as shipped: the citadel one from its stock backup of this build, or
/// as it is when no install has edited it; otherwise recorded as not known, never guessed.
fn measure_engine(game: &Path, build: &str) -> Result<patchday::Engine, String> {
    let mut e = patchday::Engine { build: build.to_string(), ..Default::default() };
    for (rel, abs) in patchday::engine_files(game) {
        let bytes = std::fs::read(&abs).map_err(|err| format!("{}: {err}", abs.display()))?;
        e.files.insert(rel, Some((bytes.len() as u64, grade::sha256::hex(&bytes))));
    }
    let ip = install::Paths { citadel: game.join("citadel") };
    let stock = |p: &Path| std::fs::read(p).ok().map(|b| (b.len() as u64, grade::sha256::hex(&b)));
    let citadel_gi = if ip.backup(build).is_file() {
        stock(&ip.backup(build))
    } else {
        std::fs::read_to_string(ip.gameinfo()).ok().filter(|t| install::add_addons_search_path(t).ok().flatten().is_some()).and_then(|_| stock(&ip.gameinfo()))
    };
    if ip.gameinfo().is_file() {
        e.files.insert("citadel/gameinfo.gi".into(), citadel_gi);
    }
    if let Some(core) = stock(&game.join("core").join("gameinfo.gi")) {
        e.files.insert("core/gameinfo.gi".into(), Some(core));
    }
    Ok(e)
}

fn capture_engine(game: &Path, build: &str, out: &Path) -> Result<String, String> {
    let e = measure_engine(game, build)?;
    let unknown = if e.files.get("citadel/gameinfo.gi").is_some_and(Option::is_none) {
        "; citadel/gameinfo.gi not known as shipped (an install edited it and no stock backup of this build exists)"
    } else {
        ""
    };
    let mut text = Vec::new();
    e.write(&mut text).map_err(|err| err.to_string())?;
    install::write_atomic(out, &text).map_err(|err| format!("{}: {err}", out.display()))?;
    Ok(format!("engine {build} : {} files (executables, libraries, shader archives, gameinfo){unknown} -> {}", e.files.len(), out.display()))
}

/// The class sidecar (`classes.tsv`): every class the game's libraries describe, with its fields (patchday.rs, `Classes`).
fn capture_classes(game: &Path, build: &str, out: &Path) -> Result<String, String> {
    let c = patchday::Classes::capture(build, game)?;
    let mut text = Vec::new();
    c.write(&mut text).map_err(|e| e.to_string())?;
    install::write_atomic(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!("classes {build} : {} classes, {} fields -> {}", c.all.len(), c.all.values().map(|k| k.fields.len()).sum::<usize>(), out.display()))
}

fn write_rig(game: &Path, build: &str, out: &Path) -> Result<(), String> {
    let line = capture_rig(game, build, out)?;
    say!("{line}");
    Ok(())
}

fn capture_rig(game: &Path, build: &str, out: &Path) -> Result<String, String> {
    let citadel = open(&game.join("citadel").join("pak01_dir.vpk"))?;
    let rig = patchday::Rig::capture(build, &citadel);
    let mut text = Vec::new();
    rig.write(&mut text).map_err(|e| e.to_string())?;
    install::write_atomic(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!("rig {build} : {} skeletons, {} anim graphs -> {}", rig.skeletons.len(), rig.graphs.len(), out.display()))
}

/// The first time a command needs the installed build's baseline and the reference folder has none, capture it (and
/// the rig sidecar) there, as `magician baseline` would: it only reads the game, and the next drift or patch day needs
/// it. Only for this machine's own game (found through Steam or named in the config file): a game named by a flag
/// or the environment is often a drill's copy, whose build number must not seed the real reference folder. Says on
/// stderr what it wrote, or why it could not (the command then goes on with the baseline read live).
fn auto_capture(game: &paths::Found, live: &Baseline) {
    if !(game.source == "steam" || game.source.starts_with("config")) {
        return;
    }
    let out = default_baseline_path(&live.build);
    if out.exists() {
        return;
    }
    let hint = progress::start(&format!("first run on build {}: capturing its baseline and rig sidecar", live.build));
    let r = capture_era(&game.path, live, &out);
    drop(hint);
    match r {
        Ok(_) => errln!("magician: note: first run on build {}: captured its baseline and rig sidecar into {} (what `magician baseline` writes)", live.build, out.parent().map(|d| d.display().to_string()).unwrap_or_default()),
        Err(e) => errln!("magician: note: build {} has no baseline in the reference folder and capturing one failed ({e}); this run reads the game instead", live.build),
    }
}

fn cmd_ls(args: &[String]) -> R {
    let p = positional(args);
    let v = open(Path::new(p.first().ok_or("ls <vpk> [prefix]")?))?;
    let prefix = p.get(1).map(|s| s.as_str()).unwrap_or("");
    if json_mode() {
        return ls_json(&[p[0].clone()], prefix);
    }
    let mut n = 0;
    for e in v.entries.iter().filter(|e| e.path.starts_with(prefix)) {
        say!("{}\t{:08x}\t{}", e.path, e.crc, e.size());
        n += 1;
    }
    errln!("{n} files");
    Ok(ExitCode::SUCCESS)
}

/// `ls --json`: the files of one pak, or of each of a mod's paks, in one document.
fn ls_json(paks: &[String], prefix: &str) -> R {
    let mut files = Vec::new();
    for pak in paks {
        let v = open(Path::new(pak))?;
        for e in v.entries.iter().filter(|e| e.path.starts_with(prefix)) {
            files.push(jsonout::Obj::new().str("vpk", pak).str("path", &e.path).str("crc", &format!("{:08x}", e.crc)).int("size", e.size() as i64).build());
        }
    }
    let total = files.len() as i64;
    outln!("{}", jsonout::Obj::new().str("schema", "magician.ls/1").str("prefix", prefix).strs("paks", paks).int("total", total).raw("files", jsonout::arr(files)).build());
    Ok(ExitCode::SUCCESS)
}

/// A path inside a pak as a person may type it: as the pak has it, in lowercase, or as the source the file was
/// compiled from (`models/x.vmdl` for `models/x.vmdl_c`), with `\` for `/`. What the pak has wins; else as typed.
pub(crate) fn pak_path(has: &dyn Fn(&str) -> bool, typed: &str) -> String {
    let clean = typed.replace('\\', "/");
    for p in [clean.clone(), clean.to_ascii_lowercase(), lint::deep::compiled(&clean)] {
        if has(&p) {
            return p;
        }
    }
    clean
}

/// The message for a path a pak does not hold, with how to see what it does hold.
pub(crate) fn not_in(path: &str, vp: &Path) -> String {
    format!("{path} not in {} (`magician ls {}` lists its files)", vp.display(), quoted_arg(&vp.display().to_string()))
}

/// An argument as a shell takes it: in double quotes when it has a space.
pub(crate) fn quoted_arg(a: &str) -> String {
    if a.contains(' ') { format!("\"{a}\"") } else { a.to_string() }
}

/// The pak a command was given and the ones `--with` names, in that order: where a reference may be found.
fn given_paks(first: &Path, args: &[String]) -> Result<Vec<(PathBuf, vpk::Vpk)>, String> {
    let mut all = vec![(first.to_path_buf(), open(first)?)];
    for w in flags(args, "--with") {
        let w = PathBuf::from(w);
        let v = open(&w)?;
        all.push((w, v));
    }
    Ok(all)
}

fn resolver(paks: &[(PathBuf, vpk::Vpk)], game: Option<Baseline>) -> resolve::Resolver {
    resolve::Resolver::new(&paks.iter().map(|(p, v)| (p.as_path(), v)).collect::<Vec<_>>(), game)
}

/// One reference and where it is found, as `refs --json` and `scan --json` both write it.
fn reference_json(path: &str, at: resolve::Where) -> jsonout::Obj {
    let (found, pak) = match at {
        resolve::Where::Pak(name) => ("pak", Some(name)),
        w => (w.label(), None),
    };
    jsonout::Obj::new().str("path", path).bool("resolves", at.found()).str("found", found).opt_str("vpk", pak)
}

fn cmd_refs(args: &[String]) -> R {
    let usage = "refs <vpk> <path> [--with <vpk>]...";
    let p = positional(args);
    let vp = Path::new(p.first().ok_or(usage)?);
    let paks = given_paks(vp, args)?;
    let held = |x: &str| paks.iter().find(|(_, v)| v.find(x).is_some());
    let path = &pak_path(&|x| held(x).is_some(), p.get(1).ok_or(usage)?);
    let (_, v) = held(path).ok_or_else(|| not_in(path, vp))?;
    let e = v.find(path).ok_or_else(|| not_in(path, vp))?;
    let data = v.read(e).map_err(|e| e.to_string())?;
    let r = resource::parse(&data).map_err(|e| e.to_string())?;
    let blocks: Vec<_> = r.blocks.iter().map(|b| b.tag_str()).collect();
    let found = resolver(&paks, resolve::Resolver::game_table(args)?);
    // as lint reads them: a name that is the engine's own (`_...`) is not a file
    let targets = lint::ref_targets(&r);
    if json_mode() {
        let items = jsonout::arr(targets.iter().map(|t| reference_json(t, found.find(t)).build()));
        let unresolved = targets.iter().filter(|t| !found.find(t).found()).count();
        outln!("{}", jsonout::Obj::new().str("schema", "magician.refs/1").str("vpk", &vp.display().to_string()).str("path", path).strs("blocks", &blocks).bool("game_searched", found.has_game()).int("unresolved", unresolved as i64).raw("references", items).build());
        return Ok(ExitCode::SUCCESS);
    }
    say!("{path}\n  blocks: {}\n  references ({}):", blocks.join(" "), targets.len());
    for t in &targets {
        let at = found.find(t);
        let mark = match at {
            resolve::Where::Unknown => "??",
            w if w.found() => "ok",
            _ => "--",
        };
        say!("  {mark} {:<14} {t}", at.label());
    }
    if !found.has_game() {
        say!("  (no game found, so only the pak(s) given were looked in: `magician doctor`)");
    }
    Ok(ExitCode::SUCCESS)
}

/// Print a compiled resource's KV3 or plain-text block, or a texture's header.
fn cmd_dump(args: &[String]) -> R {
    if let Some(t) = flag(args, "--text") {
        // Re-print a KV3 text file (e.g. Source 2 Viewer's decompile) in magician's form, to diff against a decode.
        let src = std::fs::read_to_string(&t).map_err(|e| format!("{t}: {e}"))?;
        let text = resource::kv3::parse_text(&src)?.to_text();
        if json_mode() {
            outln!("{}", jsonout::Obj::new().str("schema", "magician.dump/1").str("file", &t).str("text", &text).build());
        } else {
            out!("{text}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let p = positional(args);
    let vp = Path::new(p.first().ok_or("dump <vpk> <path> [--block TAG]")?);
    let v = open(vp)?;
    let path = &pak_path(&|x| v.find(x).is_some(), p.get(1).ok_or("dump <vpk> <path> [--block TAG]")?);
    let e = v.find(path).ok_or_else(|| not_in(path, vp))?;
    let data = v.read(e).map_err(|e| e.to_string())?;
    if args.iter().any(|a| a == "--hitboxes") {
        let model = mesh::parse(&data).map_err(|e| format!("{path}: {e}"))?;
        let set = if model.hitboxes.iter().any(|h| h.set == "default") { "default" } else {
            model.hitboxes.first().map_or("", |h| h.set.as_str())
        };
        let boxes = model.hitboxes.iter().filter(|h| h.set == set).map(|h| {
            use mesh::model::HitboxKind;
            let kind = match h.kind() { HitboxKind::Box => "box", HitboxKind::Sphere => "sphere", HitboxKind::Capsule => "capsule" };
            let finite = |a: [f32; 3]| jsonout::arr(a.iter().map(|n| if n.is_finite() { n.to_string() } else { "null".into() }));
            jsonout::Obj::new().str("name", &h.name).str("bone", &h.bone).str("kind", kind)
                .raw("min", finite(h.min)).raw("max", finite(h.max))
                .raw("radius", if h.radius.is_finite() { h.radius.to_string() } else { "null".into() }).build()
        });
        outln!("{}", jsonout::Obj::new().str("schema", "magician.hitboxes/1").str("model", path).str("set", set).raw("hitboxes", jsonout::arr(boxes)).build());
        return Ok(ExitCode::SUCCESS);
    }
    let doc = || jsonout::Obj::new().str("schema", "magician.dump/1").str("vpk", &vp.display().to_string()).str("path", path);
    if path.ends_with(".vtex_c") {
        if let Some(t) = resource::texture::info(&data) {
            if json_mode() {
                let texture = jsonout::Obj::new().int("width", t.width.into()).int("height", t.height.into()).int("depth", t.depth.into()).str("format", t.format_name()).int("mips", t.mips.into()).int("flags", t.flags.into()).int("bytes", data.len() as i64).build();
                outln!("{}", doc().raw("texture", texture).build());
                return Ok(ExitCode::SUCCESS);
            }
            say!("{path}: {}x{}x{} {} (format {}, {} mips, flags {:#x}, {} bytes)", t.width, t.height, t.depth, t.format_name(), t.format, t.mips, t.flags, data.len());
            return Ok(ExitCode::SUCCESS);
        }
    }
    if path.ends_with(".vsnd_c") && flag(args, "--block").is_none() {
        return dump_sound(path, &data, doc());
    }
    let tag = flag(args, "--block").unwrap_or("DATA".into());
    let tag: [u8; 4] = tag.as_bytes().try_into().map_err(|_| "--block takes a 4-letter tag")?;
    let block = String::from_utf8_lossy(&tag).into_owned();
    let print = |text: &str| {
        if json_mode() {
            outln!("{}", doc().str("block", &block).str("text", text).build());
        } else {
            out!("{text}");
        }
    };
    match resource::kv3_block(&data, &tag) {
        Some(Ok(kv)) => print(&kv.to_text()),
        Some(Err(e)) => return Err(e.into()),
        None => {
            let bytes = if path.ends_with(".vsvg_c") && &tag == b"DATA" {
                lint::svg::text(&data)
            } else {
                resource::parse(&data).ok().and_then(|r| r.block(&tag).map(|b| resource::block_bytes(&data, b)))
            };
            let text = bytes.and_then(|b| std::str::from_utf8(b).ok()).map(|s| s.trim_end_matches('\0'));
            let Some(text) = text.filter(|s| !s.is_empty() && s.chars().all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))) else {
                return Err(format!("{path} has no KV3 or text {} block", String::from_utf8_lossy(&tag)).into());
            };
            print(text);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// What a compiled sound is: how its samples are kept, how long and how loud they are, and whether it starts over. A sound
/// has no `DATA` block to print; its `CTRL` block is what it says of itself (`--block CTRL`).
fn dump_sound(path: &str, data: &[u8], doc: jsonout::Obj) -> R {
    use resource::kv3::Value;
    let ctrl = resource::kv3_block(data, b"CTRL").ok_or_else(|| format!("{path} has no CTRL block: it is no compiled sound"))?.map_err(|e| format!("{path}: {e}"))?;
    let number = |k: &str| ctrl.at(&format!("m_vSound.{k}")).and_then(Value::as_f64);
    let format = ctrl.at("m_vSound.m_nFormat").and_then(Value::as_str).unwrap_or("unknown").to_string();
    let (rate, channels, says) = (number("m_nRate").unwrap_or(0.0), number("m_nChannels").unwrap_or(0.0), number("m_flDuration").unwrap_or(0.0));
    let heard = resource::sound::heard(data).map_err(|e| crate::Stop::Broken(format!("{path}: {e}")))?;
    let odd = resource::sound::disagrees(data);
    // silence has no level in decibels
    let db = |x: f64| (x > resource::sound::SILENCE).then(|| 20.0 * x.log10());
    if json_mode() {
        let level = |x: f64| db(x).map_or("null".to_string(), |d| format!("{d:.1}"));
        // what a file says can be no number at all, which JSON has no word for
        let seconds = |x: f64| if x.is_finite() { format!("{x:.3}") } else { "null".into() };
        let sound = jsonout::Obj::new().str("format", &format).int("rate", rate as i64).int("channels", channels as i64).raw("seconds", seconds(heard.seconds)).raw("says_seconds", seconds(says))
            .bool("loops", heard.loops).raw("peak_db", level(heard.peak)).raw("loud_db", level(heard.loud)).raw("begins", seconds(heard.begins)).int("bytes", data.len() as i64).opt_str("disagrees", odd.as_deref()).build();
        outln!("{}", doc.raw("sound", sound).build());
        return Ok(ExitCode::SUCCESS);
    }
    let level = match (db(heard.loud), db(heard.peak)) {
        (Some(l), Some(p)) => format!("{l:.1} dB over its loudest tenth of a second, {p:.1} dB at its peak, begins at {:.2} s", heard.begins),
        _ => "silent".into(),
    };
    say!("{path}: {:.2} s, {format}, {rate} Hz, {channels} channel(s), {}, {} bytes", heard.seconds, if heard.loops { "loops" } else { "plays once" }, data.len());
    say!("  {level}");
    if let Some(odd) = odd {
        say!("  {odd}");
    }
    say!("  its own words: --block CTRL");
    Ok(ExitCode::SUCCESS)
}

/// Entries under a prefix with a suffix, in physical order (archive, offset): the disk here is an HDD.
fn physical<'a>(v: &'a vpk::Vpk, prefix: &str, suffix: &str) -> Vec<&'a vpk::Entry> {
    let mut todo: Vec<&vpk::Entry> = v.entries.iter().filter(|e| e.path.starts_with(prefix) && e.path.ends_with(suffix)).collect();
    todo.sort_by_key(|e| (e.archive_index, e.offset));
    todo
}

fn scalar_text(v: &resource::kv3::Value) -> Option<String> {
    use resource::kv3::Value as V;
    match v {
        V::Str(s) => Some(format!("\"{s}\"")),
        V::Array(a) if a.iter().all(|x| x.as_f64().is_some()) && !a.is_empty() && a.len() <= 4 => {
            Some(format!("{:?}", v.numbers()))
        }
        V::Object(_) | V::Array(_) | V::Blob(_) => None,
        x => x.as_f64().map(|f| f.to_string()).or(Some("null".into())),
    }
}

fn cmd_kv(args: &[String]) -> R {
    let p = positional(args);
    let usage = "kv <vpk> <prefix> <key-substring> [--block TAG]";
    let v = open(Path::new(p.first().ok_or(usage)?))?;
    let prefix = p.get(1).ok_or(usage)?;
    let raw_key = p.get(2).ok_or(usage)?;
    let key = raw_key.to_ascii_lowercase();
    let tag_text = flag(args, "--block").unwrap_or("DATA".into());
    let tag: [u8; 4] = tag_text.as_bytes().try_into().map_err(|_| "--block takes a 4-letter tag")?;
    let json = json_mode();
    let mut values = Vec::new();
    let (mut files, mut hits, mut failed) = (0usize, 0usize, 0usize);
    for e in physical(&v, prefix, "_c") {
        let data = v.read(e).map_err(|e| e.to_string())?;
        match resource::kv3_block(&data, &tag) {
            Some(Ok(kv)) => {
                files += 1;
                kv.walk(&mut |k, x| {
                    if k.to_ascii_lowercase().contains(&key) {
                        if let Some(t) = scalar_text(x) {
                            hits += 1;
                            if json {
                                values.push(jsonout::Obj::new().str("path", &e.path).str("key", k).str("value", &t).build());
                            } else {
                                say!("{}\t{k}\t{t}", e.path);
                            }
                        }
                    }
                });
            }
            Some(Err(_)) => failed += 1,
            None => {}
        }
    }
    if json {
        outln!(
            "{}",
            jsonout::Obj::new()
                .str("schema", "magician.kv/1")
                .str("toolchain", &cli::version())
                .str("vpk", p[0])
                .str("prefix", prefix)
                .str("key", raw_key)
                .str("block", &tag_text)
                .int("files_decoded", files as i64)
                .int("failed", failed as i64)
                .int("hits", hits as i64)
                .raw("values", jsonout::arr(values))
                .build()
        );
    } else {
        errln!("{files} files decoded, {failed} failed, {hits} values");
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_textures(args: &[String]) -> R {
    let p = positional(args);
    let v = open(Path::new(p.first().ok_or("textures <vpk> [prefix]")?))?;
    let prefix = p.get(1).map(|s| s.as_str()).unwrap_or("");
    let list = args.iter().any(|a| a == "--list");
    let mut by: std::collections::BTreeMap<(String, &'static str), (usize, usize)> = Default::default();
    let mut odd: Vec<String> = Vec::new();
    for e in physical(&v, prefix, ".vtex_c") {
        // the header sits in the DATA block near the start; 4 KB covers the header and block table
        let data = v.read_range(e, 0, 1 << 16).map_err(|e| e.to_string())?;
        let Some(t) = resource::texture::info(&data).or_else(|| resource::texture::info(&v.read(e).ok()?)) else { continue };
        let top: String = e.path.split('/').take(if e.path.starts_with("materials/") { 2 } else { 1 }).collect::<Vec<_>>().join("/");
        let slot = by.entry((top, t.format_name())).or_default();
        slot.0 += 1;
        if !t.pow2() {
            slot.1 += 1;
            odd.push(jsonout::Obj::new().str("path", &e.path).int("width", t.width.into()).int("height", t.height.into()).str("format", t.format_name()).build());
            if list {
                say!("{}	{}x{}	{}", e.path, t.width, t.height, t.format_name());
            }
        }
    }
    if json_mode() {
        let folders = jsonout::arr(by.iter().map(|((top, f), (n, np))| jsonout::Obj::new().str("folder", top).str("format", f).int("textures", *n as i64).int("non_pow2", *np as i64).build()));
        outln!("{}", jsonout::Obj::new().str("schema", "magician.textures/1").str("vpk", p[0]).str("prefix", prefix).raw("folders", folders).raw("non_pow2", jsonout::arr(odd)).build());
        return Ok(ExitCode::SUCCESS);
    }
    say!("folder	format	textures	non-pow2");
    for ((top, f), (n, np)) in by {
        say!("{top}	{f}	{n}	{np}");
    }
    Ok(ExitCode::SUCCESS)
}

fn sev_label(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warn => "warn ",
        Severity::Info => "info ",
    }
}

/// Print findings after applying per-site allowances. Allowed findings are listed with their reason;
/// stale allowances (matching nothing) are reported so the file can't rot.
/// `--json-out FILE` writes the run as JSON beside the report; `--json` prints it on stdout instead of the report.
/// One lint run after its allowances.
pub(crate) struct LintOut {
    pub r: lint::allow::Applied,
    pub deep: bool,
    pub build: String,
    pub vpk: String,
}

impl LintOut {
    pub fn errors(&self) -> usize {
        self.r.kept.iter().filter(|x| x.severity == Severity::Error).count()
    }
    pub fn warnings(&self) -> usize {
        self.r.kept.iter().filter(|x| x.severity == Severity::Warn).count()
    }
}

fn apply_allowances(f: Vec<lint::Finding>, allowances: &[lint::allow::Allowance], deep: bool, shipped: &std::collections::HashSet<String>, build: &str, vpk: &str, json_out: Option<&str>) -> Result<LintOut, Stop> {
    let shipped: std::collections::HashSet<&str> = shipped.iter().map(String::as_str).collect();
    let r = lint::allow::apply(f, allowances, deep, Some(&shipped));
    // A file the caller asked for and did not get is a failed run (exit 2), not a note: a release reading it would
    // otherwise report the previous run's file, or none.
    if let Some(out) = json_out {
        write_output("--json-out", out, &jsonout::lint_run(&r, build, vpk, deep))?;
    }
    Ok(LintOut { r, deep, build: build.to_string(), vpk: vpk.to_string() })
}

fn print_lint(o: &LintOut) -> R {
    let (r, deep, build, vpk) = (&o.r, o.deep, o.build.as_str(), o.vpk.as_str());
    if json_mode() {
        out!("{}", jsonout::lint_run(r, build, vpk, deep));
    }
    // A block of one rule on one file prints its head once; a run of numbered siblings is one line (`shown`).
    let mut last: Option<(&str, String)> = None;
    for x in shown(&r.kept) {
        if last.as_ref() != Some(&(x.code, x.path.clone())) {
            say!("{} {} {:<26} {}", sev_label(x.severity), x.code, x.name, x.path);
        }
        say!("        {}", x.message);
        last = Some((x.code, x.path));
    }
    if !r.allowed.is_empty() {
        say!("allowed ({}):", r.allowed.len());
        for (x, why) in &r.allowed {
            say!("  {} {} {}  -- {}", x.code, x.path.as_deref().unwrap_or("(vpk)"), x.message, why);
        }
    }
    for a in &r.stale {
        say!("stale allowance (line {}): {} {} '{}' matched nothing; remove it", a.line, a.code, a.path, a.needle);
    }
    // A long run ends with the same findings by rule, so the reader at the bottom of the list sees its shape.
    let tally = rule_tally(&r.kept);
    if r.kept.len() > 10 && tally.len() > 1 {
        say!("by rule (`magician rules` says what each one costs in game):");
        for t in &tally {
            say!("  {} {} {:<26} {:>5} in {} file(s)", sev_label(t.severity), t.code, t.name, t.count, t.files);
        }
    }
    let errors = r.kept.iter().filter(|x| x.severity == Severity::Error).count();
    let warns = r.kept.iter().filter(|x| x.severity == Severity::Warn).count();
    say!("{errors} error(s), {warns} warning(s), {} note(s), {} allowed, {} stale", r.kept.len() - errors - warns, r.allowed.len(), r.stale.len());
    // An allowance says why, it doesn't make a file load: the grade counts these, and so does check.
    let excused = r.allowed.iter().filter(|(f, _)| f.severity == lint::Severity::Error && !grade::rubric::is_compliance(f.code, &f.message)).count();
    if excused > 0 {
        say!("{excused} of the allowed {} an error: `magician check` and `magician grade` still call the mod broken for {}", if excused == 1 { "is" } else { "are each" }, if excused == 1 { "it" } else { "them" });
    }
    Ok(if errors > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

/// Findings counted by rule: the rule, its severity in this run, how many and in how many files. Errors first, then
/// warnings, then notes; the most frequent rule first within each.
pub(crate) struct Tally {
    pub code: &'static str,
    pub name: &'static str,
    pub severity: Severity,
    pub count: usize,
    pub files: usize,
}

pub(crate) fn rule_tally(findings: &[lint::Finding]) -> Vec<Tally> {
    let mut by: std::collections::BTreeMap<(&'static str, u8), (Tally, std::collections::BTreeSet<&str>)> = Default::default();
    for f in findings {
        let rank = match f.severity {
            Severity::Error => 0,
            Severity::Warn => 1,
            Severity::Info => 2,
        };
        let e = by.entry((f.code, rank)).or_insert_with(|| (Tally { code: f.code, name: f.name, severity: f.severity, count: 0, files: 0 }, Default::default()));
        e.0.count += 1;
        e.1.insert(f.path.as_deref().unwrap_or("(vpk)"));
    }
    let mut v: Vec<(u8, Tally)> = by.into_iter().map(|((_, rank), (mut t, files))| {
        t.files = files.len();
        (rank, t)
    }).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.count.cmp(&a.1.count)).then(a.1.code.cmp(b.1.code)));
    v.into_iter().map(|(_, t)| t).collect()
}

/// One entry of a lint report as a person reads it: a finding, or a run of one rule's findings on one file.
#[derive(Debug, PartialEq)]
pub(crate) struct Shown {
    pub code: &'static str,
    pub name: &'static str,
    pub severity: Severity,
    pub path: String,
    pub message: String,
}

/// A message cut at its numbers: the text between them, and the numbers.
fn split_numbers(m: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut text, mut nums, mut start, mut in_num) = (Vec::new(), Vec::new(), 0, false);
    for (i, c) in m.char_indices() {
        if c.is_ascii_digit() != in_num {
            if in_num { nums.push(&m[start..i]) } else { text.push(&m[start..i]) }
            start = i;
            in_num = !in_num;
        }
    }
    if in_num { nums.push(&m[start..]) } else { text.push(&m[start..]) }
    (text, nums)
}

/// The lint report's entries. The record (`--json`, `--json-out`) keeps every finding as it is; the text shows a run
/// of one rule on one file that differs only in one number counting up as one line (`needs '.../swing_long_01..25
/// .vsnd_c' (25 findings)`), and says once, under the run, an explanation that several of its findings end with.
pub(crate) fn shown(kept: &[lint::Finding]) -> Vec<Shown> {
    let at = |f: &lint::Finding| f.path.clone().unwrap_or_else(|| "(vpk)".into());
    let mut out: Vec<Shown> = Vec::new();
    let mut i = 0;
    while i < kept.len() {
        // the block: consecutive findings of one rule on one file
        let mut j = i + 1;
        while j < kept.len() && kept[j].code == kept[i].code && kept[j].path == kept[i].path && kept[j].severity == kept[i].severity {
            j += 1;
        }
        let block = &kept[i..j];
        // an explanation three or more of them end with ("...; <why>") is said once, after them
        let mut tails: std::collections::BTreeMap<&str, usize> = Default::default();
        for f in block {
            if let Some((_, t)) = f.message.rsplit_once("; ") {
                if t.len() >= 40 {
                    *tails.entry(t).or_default() += 1;
                }
            }
        }
        let shared: Option<&str> = tails.into_iter().filter(|(_, n)| *n >= 3).max_by_key(|(_, n)| *n).map(|(t, _)| t);
        let mut messages: Vec<String> = block
            .iter()
            .map(|f| match (shared, f.message.rsplit_once("; ")) {
                (Some(s), Some((head, t))) if t == s => format!("{head} (*)"),
                _ => f.message.clone(),
            })
            .collect();
        // runs that differ in one number counting up by one
        let mut k = 0;
        let mut lines: Vec<String> = Vec::new();
        while k < messages.len() {
            let (text, nums) = split_numbers(&messages[k]);
            let mut end = k + 1;
            let mut pos: Option<usize> = None;
            while end < messages.len() {
                let (t2, n2) = split_numbers(&messages[end]);
                if t2 != text || n2.len() != nums.len() {
                    break;
                }
                let differ: Vec<usize> = (0..nums.len()).filter(|&x| nums[x] != n2[x]).collect();
                let prev = split_numbers(&messages[end - 1]).1;
                let p = match (differ.as_slice(), pos) {
                    ([p], None) => *p,
                    ([p], Some(q)) if *p == q => q,
                    _ => break,
                };
                let up = |a: &str, b: &str| a.len() == b.len() && a.parse::<u64>().ok().and_then(|x| x.checked_add(1)).is_some_and(|x| b.parse() == Ok(x));
                if !up(prev[p], n2[p]) {
                    break;
                }
                pos = Some(p);
                end += 1;
            }
            match pos {
                Some(p) if end - k >= 3 => {
                    let last = split_numbers(&messages[end - 1]).1[p].to_string();
                    let mut m = String::new();
                    for (x, t) in text.iter().enumerate() {
                        m.push_str(t);
                        if let Some(n) = nums.get(x) {
                            if x == p {
                                m.push_str(&format!("{n}..{last}"));
                            } else {
                                m.push_str(n);
                            }
                        }
                    }
                    lines.push(format!("{m} ({} findings)", end - k));
                    k = end;
                }
                _ => {
                    lines.push(std::mem::take(&mut messages[k]));
                    k += 1;
                }
            }
        }
        if let Some(s) = shared {
            lines.push(format!("(*) {s}"));
        }
        for m in lines {
            out.push(Shown { code: block[0].code, name: block[0].name, severity: block[0].severity, path: at(&block[0]), message: m });
        }
        i = j;
    }
    out
}

/// One line of a tally: `M030 dangling-ref x53, M062 model-contract x10`.
pub(crate) fn tally_line(t: &[&Tally]) -> String {
    t.iter().map(|t| format!("{} {} x{}", t.code, t.name, t.count)).collect::<Vec<_>>().join(", ")
}

/// Write a file an output flag (`--json-out`, `--findings-out`, `--record-out`) names; a write that fails stops the
/// command with the flag, the path and the reason.
pub(crate) fn write_output(flag: &str, path: &str, text: &str) -> Result<(), Stop> {
    std::fs::write(path, text).map_err(|e| Stop::Usage(format!("{flag} {path}: could not write it ({e}); nothing else was written there")))
}

/// The allowance files of the mod a linted pak belongs to, for a lint given neither `--allow` nor `--addon-root`:
/// `--project`'s mod (`install --project`), else the nearest `mod.toml` at or above the pak's folder, read as `check`
/// and `grade` read them (`paths::mod_allowances`). Without this, installing a mod's own pak showed the findings its
/// author had already accepted per site as fresh warnings (Venator's M152 and M062 on 6909), and a policy that
/// enforces fair play would have refused the pak `check` passes.
fn mod_allow_files(args: &[String], paks: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    if !flags(args, "--allow").is_empty() {
        return Ok(Vec::new());
    }
    let ctx = match flag(args, "--project") {
        Some(p) => Some(modctx::ModCtx::load(Path::new(&p), "--project")?),
        None => paks
            .first()
            .and_then(|p| std::path::absolute(p).ok())
            .and_then(|p| p.parent().and_then(modctx::find_upward))
            .map(|t| modctx::ModCtx::load(&t, "the mod.toml above the pak"))
            .transpose()?,
    };
    let Some(ctx) = ctx else { return Ok(Vec::new()) };
    let csdk = paths::csdk(flag(args, "--csdk")).ok().map(|f| f.path);
    Ok(paths::mod_allowances(&ctx.dir.join(modctx::MANIFEST), &ctx.text, csdk.as_deref()).0.into_iter().map(|f| f.path).collect())
}

fn load_allowances(args: &[String], default: Vec<PathBuf>) -> Result<Vec<lint::allow::Allowance>, String> {
    let mut files: Vec<PathBuf> = flags(args, "--allow").into_iter().map(PathBuf::from).collect();
    if files.is_empty() {
        files.extend(default.into_iter().filter(|p| p.exists()));
    }
    let mut all = Vec::new();
    for p in files {
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let a = lint::allow::parse(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        say!("allowances: {} from {}", a.len(), p.display());
        all.extend(a);
    }
    Ok(all)
}

fn load_base(args: &[String]) -> Result<Baseline, String> {
    match flag(args, "--baseline") {
        Some(p) => Baseline::load(p),
        None => {
            let found = paths::game(flag(args, "--game"))?;
            let build = game_build(&found.path)?;
            let cached = default_baseline_path(&build);
            if cached.exists() {
                return Baseline::load(cached);
            }
            let live = installed_baseline(&found.path)?;
            auto_capture(&found, &live);
            Ok(live)
        }
    }
}

/// The addon content trees named by `--sources DIR` (repeatable) and `--addon-root DIR`, as one set of
/// relative, lowercase paths: what M032 checks compiled files against. `None` when none is given.
fn content_trees(args: &[String]) -> Result<Option<std::collections::HashSet<String>>, String> {
    let mut dirs: Vec<String> = flags(args, "--sources");
    dirs.extend(flags(args, "--addon-root"));
    if dirs.is_empty() {
        return Ok(None);
    }
    let mut all = std::collections::HashSet::new();
    for d in dirs {
        let root = PathBuf::from(&d);
        let mut rels = Vec::new();
        build::rel_files(&root, &root, &mut rels).map_err(|e| format!("{d}: {e}"))?;
        all.extend(rels.into_iter().map(|r| r.to_ascii_lowercase()));
    }
    Ok(Some(all))
}

fn lint_vpk(path: &Path, args: &[String]) -> R {
    print_lint(&lint_run(path, args)?)
}

/// `lint`'s work, without printing the findings (`--findings-out` and `--json-out` are still written).
pub(crate) fn lint_run(path: &Path, args: &[String]) -> Result<LintOut, Stop> {
    lint_group(&[path.to_path_buf()], args)
}

pub(crate) fn lint_group(paks: &[PathBuf], args: &[String]) -> Result<LintOut, Stop> {
    // The limits the run judges by: read first, so a policy that does not read stops the run before anything else.
    let policy = load_policy(args)?;
    // the whole run, setup included: the total is what a caller waits for
    let t0 = std::time::Instant::now();
    let mut setup: Vec<(&str, f64)> = Vec::new();
    let mut lap = std::time::Instant::now();
    let mut mark = |what: &'static str, setup: &mut Vec<(&str, f64)>| {
        setup.push((what, lap.elapsed().as_secs_f64()));
        lap = std::time::Instant::now();
    };
    // The game side (baseline, archives, particle classes) and the mod's files don't depend on each other.
    let (game_side, mod_side) = lint::par::join(
        || -> Result<(Baseline, gamefiles::GameFiles), String> {
            let base = load_base(args)?;
            let mut gf = game_files(args, &base.build)?;
            gf.addon_sources = content_trees(args)?;
            Ok((base, gf))
        },
        || resources::View::open(paks),
    );
    let (base, gf) = game_side?;
    let view = mod_side?;
    let files = view.files;
    mark("game side + mod files", &mut setup);
    let then = flag(args, "--built-against").map(Baseline::load).transpose()?;
    let names = view.archives.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    say!("lint {names} against build {} ({} effective files)", base.build, files.len());
    for shadowed in &view.shadowed {
        say!("  shadowed: {shadowed}");
    }
    let originals = original_refs(&files, args)?;
    let shipped: std::collections::HashSet<String> = files.iter().map(|f| f.path.clone()).collect();
    mark("originals' references", &mut setup);
    let asked_deep = args.iter().any(|a| a == "--deep");
    // A policy that enforces fair play can't be answered by the cheap checks: hitboxes and silhouettes are judged by
    // the deep rules, and a light run of a mod that replaces a model would say nothing against it.
    let deep = asked_deep || (policy.enforce && applicable(&files, &base).models);
    if deep && !asked_deep {
        say!("deep: the policy enforces fair play and a model is replaced, so the mesh rules run too");
    }
    let mut f: Vec<_> = view.archives.iter().flat_map(|a| a.diagnostics.iter().cloned()).collect();
    f.extend(lint::lint_resources(&Input { vpk_name: names.clone(), files, base: Some(&base), built_against: then.as_ref(), original_refs: &originals, game: Some(&gf), deep, fair_play: &policy.fair_play }));
    // Fair play is lenient unless the policy enforces it: its findings are warnings, so lint, build and install don't
    // stop on them alone.
    grade::compliance::set_severities(&mut f, &policy);
    if args.iter().any(|a| a == "--timings") {
        say!("timings: total {:.2} s", t0.elapsed().as_secs_f64());
        for (what, s) in &setup {
            say!("  setup: {what:<22} {s:>7.2} s");
        }
        let (hit, miss) = lint::cache::stats();
        if hit + miss > 0 {
            say!("  model cache: {hit} hit, {miss} miss");
        }
        for (fam, s) in lint::timings() {
            say!("  {fam:<24} {s:>7.2} s");
        }
    }
    if !deep {
        say!("mesh family: cheap checks only (budgets, LODs, materials); `--deep` (run by `magician release`) or `magician mesh` for the geometry");
    }
    if let Some(out) = flag(args, "--findings-out") {
        let [pak] = paks else { return Err("--findings-out needs one input archive".into()) };
        if then.is_some() || flag(args, "--users").is_some() {
            return Err("--findings-out uses the current baseline and its default users index, as grade does".into());
        }
        let identity = findings_identity(&base, &policy, pak, gf.addon_sources.as_ref())?;
        let text = lint::report::write_bound(&f, lint::report::Depth::from_flag(deep), &base.build, &names, &identity);
        write_output("--findings-out", &out, &text)?;
    }
    let default_allow: Vec<PathBuf> = match flag(args, "--addon-root") {
        Some(r) => vec![PathBuf::from(r).join("magician.allow")],
        None => mod_allow_files(args, paks)?,
    };
    let allowances = load_allowances(args, default_allow)?;
    let json_out = flag(args, "--json-out");
    apply_allowances(f, &allowances, deep, &shipped, &base.build, &names, json_out.as_deref())
}

/// The files that are byte for byte Valve's at the same path: they change nothing.
fn valves_own(files: &[ModFile], base: &Baseline) -> Vec<String> {
    files.iter().filter(|f| base.get(&f.path).is_some_and(|b| b.size == f.data.len() as u64 && b.crc == vpk::crc32(&f.data))).map(|f| f.path.clone()).collect()
}

/// What a mod ships that changes something, by kind: what fair play has rules for, and what it has none for.
fn applicable(files: &[ModFile], base: &Baseline) -> grade::compliance::Applicable {
    let same: std::collections::HashSet<String> = valves_own(files, base).into_iter().collect();
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).filter(|p| !same.contains(*p)).collect();
    grade::compliance::Applicable::of(paths.iter().copied(), |p| base.contains(p))
}

fn name_for_json(path: &Path) -> String {
    path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Read the game's originals of every compiled file the mod replaces, and collect their references.
fn original_refs(files: &[ModFile], args: &[String]) -> Result<std::collections::HashMap<String, Vec<String>>, String> {
    let game = game_dir(args)?;
    let mut out = std::collections::HashMap::new();
    let paks: Vec<std::sync::Arc<vpk::Vpk>> = ["citadel", "core"]
        .iter()
        .filter_map(|d| vpk::Vpk::open_shared(game.join(d).join("pak01_dir.vpk")).ok())
        .collect();
    // each replaced file's original from the first archive that has it, read per archive in the order they lie on disk
    // (the game's archives are 26 GB, often on a spinning disk: 1,000 originals in path order took 25 s there)
    let mut wanted: Vec<Vec<(&str, &vpk::Entry)>> = vec![Vec::new(); paks.len()];
    for f in files.iter().filter(|f| f.path.ends_with("_c")) {
        if let Some((i, e)) = paks.iter().enumerate().find_map(|(i, pak)| pak.find(&f.path).map(|e| (i, e))) {
            wanted[i].push((f.path.as_str(), e));
        }
    }
    for (pak, want) in paks.iter().zip(&wanted) {
        let entries: Vec<&vpk::Entry> = want.iter().map(|(_, e)| *e).collect();
        for ((path, _), data) in want.iter().zip(pak.read_many(&entries)) {
            if let Ok(r) = resource::parse(&data.map_err(|e| e.to_string())?) {
                out.insert(path.to_string(), lint::ref_targets(&r));
            }
        }
    }
    Ok(out)
}

fn users_index_path(build: &str) -> PathBuf {
    reference_root().join(build).join("users.tsv")
}

/// The game as lint's deep rules read it. Without a users index for the build (or with one in an older format),
/// the shared-file rule (M090) can't run, and lint says so (M091).
fn game_files(args: &[String], build: &str) -> Result<gamefiles::GameFiles, String> {
    let game = game_dir(args)?;
    let given = flag(args, "--users").map(PathBuf::from);
    if let Some(p) = given.as_ref().filter(|p| !p.is_file()) {
        return Err(format!("--users {}: no such file (`magician index` writes one)", p.display()));
    }
    let idx = given.unwrap_or_else(|| users_index_path(build));
    let mut gf = gamefiles::GameFiles::open(&game, Some(&idx));
    if let Some(why) = &gf.index_missing {
        say!("note: shared files (M090) not checked for build {build}: {why}");
    }
    let cache = reference_root().join(build).join("particle_classes.tsv");
    match gamefiles::particle_classes(&game, &cache, build) {
        Ok(c) => gf.particle_classes = Some(c),
        Err(e) => say!("note: Valve's particle classes unavailable ({e}); particle class lists (M083) not checked"),
    }
    match gamefiles::material_params(&game, &reference_root().join(build).join("material_params.tsv"), build) {
        Ok(p) => {
            gf.material_param_history = gamefiles::material_param_history(&reference_root(), build, &p);
            gf.material_params = Some(p);
        }
        Err(e) => say!("note: Valve's material parameters unavailable ({e}); material parameters (M150) not checked"),
    }
    match gamefiles::material_guards(&game, &reference_root().join(build).join("material_guards.tsv"), build) {
        Ok(g) => gf.material_guards = Some(g),
        Err(e) => say!("note: Valve's shader guards unavailable ({e}); shader guards (M188) not checked"),
    }
    match gamefiles::effect_files(&gf, &game, &reference_root().join(build).join("effect_files.tsv"), build) {
        Ok(t) => gf.effect_files = Some(t),
        Err(e) => say!("note: which files Valve's effects draw is not known ({e}); the pictures, materials and models they draw (M174) are left undecided (M144)"),
    }
    Ok(gf)
}

fn cmd_index(args: &[String]) -> R {
    let game = game_dir(args)?;
    let build = game_build(&game)?;
    let out = flag(args, "--out").map(PathBuf::from).unwrap_or_else(|| users_index_path(&build));
    let t = std::time::Instant::now();
    let s = gamefiles::build_index(&game, &out, &build, &grade_sources(args)?)?;
    let bones = gamefiles::build_bone_users(&game, &gamefiles::bone_users_path(&out), &build)?;
    let attachments = gamefiles::build_attachment_users(&game, &gamefiles::attachment_users_path(&out), &build, &s)?;
    let seconds = t.elapsed().as_secs_f64();
    if json_mode() {
        outln!(
            "{}",
            jsonout::Obj::new()
                .str("schema", "magician.index/1")
                .str("build", &build)
                .int("files", s.files as i64)
                .int("edges", s.edges as i64)
                .int("owners", s.owners as i64)
                .int("targets", s.targets as i64)
                .str("users_out", &out.to_string_lossy())
                .int("unreached", s.unreached as i64)
                .str("unreached_out", &gamefiles::unreached_path(&out).to_string_lossy())
                .int("bones", bones as i64)
                .str("bones_out", &gamefiles::bone_users_path(&out).to_string_lossy())
                .int("attachments", attachments as i64)
                .str("attachments_out", &gamefiles::attachment_users_path(&out).to_string_lossy())
                .num("seconds", seconds)
                .build()
        );
        return Ok(ExitCode::SUCCESS);
    }
    say!(
        "build {build}: {} compiled files, {} references, {} owners, {} files with users -> {}; {} particles nothing names -> {}; {} bone names that anim graphs, clips, particles, vdata or the client code name -> {}; {} attachment names that vdata, particles, graphs, clips or the client code name -> {} ({:.0}s)",
        s.files,
        s.edges,
        s.owners,
        s.targets,
        out.display(),
        s.unreached,
        gamefiles::unreached_path(&out).display(),
        bones,
        gamefiles::bone_users_path(&out).display(),
        attachments,
        gamefiles::attachment_users_path(&out).display(),
        seconds
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_corpus(args: &[String]) -> R {
    let game = game_dir(args)?;
    let build = game_build(&game)?;
    let only = corpuscmd::parse_only(flag(args, "--only").as_deref())?;
    let explicit_out = flag(args, "--out").map(PathBuf::from);
    let default_out = reference_root().join(&build).join("corpus.tsv");
    let out = match (&explicit_out, &only) {
        (Some(p), _) => Some(p.as_path()),
        (None, None) => Some(default_out.as_path()),
        (None, Some(_)) => None,
    };
    let base = installed_baseline(&game)?;
    Ok(corpuscmd::run(&game, &build, out, &base, only.as_ref())?)
}

fn cmd_witness(args: &[String]) -> R {
    use witness::Outcome;
    let paks: Vec<PathBuf> = positional(args).into_iter().map(PathBuf::from).collect();
    if paks.is_empty() {
        return Err(Stop::Usage("witness <pak>... --log FILE: name the paks the pass ran with".into()));
    }
    let read_log = |flag_name: &str| -> Result<Option<witness::Log>, Stop> {
        match flag(args, flag_name) {
            None => Ok(None),
            Some(p) => std::fs::read(&p).map(|b| Some(witness::parse_log(&String::from_utf8_lossy(&b)))).map_err(|e| Stop::Usage(format!("{flag_name} {p}: {e}"))),
        }
    };
    let log_path = flag(args, "--log").ok_or_else(|| Stop::Usage("witness needs --log <the pass's console log>".into()))?;
    let log = read_log("--log")?.unwrap_or_default();
    let vanilla = read_log("--vanilla")?;
    let pass = flag(args, "--pass").unwrap_or_else(|| Path::new(&log_path).parent().map(|p| p.display().to_string()).unwrap_or_default());
    // lint each pak as `lint` would, its report muted
    QUIET.store(true, Ordering::Relaxed);
    let runs: Result<Vec<LintOut>, Stop> = paks.iter().map(|p| lint_run(p, args)).collect();
    QUIET.store(false, Ordering::Relaxed);
    let runs = runs?;
    let build = runs.first().map(|r| r.build.clone()).unwrap_or_default();
    let gf = game_files(args, &build)?;
    // every event the game defines, so an event's files include those its bases play (Valve's melee swings name no
    // file of their own: Hero.Default.Melee.Charged plays them)
    let base = load_base(args)?;
    let mut game_events: std::collections::HashMap<String, resource::kv3::Value> = std::collections::HashMap::new();
    let mut evfiles: Vec<&String> = base.files.keys().filter(|k| k.starts_with("soundevents/") && k.ends_with(".vsndevts_c")).collect();
    evfiles.sort();
    for p in evfiles {
        if let Some(Ok(resource::kv3::Value::Object(evs))) = lint::Game::read(&gf, p).as_deref().and_then(|d| resource::kv3_block(d, b"DATA")) {
            for (k, v) in evs {
                game_events.entry(k).or_insert(v);
            }
        }
    }
    let lookup = |n: &str| game_events.get(n).cloned();
    let resolved = |kv: &resource::kv3::Value| -> std::collections::BTreeMap<String, Vec<String>> {
        witness::event_files(kv)
            .into_iter()
            .map(|(e, mut files)| {
                let own_base = kv.get(&e).and_then(|d| d.get("base")).cloned();
                // the event's bases as this file names them, then on through the game's own
                let mut todo: Vec<String> = match own_base {
                    Some(resource::kv3::Value::Str(s)) => vec![s],
                    Some(resource::kv3::Value::Array(a)) => a.iter().filter_map(|x| x.get("event_name").and_then(resource::kv3::Value::as_str).map(String::from)).collect(),
                    _ => Vec::new(),
                };
                let mut seen = std::collections::BTreeSet::new();
                while let Some(b) = todo.pop() {
                    for anc in lint::deep::base_closure(&b, &lookup) {
                        if seen.insert(anc.clone()) {
                            if let Some(def) = game_events.get(&anc) {
                                files.extend(lint::deep::vsnd_refs(def));
                            }
                        }
                    }
                }
                files.sort();
                files.dedup();
                (e, files)
            })
            .collect()
    };
    let (mut ours, mut valve, mut models) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new(), Vec::new());
    for p in &paks {
        let v = open(p)?;
        for f in ModFile::from_vpk(&v).map_err(|e| e.to_string())? {
            if f.path.ends_with(".vmdl_c") {
                models.push(f.path.clone());
            }
            if f.path.ends_with(".vsndevts_c") {
                if let Some(Ok(kv)) = resource::kv3_block(&f.data, b"DATA") {
                    ours.insert(f.path.clone(), resolved(&kv));
                }
                if let Some(Ok(kv)) = lint::Game::read(&gf, &f.path).as_deref().and_then(|d| resource::kv3_block(d, b"DATA")) {
                    valve.insert(f.path.clone(), resolved(&kv));
                }
            }
        }
    }
    let findings: Vec<lint::Finding> = runs.iter().flat_map(|r| r.r.kept.iter().cloned().chain(r.r.allowed.iter().map(|(f, _)| f.clone()))).collect();
    let ev = witness::Evidence { log: &log, vanilla: vanilla.as_ref(), ours: &ours, valve: &valve, models: &models };
    let judged: Vec<(lint::Finding, Outcome, String)> = findings
        .iter()
        .filter(|f| f.severity > Severity::Info)
        .map(|f| {
            let (o, why) = witness::judge(f, &ev);
            (f.clone(), o, why)
        })
        .collect();
    say!(
        "witness: {} finding(s) of {} pak(s) against the pass in {}{}",
        judged.len(),
        paks.len(),
        pass,
        if vanilla.is_some() { ", with a vanilla run" } else { ", no vanilla run (an event that played nothing stays not reached)" }
    );
    for o in [Outcome::Confirmed, Outcome::Contradicted, Outcome::NotReached] {
        let these: Vec<_> = judged.iter().filter(|(_, x, _)| *x == o).collect();
        if these.is_empty() {
            continue;
        }
        say!("{}:", o.word());
        for (f, _, why) in these {
            say!("  {} {:<26} {}\n        {}: {}", if f.severity == Severity::Error { "error" } else { "warn " }, format!("{} {}", f.code, f.name), f.path.as_deref().unwrap_or("(vpk)"), f.message, why);
        }
    }
    let mut frames: std::collections::BTreeMap<(&str, Outcome), (usize, &str)> = std::collections::BTreeMap::new();
    for (f, o, why) in judged.iter().filter(|(_, x, _)| matches!(x, Outcome::Frame | Outcome::FileFact)) {
        frames.entry((f.code, *o)).or_insert((0, why.as_str())).0 += 1;
    }
    if !frames.is_empty() {
        say!("the log cannot say (a frame's: look; a file fact: the files settle it):");
        for ((code, o), (n, why)) in frames {
            say!("  {code} x{n} {}: {why}", o.word());
        }
    }
    let missed = witness::unpredicted(&ev, &findings);
    say!(
        "the game's complaints no finding predicted{}: {}",
        if vanilla.is_some() { " (vanilla's own left out)" } else { " (no vanilla run: the game's own are among them)" },
        if missed.is_empty() { "none".to_string() } else { missed.len().to_string() }
    );
    for m in &missed {
        say!("  {m}");
    }
    say!("by rule:");
    for (code, sev, counts) in witness::tally(&judged) {
        let parts: Vec<String> = counts.iter().map(|(o, n)| format!("{n} {}", o.word())).collect();
        say!("  {} {code}  {}", if sev == Severity::Error { "error" } else { "warn " }, parts.join(", "));
    }
    let ledger = keep_witnessed(&build, &witness::ledger_rows(&build, &pass, &judged))?;
    say!("-> {}", ledger.display());
    Ok(ExitCode::SUCCESS)
}

/// Add to a build's `witness.tsv` the rows it doesn't have yet. Returns where it is.
fn keep_witnessed(build: &str, rows: &str) -> Result<PathBuf, Stop> {
    let ledger = reference_root().join(build).join("witness.tsv");
    if let Some(d) = ledger.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut text = std::fs::read_to_string(&ledger).unwrap_or_default();
    let had: std::collections::HashSet<String> = text.lines().map(str::to_string).collect();
    for row in rows.lines().filter(|r| !had.contains(*r)) {
        text.push_str(row);
        text.push('\n');
    }
    let tmp = ledger.with_extension("tsv.partial");
    std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, &ledger)).map_err(|e| format!("{}: {e}", ledger.display()))?;
    Ok(ledger)
}

/// What a headless server's console bears out of lint's findings on these paks, kept in `witness.tsv` as a pass called
/// `headless:<build>`. Only what the server said counts: it plays no sound and draws nothing, so its silence says
/// nothing. `own` is the game's own run. Returns the rule of each finding borne out.
fn witness_server(paks: &[PathBuf], args: &[String], console: &str, own: &str) -> Result<Vec<&'static str>, Stop> {
    let was = QUIET.swap(true, Ordering::Relaxed);
    let runs: Result<Vec<LintOut>, Stop> = paks.iter().map(|p| lint_run(p, args)).collect();
    QUIET.store(was, Ordering::Relaxed);
    let runs = runs?;
    let mut models = Vec::new();
    for p in paks {
        models.extend(open(p)?.entries.into_iter().map(|e| e.path).filter(|p| p.ends_with(".vmdl_c")));
    }
    let build = runs.first().map(|r| r.build.clone()).unwrap_or_default();
    let (log, vanilla, events) = (witness::parse_log(console), witness::parse_log(own), Default::default());
    let ev = witness::Evidence { log: &log, vanilla: Some(&vanilla), ours: &events, valve: &events, models: &models };
    let borne: Vec<(lint::Finding, witness::Outcome, String)> = runs
        .iter()
        .flat_map(|r| r.r.kept.iter().chain(r.r.allowed.iter().map(|(f, _)| f)))
        .filter(|f| f.severity > Severity::Info)
        .filter_map(|f| {
            let (o, why) = witness::judge(f, &ev);
            (o == witness::Outcome::Confirmed).then(|| (f.clone(), o, why))
        })
        .collect();
    if !borne.is_empty() {
        keep_witnessed(&build, &witness::ledger_rows(&build, &format!("headless:{build}"), &borne))?;
    }
    Ok(borne.iter().map(|(f, _, _)| f.code).collect())
}

fn cmd_lint(args: &[String]) -> R {
    let p = positional(args);
    if p.is_empty() {
        return Err("lint <mod.vpk|gameinfo.gi>...".into());
    }
    if p.len() == 1 && Path::new(&p[0]).extension().is_some_and(|e| e.eq_ignore_ascii_case("gi")) {
        return lint_gameinfo(Path::new(&p[0]), args);
    }
    print_lint(&lint_group(&p.iter().map(PathBuf::from).collect::<Vec<_>>(), args)?)
}

fn lint_gameinfo(path: &Path, args: &[String]) -> R {
    let now = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let game = game_dir(args).ok();
    let build = load_base(args).ok().map(|b| b.build).unwrap_or_else(|| "unknown".into());
    let mut findings: Vec<lint::Finding> = Vec::new();
    let push = |out: &mut Vec<lint::Finding>, sev: Severity, msg: String| {
        out.push(lint::Finding { severity: sev, code: "M179", name: lint::rule("M179").name, path: Some(path.display().to_string()), message: msg });
    };
    let (_, syntax) = crate::gameinfo::parse_checked(&now);
    for e in syntax {
        push(&mut findings, Severity::Error, format!("gameinfo.gi syntax error: {e}"));
    }
    let stock = game.as_deref().and_then(|g| {
        let citadel = g.join("citadel");
        crate::doctor::stock_gameinfo(&citadel, (build != "unknown").then_some(build.as_str()))
            .map(|(_, p)| p)
            .or_else(|| Some(citadel.join("gameinfo.gi")))
    });
    let mut stock_text: Option<String> = None;
    if let Some(sp) = stock.as_deref() {
        if let Ok(st) = std::fs::read_to_string(sp) {
            let d = crate::gameinfo::diff(&now, &st);
            for sec in crate::gameinfo::missing_sections(&now, &st) {
                push(&mut findings, Severity::Warn, format!("missing stock GameInfo section '{sec}'"));
            }
            let missing_boot = crate::gameinfo::missing_boot_paths(&now);
            if !missing_boot.is_empty() {
                push(&mut findings, Severity::Error, format!("SearchPaths mounts a custom Game folder before 'Game citadel' without {}: the engine derives MOD from the first Game entry, so startup fails on user_keys_default", missing_boot.join(" and ")));
            }
            if let (Some(c), Some(s)) = (crate::gameinfo::pgi_version(&now), crate::gameinfo::pgi_version(&st)) {
                if !c.eq_ignore_ascii_case(&s) {
                    push(&mut findings, Severity::Warn, format!("PGIVersion '{c}' differs from stock build {build}'s '{s}' (copied from another build's gameinfo.gi)"));
                }
            }
            for (k, c, s) in crate::gameinfo::nested_convar_diffs(&now, &st) {
                push(&mut findings, Severity::Warn, format!("ConVars.{k} is '{c}', stock build {build} has '{s}'"));
            }
            if !d.missing.is_empty() {
                push(&mut findings, Severity::Warn, format!("SearchPaths lacks stock entries: {}", d.missing.join(", ")));
            }
            if !d.added.is_empty() {
                push(&mut findings, Severity::Info, format!("SearchPaths adds: {}", d.added.join(", ")));
            }
            if d.reordered {
                push(&mut findings, Severity::Warn, "SearchPaths reorders stock entries (first match wins)".into());
            }
            if !d.restricted.is_empty() {
                push(&mut findings, Severity::Warn, format!("modifies matchmaking-restricted section(s): {}", d.restricted.join(", ")));
            }
            stock_text = Some(st);
        }
    }
    let specs = (build != "unknown")
        .then(|| crate::gameinfo::load_convar_specs(&reference_root().join(&build).join("convars.tsv")))
        .flatten();
    let known = if specs.is_some() { None } else { game.as_deref().and_then(crate::gameinfo::live_convars) };
    let au = crate::gameinfo::audit_convars_with_specs(&now, known.as_ref(), specs.as_ref(), stock_text.as_deref());
    for k in au.locked {
        push(&mut findings, Severity::Warn, format!("ConVar '{k}' is marked gameinfo_cannot_override on build {build} (ignored by the engine in gameinfo.gi)"));
    }
    for (k, v, lo, hi) in au.out_of_range {
        let range = match (lo, hi) {
            (Some(a), Some(b)) => format!("{a}..={b}"),
            (Some(a), None) => format!(">={a}"),
            (None, Some(b)) => format!("<={b}"),
            (None, None) => "?".into(),
        };
        push(&mut findings, Severity::Warn, format!("ConVar '{k}' value {v} is outside build {build}'s declared range ({range})"));
    }
    for (k, vals) in au.conflicting {
        push(&mut findings, Severity::Warn, format!("ConVar '{k}' set multiple times with conflicting values: {}", vals.join(" -> ")));
    }
    for (k, vals) in au.duplicates {
        let mut distinct: Vec<&str> = Vec::new();
        for v in &vals {
            if !distinct.contains(&v.as_str()) {
                distinct.push(v);
            }
        }
        let msg = if distinct.len() == 1 {
            format!("ConVar '{k}' set {} times with the same value ({})", vals.len(), distinct[0])
        } else {
            format!("ConVar '{k}' set {} times with equivalent boolean values ({})", vals.len(), distinct.join(" / "))
        };
        push(&mut findings, Severity::Info, msg);
    }
    for (k, near) in au.unknown {
        let hint = near.map_or(String::new(), |n| format!(" (nearest live identifier: {n})"));
        push(&mut findings, Severity::Warn, format!("ConVar '{k}' not found in build {build}'s game binaries (removed, renamed, or typoed){hint}"));
    }
    let name = path.display().to_string();
    print_lint(&apply_allowances(findings, &[], false, &std::collections::HashSet::new(), &build, &name, flag(args, "--json-out").as_deref())?)
}

fn cmd_pack(args: &[String]) -> R {
    let p = positional(args);
    if p.len() < 2 {
        return Err(Stop::Usage("pack <src_dir | pak.vpk>... <out.vpk>".into()));
    }
    let (srcs, out) = (&p[..p.len() - 1], PathBuf::from(&p[p.len() - 1]));
    let mut merged: std::collections::BTreeMap<String, (Vec<u8>, String)> = std::collections::BTreeMap::new();
    let mut clashes = Vec::new();
    for s in srcs {
        let src = PathBuf::from(s);
        let mut files = Vec::new();
        if src.is_dir() {
            // the pak made last time would be a file of the one made now
            if let (Ok(a), Ok(b)) = (std::fs::canonicalize(&src), std::fs::canonicalize(out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")))) {
                if b.starts_with(&a) {
                    return Err(Stop::Usage(format!("{}: is inside {}, which is packed whole; write the pak somewhere else", out.display(), src.display())));
                }
            }
            walk(&src, &src, &mut files).map_err(|e| format!("{}: {e}", src.display()))?;
        } else if src.is_file() && src.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
            if out.exists() && updateapply::same_file(&src, &out) {
                return Err(Stop::Usage(format!("{}: is also the output; pack into a new file", src.display())));
            }
            let v = open(&src)?;
            for e in &v.entries {
                files.push((e.path.clone(), v.read_whole(e).map_err(|x| Stop::Broken(format!("{}: {}: {x}; nothing written", src.display(), e.path)))?));
            }
        } else {
            return Err(Stop::Usage(format!("{}: no such folder or pak (pack takes folders laid out at the game's paths, or paks)", src.display())));
        }
        for (path, bytes) in files {
            match merged.get(&path) {
                Some((had, from)) if *had != bytes => clashes.push(format!("{path} ({from} and {})", src.display())),
                Some(_) => {}
                None => {
                    merged.insert(path, (bytes, src.display().to_string()));
                }
            }
        }
    }
    let only = flags(args, "--only");
    let mut pulled = Vec::new();
    let mut only_kept: Option<usize> = None;
    if !only.is_empty() {
        let kept = only_closure(&merged, &only)?;
        let named = kept.iter().filter(|(_, from)| from.is_none()).count();
        pulled = kept.iter().filter_map(|(p, from)| from.as_ref().map(|f| (p.clone(), f.clone()))).collect();
        only_kept = Some(kept.len());
        say!("--only kept {} of {} files: {named} named, {} they reference that the sources hold", kept.len(), merged.len(), pulled.len());
        merged.retain(|p, _| kept.contains_key(p));
        clashes.retain(|c| merged.keys().any(|p| c.starts_with(&format!("{p} ("))));
    }
    if !clashes.is_empty() {
        let n = clashes.len();
        clashes.truncate(10);
        return Err(Stop::Broken(format!("{n} path(s) are in two sources with different bytes, and a pak holds one: {}", clashes.join("; "))));
    }
    for (p, from) in &pulled {
        say!("  + {p}  (referenced by {from})");
    }
    let files: Vec<(String, Vec<u8>)> = merged.into_iter().map(|(k, (b, _))| (k, b)).collect();
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    vpk::write(&out, &files).map_err(|e| format!("{}: {e}", out.display()))?;
    say!("packed {} files -> {}", files.len(), out.display());
    let lo = lint_run(&out, args)?;
    if json_mode() {
        let errors = lo.errors();
        let lint_doc = jsonout::lint_run(&lo.r, &lo.build, &lo.vpk, lo.deep);
        let pulled_json = jsonout::arr(
            pulled.iter().map(|(p, from)| jsonout::Obj::new().str("path", p).str("from", from).build()),
        );
        let next: Vec<String> = if errors > 0 {
            vec![
                format!("fix the {errors} lint error(s) in `lint.findings`"),
                format!("magician lint \"{}\" --deep", out.display()),
            ]
        } else {
            vec![
                format!("magician check \"{}\"", out.display()),
                format!("magician install \"{}\"", out.display()),
            ]
        };
        outln!(
            "{}",
            jsonout::Obj::new()
                .str("schema", "magician.pack/1")
                .str("toolchain", &cli::version())
                .str("out", &out.display().to_string())
                .int("files", files.len() as i64)
                .raw("only_kept", only_kept.map_or_else(|| "null".into(), |n| n.to_string()))
                .raw("pulled", pulled_json)
                .bool("ok", errors == 0)
                .raw("lint", lint_doc.trim_end().to_string())
                .strs("next", &next)
                .build()
        );
        return Ok(if errors > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS });
    }
    print_lint(&lo)
}

/// The files `pack --only` keeps: each one a spec names (a path, its source name without `_c`, or a folder ending in
/// `/`), then every file those reference that the sources hold, followed through references to the end. Each kept
/// file maps to the file that pulled it in, `None` for a named one. A spec that names nothing is a usage error.
fn only_closure(files: &std::collections::BTreeMap<String, (Vec<u8>, String)>, specs: &[String]) -> Result<std::collections::BTreeMap<String, Option<String>>, Stop> {
    let mut kept: std::collections::BTreeMap<String, Option<String>> = Default::default();
    let mut todo = Vec::new();
    for s in specs {
        let s = s.replace('\\', "/");
        let hits: Vec<&String> = if s.ends_with('/') {
            files.keys().filter(|p| p.starts_with(&s)).collect()
        } else {
            files.keys().filter(|p| **p == s || **p == format!("{s}_c")).collect()
        };
        if hits.is_empty() {
            return Err(Stop::Usage(format!("--only {s}: no file of the sources is that path{}", if s.ends_with('/') { " or under it" } else { "" })));
        }
        for p in hits {
            if kept.insert(p.clone(), None).is_none() {
                todo.push(p.clone());
            }
        }
    }
    while let Some(p) = todo.pop() {
        let Ok(r) = resource::parse(&files[&p].0) else { continue };
        for x in &r.ext_refs {
            let t = x.compiled_path();
            if files.contains_key(&t) && !kept.contains_key(&t) {
                kept.insert(t.clone(), Some(p.clone()));
                todo.push(t);
            }
        }
    }
    Ok(kept)
}

fn cmd_unpack(args: &[String]) -> R {
    let p = positional(args);
    let vp = PathBuf::from(p.first().ok_or("unpack <vpk> <out_dir> [prefix]")?);
    let out = PathBuf::from(p.get(1).ok_or("unpack <vpk> <out_dir> [prefix]")?);
    let prefix = p.get(2).map(|s| s.as_str()).unwrap_or("");
    let v = open(&vp)?;
    if out.is_dir() && std::fs::read_dir(&out).map_err(|e| format!("{}: {e}", out.display()))?.next().is_some() {
        return Err(Stop::Usage(format!("{}: not empty; unpack writes into a new or empty folder", out.display())));
    }
    let entries: Vec<_> = v.entries.iter().filter(|e| e.path.starts_with(prefix)).collect();
    one_file_each(entries.iter().map(|e| e.path.as_str())).map_err(|why| Stop::Broken(format!("{}: {why}; nothing written", vp.display())))?;
    let (mut n, mut damaged) = (0, Vec::new());
    for e in entries {
        let data = match v.read_whole(e) {
            Ok(data) => data,
            Err(x) => {
                damaged.push(format!("{}: {x}", e.path));
                continue;
            }
        };
        let dst = out.join(&e.path);
        if let Some(dir) = dst.parent() {
            std::fs::create_dir_all(dir).map_err(|x| format!("{}: {x}", dir.display()))?;
        }
        // made new: two entries one file system takes for one (unforeseen above) stop here, not in silence
        std::fs::File::create_new(&dst).and_then(|mut f| std::io::Write::write_all(&mut f, &data)).map_err(|x| format!("{}: {x}", dst.display()))?;
        n += 1;
    }
    say!("unpacked {n} files -> {}", out.display());
    if json_mode() {
        let ok = damaged.is_empty();
        if !ok {
            errln!("magician: {}: {} file(s) left out: {}", vp.display(), damaged.len(), damaged.join("; "));
        }
        outln!(
            "{}",
            jsonout::Obj::new()
                .str("schema", "magician.unpack/1")
                .str("toolchain", &cli::version())
                .str("vpk", &vp.display().to_string())
                .str("out", &out.display().to_string())
                .str("prefix", prefix)
                .int("files", n as i64)
                .strs("damaged", &damaged)
                .bool("ok", ok)
                .build()
        );
        return Ok(if ok { ExitCode::SUCCESS } else { ExitCode::from(cli::BROKEN) });
    }
    if !damaged.is_empty() {
        return Err(Stop::Broken(format!("{}: {} file(s) left out: {}", vp.display(), damaged.len(), damaged.join("; "))));
    }
    Ok(ExitCode::SUCCESS)
}

/// Whether every one of a pak's `paths` can be a file of its own in a folder. A pak can list what a folder can't hold:
/// a path out of it, two paths that differ only in case or in slashes, a file where another path needs a folder.
fn one_file_each<'a>(paths: impl Iterator<Item = &'a str>) -> Result<(), String> {
    // as Windows and macOS compare names: every file, and every folder a file needs
    let (mut files, mut folders) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    for path in paths {
        let parts: Vec<&str> = path.split(['/', '\\']).collect();
        if parts.iter().any(|p| archive::plain_name(p) != Ok(p)) {
            return Err(format!("{path:?} is not a path inside a folder"));
        }
        let mut key = String::new();
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                folders.entry(key.clone()).or_insert(path);
                key.push('/');
            }
            key.push_str(&part.to_lowercase());
        }
        if let Some(other) = files.insert(key, path) {
            return Err(format!("{other:?} and {path:?} are one file in a folder"));
        }
    }
    match files.iter().find_map(|(key, path)| folders.get(key).map(|under| (path, under))) {
        Some((path, under)) => Err(format!("{path:?} is a file where {under:?} needs a folder")),
        None => Ok(()),
    }
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> std::io::Result<()> {
    walk_at(root, dir, out, 0)
}

fn walk_at(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>, depth: usize) -> std::io::Result<()> {
    if depth > build::MAX_DEPTH {
        return Err(build::too_deep(dir));
    }
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            walk_at(root, &p, out, depth + 1)?;
        } else {
            // Paths are packed exactly as they are on disk; case problems surface as M001, not silently fixed.
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            out.push((rel, std::fs::read(&p)?));
        }
    }
    Ok(())
}

/// Parse every compiled resource under a prefix in a game VPK and resolve its references against the
/// installed build. Proves the resource reader on real data and maps where the engine itself has
/// references that don't resolve to files (which the dangling-ref rule must not flag).
fn cmd_scan(args: &[String]) -> R {
    let p = positional(args);
    let vp = Path::new(p.first().ok_or("scan <vpk> [prefix]")?);
    let prefix = p.get(1).map(|s| s.as_str()).unwrap_or("");
    let paks = given_paks(vp, args)?;
    let found = resolver(&paks, Some(load_base(args)?));
    let v = &paks[0].1;
    let (mut ok, mut bad, mut refs) = (0usize, 0usize, 0usize);
    // every distinct target, with the files that name it
    let mut targets: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut parse_errors: std::collections::BTreeMap<String, usize> = Default::default();
    let mut damaged: Vec<String> = Vec::new();
    // Read in physical order (archive, offset). The game lives on a spinning disk here; path order
    // turns every read into a random seek across 26 GB of chunks (~14 ms each).
    let mut todo: Vec<&vpk::Entry> = v.entries.iter().filter(|e| e.path.starts_with(prefix) && e.path.ends_with("_c")).collect();
    todo.sort_by_key(|e| (e.archive_index, e.offset));
    for e in todo {
        let data = v.read(e).map_err(|x| format!("{}: {x}", e.path))?;
        if vpk::crc32(&data) != e.crc {
            damaged.push(e.path.clone());
        }
        match resource::parse(&data) {
            Err(err) => {
                bad += 1;
                *parse_errors.entry(format!("{} ({})", err, e.path.rsplit('.').next().unwrap_or(""))).or_default() += 1;
            }
            Ok(r) => {
                ok += 1;
                for t in lint::ref_targets(&r) {
                    refs += 1;
                    targets.entry(t).or_default().push(e.path.clone());
                }
            }
        }
    }
    let mut at: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut unresolved: Vec<(&String, &Vec<String>)> = Vec::new();
    for (t, from) in &targets {
        let w = found.find(t);
        if w.found() {
            *at.entry(w.label()).or_default() += 1;
        } else {
            unresolved.push((t, from));
        }
    }
    // a file that doesn't read, or isn't the one that was packed, is a pak that doesn't work
    let broken = if bad > 0 || !damaged.is_empty() { ExitCode::from(1) } else { ExitCode::SUCCESS };
    if json_mode() {
        let errors = jsonout::arr(parse_errors.iter().map(|(e, n)| jsonout::Obj::new().str("error", e).int("count", *n as i64).build()));
        let items = jsonout::arr(targets.iter().map(|(t, from)| reference_json(t, found.find(t)).int("files", from.len() as i64).str("named_by", &from[0]).build()));
        let doc = jsonout::Obj::new().str("schema", "magician.scan/1").str("vpk", &vp.display().to_string()).str("prefix", prefix).int("parsed", ok as i64).int("failed", bad as i64).raw("parse_errors", errors).strs("damaged", &damaged);
        outln!("{}", doc.int("references", refs as i64).int("unresolved", unresolved.len() as i64).raw("targets", items).build());
        return Ok(broken);
    }
    say!("{ok} parsed, {bad} failed, {refs} references, {} unresolved targets", unresolved.len());
    if !at.is_empty() {
        say!("  found: {}", at.iter().map(|(w, n)| format!("{n} in {}", if *w == "game" { "the game" } else { w })).collect::<Vec<_>>().join(", "));
    }
    for (k, n) in &parse_errors {
        say!("  parse error x{n}: {k}");
    }
    for p in damaged.iter().take(40) {
        say!("  damaged {p}: its bytes are not the ones the pak was made with (M020)");
    }
    for (t, from) in unresolved.iter().take(40) {
        say!("  unresolved {t}  (from {} file(s), e.g. {})", from.len(), from[0]);
    }
    Ok(broken)
}

fn grade_sources(args: &[String]) -> Result<grade::Sources, String> {
    let game = game_dir(args)?;
    let build = game_build(&game)?;
    Ok(grade::Sources {
        decompiled: reference_root().join(&build).join("decompiled"),
        vrf_cli: paths::vrf(flag(args, "--vrf")).path,
        game,
    })
}

/// The heroes.vdata key of a hero named any way a person names one (`lash`, `Lash`, `hero_lash`, a model path), read
/// from the game's own hero table. Where that table can't be read the name goes on as given, for the footprint to
/// resolve; a name the table does not hold is a usage error that says which hero was most likely meant.
fn hero_key(arg: &str, args: &[String]) -> Result<String, Stop> {
    let Ok(game) = game_dir(args) else { return Ok(arg.to_string()) };
    match heroes::Heroes::from_game(&game) {
        Ok(t) => t.resolve(arg).map(|h| h.key.clone()).map_err(Stop::Usage),
        Err(_) => Ok(arg.to_string()),
    }
}

fn cmd_heroes(args: &[String]) -> R {
    let game = game_dir(args)?;
    let build = game_build(&game)?;
    let heroes = heroes::Heroes::from_game(&game)?;
    let requested = positional(args);
    let rows: Vec<_> = if requested.is_empty() { heroes.list.iter().collect() }
        else { requested.iter().map(|name| heroes.resolve(name)).collect::<Result<_, _>>()? };
    if json_mode() {
        let entries = jsonout::arr(rows.iter().map(|h| jsonout::Obj::new().str("key", &h.key).str("name", &h.name)
            .str("model", &h.model).bool("playable", h.playable).build()));
        outln!("{}", jsonout::Obj::new().str("schema", "magician.heroes/1").str("build", &build).raw("heroes", entries).build());
    } else {
        for h in rows { say!("{}\t{}\t{}", h.key, h.name, h.model); }
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_footprint(args: &[String]) -> R {
    let p = positional(args);
    let hero = hero_key(p.first().ok_or("footprint <hero>")?, args)?;
    let sources = grade_sources(args)?;
    let fp = grade::footprint::build(&sources, &hero)?;
    let list = flag(args, "--list").is_some() || args.iter().any(|a| a == "--list");
    if json_mode() {
        let abilities = jsonout::arr(fp.abilities.iter().map(|(slot, key)| jsonout::Obj::new().str("slot", slot).str("key", key).build()));
        let groups = jsonout::arr(grade::footprint::summary(&fp).into_iter().map(|((cat, group), n)| jsonout::Obj::new().str("category", cat.label()).str("group", &group).int("files", n as i64).bool("protected", cat.protected()).build()));
        let hero = jsonout::Obj::new().str("key", &fp.hero_key).str("name", &fp.display).int("footprint_files", fp.items.len() as i64).build();
        let mut doc = jsonout::Obj::new().str("schema", "magician.footprint/1").raw("hero", hero).strs("tokens", &fp.tokens).raw("abilities", abilities).raw("groups", groups);
        if list {
            doc = doc.raw("files", jsonout::arr(fp.items.iter().map(|i| jsonout::Obj::new().str("category", i.cat.label()).str("group", &i.group).str("path", &i.path).opt_str("via", fp.attribution.get(&i.path).map(|s| s.as_str())).build())));
        }
        outln!("{}", doc.build());
        return Ok(ExitCode::SUCCESS);
    }
    say!("{} ({}), the words its files carry: {}", fp.display, fp.hero_key, fp.tokens.join(", "));
    for (slot, ab) in &fp.abilities {
        say!("  slot {slot:<22} {ab}");
    }
    let mut last = None;
    for ((cat, group), n) in grade::footprint::summary(&fp) {
        if last != Some(cat) {
            say!("{}{}", cat.label(), if cat.protected() { "  (never ship)" } else { "" });
            last = Some(cat);
        }
        say!("    {group:<36} {n}");
    }
    if list {
        for i in &fp.items {
            let via = fp.attribution.get(&i.path).map(|p| format!("\tvia {p}")).unwrap_or_default();
            say!("{}	{}	{}{via}", i.cat.label(), i.group, i.path);
        }
    }
    say!("{} files", fp.items.len());
    Ok(ExitCode::SUCCESS)
}

/// `magician mesh`, judged at the fair-play limits in force.
fn cmd_mesh(args: &[String]) -> R {
    let game = compare_game(args)?;
    let policy = load_policy(args)?;
    Ok(meshcmd::cmd_mesh(args, &game, &reference_root(), &policy)?)
}

/// `magician rubric`: the criteria, their groups, the effective weights and lines, and the fair-play classes (the
/// policy in force).
fn cmd_rubric(args: &[String]) -> R {
    let p = load_policy(args)?;
    if json_mode() {
        outln!("{}", rubric_json(&p));
        return Ok(ExitCode::SUCCESS);
    }
    say!("Grading rubric {} (policy {}, fingerprint {})", grade::rubric::RULES_VERSION, p.file.as_deref().unwrap_or("built-in"), &p.fingerprint()[..12]);
    say!("A grade names the kind of mod and which of the hero's look, effects and sound it makes its own.");
    say!("Kinds: new character -> Echo; same character, new model -> Costume; Valve's mesh kept -> Variant; no model -> Kit; the hero's weapon alone -> Weapon; not a hero mod -> not graded");
    say!("Criteria:");
    for g in grade::Group::all() {
        for c in grade::CRITERIA.iter().filter(|c| c.group == g) {
            say!("  {:<8} {:<10} {:<22} {}", g.id(), c.id, c.name, c.why);
        }
    }
    say!(
        "A group is named once its weighted coverage reaches {} (groups.covered), reads \"some <group>\" from {} (groups.touched; above nothing), and is left out while Valve's",
        jsonout::num(p.groups.covered),
        jsonout::num(p.groups.touched)
    );
    for a in grade::Archetype::all() {
        let (_, app) = a.surfaces();
        let w: Vec<String> = p.weights(a).iter().map(|(id, w)| format!("{id} {w}{}", if app.contains(&id.as_str()) { "*" } else { "" })).collect();
        say!("{} weights within each group: {}{}", a.id(), w.join(", "), if app.is_empty() { String::new() } else { "  (* counts once the mod touches it)".into() });
    }
    say!("Flags: broken (lint errors that are not fair play, as `magician check` calls it), freeform or fair play not checked (fair play; ranked-safe adds no flag), stale(N) or unproven (freshness)");
    say!("Fair play: never allowable {}; advisory {}; M140 allowable up to {} u worst point and {}% of the visible surface", p.compliance.never.join(" "), p.compliance.advisory.join(" "), jsonout::num(p.m140_limits().0), jsonout::num(100.0 * p.m140_limits().1));
    say!(
        "Fair play is {}; rights are {}",
        if p.enforce { "enforced: its findings are errors, and freeform or fair play not checked blocks the release gate" } else { "lenient (fair_play.enforce = false): its findings are warnings, and freeform or fair play not checked is a warning at the release gate" },
        if p.rights_enforce { "enforced: unreviewed blocks the release gate" } else { "lenient (rights.enforce = false): unreviewed is a warning at the release gate" }
    );
    say!(
        "Release gate: lint errors that are not fair play, Valve's own files, {}not proven on the target build, rights {}",
        if p.enforce { "fair play not checked, freeform, " } else { "" },
        if p.rights_enforce { "not cleared" } else { "denied" }
    );
    Ok(ExitCode::SUCCESS)
}

/// The `policy` object of a grade (`magician.grade/1`), which `policy` and `rubric` repeat under the same names.
fn policy_head(p: &grade::Policy) -> jsonout::Obj {
    jsonout::Obj::new().str("fingerprint", &p.fingerprint()).opt_str("file", p.file.as_deref()).strs("overrides", &p.overrides())
}

/// `rubric --json`: what the text says, one field each.
fn rubric_json(p: &grade::Policy) -> String {
    use jsonout::{arr, num, Obj};
    let criteria = arr(grade::Group::all().into_iter().flat_map(|g| grade::CRITERIA.iter().filter(move |c| c.group == g).map(move |c| Obj::new().str("group", g.id()).str("id", c.id).str("name", c.name).str("why", c.why).build())));
    let kinds = arr(grade::Archetype::all().into_iter().map(|a| {
        let (_, app) = a.surfaces();
        let weights = arr(p.weights(a).iter().map(|(id, w)| Obj::new().str("criterion", id).num("weight", *w).bool("once_touched", app.contains(&id.as_str())).build()));
        Obj::new().str("kind", a.id()).raw("weights", weights).build()
    }));
    let (worst, share) = p.m140_limits();
    let fair_play = Obj::new().bool("enforced", p.enforce).strs("never_allowable", &p.compliance.never).strs("advisory", &p.compliance.advisory).num("m140_max_worst_units", worst).num("m140_max_visible_share", share).build();
    Obj::new()
        .str("schema", "magician.rubric/1")
        .str("rules_version", grade::rubric::RULES_VERSION)
        .raw("policy", policy_head(p).build())
        .raw("groups", Obj::new().raw("covered", num(p.groups.covered)).raw("touched", num(p.groups.touched)).build())
        .raw("criteria", criteria)
        .raw("kinds", kinds)
        .raw("fair_play", fair_play)
        .bool("rights_enforced", p.rights_enforce)
        .build()
}

/// The policy in force: `--policy FILE`, `MAGICIAN_POLICY`, `policy =` in the config file, else the built-in
/// defaults. A policy that names a missing file or does not read is a usage error, never ignored.
fn load_policy(args: &[String]) -> Result<grade::Policy, Stop> {
    let Some(f) = paths::policy(flag(args, "--policy")) else { return Ok(grade::Policy::default()) };
    let text = std::fs::read_to_string(&f.path).map_err(|e| format!("policy {} (from {}): {e}", f.path.display(), f.source))?;
    let name = f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.path.display().to_string());
    grade::policy::parse(&text, &name).map_err(|e| Stop::Usage(format!("policy {} (from {}): {e}", f.path.display(), f.source)))
}

/// `magician policy`: every judgement value in force, where each came from, and the fingerprint a grade records.
fn cmd_policy(args: &[String]) -> R {
    let p = load_policy(args)?;
    if json_mode() {
        let found = paths::policy(flag(args, "--policy"));
        let entries = jsonout::arr(p.entries().into_iter().map(|(k, v, src)| jsonout::Obj::new().str("key", &k).str("value", &v).str("source", &src).build()));
        let doc = jsonout::Obj::new().str("schema", "magician.policy/1").raw("policy", policy_head(&p).build());
        let source = found.as_ref().map_or("built-in", |f| f.source.as_str());
        outln!("{}", doc.str("source", source).opt_str("path", found.as_ref().map(|f| f.path.display().to_string()).as_deref()).raw("entries", entries).build());
        return Ok(ExitCode::SUCCESS);
    }
    match paths::policy(flag(args, "--policy")) {
        Some(f) => say!("policy\t{}\t{}", f.path.display(), f.source),
        None => say!("policy\t-\tbuilt-in (no --policy, MAGICIAN_POLICY or `policy =` in the config file)"),
    }
    say!("fingerprint\t{}\t{}", p.fingerprint(), if p.overrides().is_empty() { "the defaults".to_string() } else { format!("{} key(s) moved: {}", p.overrides().len(), p.overrides().join(", ")) });
    for (k, v, src) in p.entries() {
        say!("{k}\t{v}\t{src}");
    }
    Ok(ExitCode::SUCCESS)
}

/// A pak's slot number for "the lower pak number wins": pak06 before pak12; any other name after them, in given order.
/// The allowances a grade honours: every `--allow FILE` and the `magician.allow` of every `--addon-root DIR`; with
/// neither, the mod's own files found from its `mod.toml` (`paths::mod_allowances`). Returns the allowances and one
/// line per file read (name, SHA-256, where it was found) for the record, or one line saying none was found and where
/// the grade looked, which is also said on stderr: a grade without its allowances can read freeform for a reason the
/// author already wrote down.
fn grade_allowances(args: &[String], toml: Option<(&Path, &str)>) -> Result<(Vec<lint::allow::Allowance>, Vec<String>), String> {
    let mut files: Vec<paths::Found> = flags(args, "--allow").into_iter().map(|p| paths::Found { path: PathBuf::from(p), source: "--allow".into() }).collect();
    let roots = flags(args, "--addon-root");
    files.extend(roots.iter().map(|r| PathBuf::from(r).join("magician.allow")).filter(|p| p.exists()).map(|path| paths::Found { path, source: "--addon-root".into() }));
    let mut looked: Vec<String> = Vec::new();
    if files.is_empty() && roots.is_empty() {
        if let Some((p, text)) = toml {
            let csdk = paths::csdk(flag(args, "--csdk")).ok().map(|f| f.path);
            let (found, places) = paths::mod_allowances(p, text, csdk.as_deref());
            files = found;
            looked = places.iter().map(|l| l.display().to_string()).collect();
            if csdk.is_none() {
                looked.push("no CSDK configured, so no CSDK addon".into());
            }
        }
    } else if files.is_empty() {
        looked = roots.iter().map(|r| PathBuf::from(r).join("magician.allow").display().to_string()).collect();
    }
    let mut all = Vec::new();
    let mut names = Vec::new();
    for f in files {
        let p = &f.path;
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let a = lint::allow::parse(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        say!("allowances: {} from {} ({})", a.len(), p.display(), f.source);
        names.push(format!("allowances {} (sha256 {}, {})", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), &grade::sha256::hex(text.as_bytes())[..12], f.source));
        all.extend(a);
    }
    if names.is_empty() {
        let why = if looked.is_empty() { "no --allow, --addon-root or --mod".to_string() } else { format!("looked in {}", looked.join("; ")) };
        errln!("magician: note: no allowance file, so every finding counts ({why}); pass --allow FILE if the mod has one");
        names.push(if toml.is_some() { "allowances: none found beside the mod.toml or in its CSDK addon".to_string() } else { "allowances: none given".to_string() });
    }
    Ok((all, names))
}

/// The commit the mod's sources (the folder of its mod.toml) are at, when that folder is a git checkout.
fn source_commit(toml: &Path) -> Option<String> {
    let dir = toml.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let o = std::process::Command::new("git").arg("-C").arg(dir).args(["rev-parse", "HEAD"]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// SHA-256 of the baseline the grade judged against (its canonical text) and the build's rig sidecar, when there is one.
fn baseline_fingerprint(base: &Baseline) -> Result<String, String> {
    let mut h = grade::sha256::Sha256::new();
    let mut text = Vec::new();
    base.write(&mut text).map_err(|e| e.to_string())?;
    h.update(&text);
    if let Ok(rig) = std::fs::read(patchday::rig_path(&reference_root(), &base.build)) {
        h.update(&rig);
    }
    Ok(h.hex())
}

fn findings_identity(base: &Baseline, policy: &grade::Policy, pak: &Path, sources: Option<&std::collections::HashSet<String>>) -> Result<String, String> {
    let mut h = grade::sha256::Sha256::new();
    let pak_sha = grade::sha256::file(pak).map_err(|e| format!("{}: {e}", pak.display()))?;
    let stamp = update::Release::this_build();
    h.update(format!("{}\n{}\n{}\n{}\n{}\n{}\n", cli::version(), stamp.lint_fingerprint.as_deref().unwrap_or(""), name_for_json(pak), pak_sha, baseline_fingerprint(base)?, policy.fingerprint()).as_bytes());
    for name in ["users.tsv", "bone_users.tsv", "attachment_users.tsv", "particle_classes.tsv", "material_params.tsv", "effect_files.tsv"] {
        let p = users_index_path(&base.build).with_file_name(name);
        match grade::sha256::file(&p) {
            Ok(s) => h.update(s.as_bytes()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => h.update(b"-"),
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    if let Some(sources) = sources {
        h.update(b"\0sources\0");
        let mut sorted: Vec<_> = sources.iter().collect();
        sorted.sort_unstable();
        for path in sorted {
            h.update(&(path.len() as u64).to_le_bytes());
            h.update(path.as_bytes());
        }
    }
    Ok(h.hex())
}

/// `magician grade`: what one mod (every pak it ships) makes its own of the hero, identity, broken, fair play,
/// freshness, rights and the release gate, as a label and a record. Exit 0 whatever the grade (it is information); with `--gate`, exit 1 when the
/// release gate has a blocker.
fn cmd_grade(args: &[String]) -> R {
    let g = grade_run(args)?;
    if json_mode() {
        outln!("{}", g.json);
    } else {
        out!("{}", g.text);
    }
    let gate = args.iter().any(|a| a == "--gate");
    Ok(if gate && !g.gate_passes { ExitCode::from(cli::BROKEN) } else { ExitCode::SUCCESS })
}

/// A grade, as the commands that report one (`grade`, `check`) read it.
pub(crate) struct GradeOut {
    pub text: String,
    pub json: String,
    pub label: String,
    pub gate_passes: bool,
    /// Lint errors that are not fair play: the grade's `broken` flag, and check's verdict.
    pub broken: bool,
    pub blockers: Vec<String>,
    pub hero: String,
    pub fair_play: &'static str,
    /// Fair-play findings an allowance of the mod's own accepts.
    pub fair_accepted: usize,
    pub lint_errors: usize,
    pub lint_warnings: usize,
    pub lint_allowed: usize,
    /// Allowances no pak of the mod used: each as lint words it (`line N: CODE path 'match'`).
    pub lint_stale: Vec<String>,
    pub lint_depth: &'static str,
    /// The run's findings that no allowance accepted, fair play's included, at the severity the policy gives them.
    pub kept: Vec<lint::Finding>,
}

/// `grade`'s work, without printing the record (`--record-out` is still written).
pub(crate) fn grade_run(args: &[String]) -> Result<GradeOut, Stop> {
    let usage = "grade <pak>... [--hero HERO | --mod mod.toml] [--target BUILD] [--light | --findings FILE] [--allow FILE]... [--addon-root DIR]... [--scene-root DIR]... [--gate] [--json]";
    let policy = load_policy(args)?;
    let paks: Vec<PathBuf> = positional(args).iter().map(PathBuf::from).collect();
    if paks.is_empty() {
        return Err(usage.into());
    }
    let toml_path = flag(args, "--mod").map(manifest::at);
    let toml = toml_path.as_deref().map(manifest::open).transpose()?;
    let t = toml.as_deref().unwrap_or("");
    let hero = match flag(args, "--hero").or_else(|| grade::manifest::string(t, "mod", "hero")) {
        Some(h) => h,
        // A mod.toml with no hero is a mod for no hero: say what it is, and what does judge it.
        None if toml.is_some() => {
            return Err(Stop::Usage(format!("not graded: {}; `magician check` and `magician lint` judge it", checkcmd::no_hero_why(&paks))));
        }
        None => return Err("--hero <hero> is required (or a --mod whose [mod] hero names it)".into()),
    };
    let hero = hero_key(&hero, args)?;
    let rights = grade::record::Rights::parse(grade::manifest::string(t, "rights", "state").as_deref())?;

    // Every pak of the mod as one: where two ship a path, the lower pak number wins, as in game.
    let view = resources::View::open(&paks)?;
    let files = view.files;
    let shadowed = view.shadowed;
    let mut pak_records = Vec::new();
    for a in &view.archives {
        pak_records.push(grade::record::Pak { name: a.name.clone(), sha256: grade::sha256::file(&a.path).map_err(|e| format!("{}: {e}", a.path.display()))?, files: a.len });
    }
    let first_name = pak_records.first().map(|p| p.name.clone()).unwrap_or_default();
    let base = load_base(args)?;
    let target = flag(args, "--target").unwrap_or_else(|| base.build.clone());
    if target.is_empty() || !target.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Stop::Usage(format!("--target {target}: a Deadlock build is a number, such as {}", base.build)));
    }
    let originals = original_refs(&files, args)?;
    let game = game_dir(args)?;
    let valve_game = gamefiles::GameFiles::open(&game, None);

    // The lint the grade judges: the release's own run when it hands one over (`--findings`), else a run made here,
    // deep unless `--light` (fair play then stays unknown for a model: the mesh rules did not run).
    let (findings, depth, lint_source) = match flag(args, "--findings") {
        Some(ff) => {
            if paks.len() > 1 {
                return Err("--findings is one pak's lint run; to grade several paks, let grade lint them together".into());
            }
            let text = std::fs::read_to_string(&ff).map_err(|e| format!("{ff}: {e}"))?;
            let identity = findings_identity(&base, &policy, &paks[0], content_trees(args)?.as_ref())?;
            let (d, f) = lint::report::read_bound(&text, &base.build, &identity).map_err(|e| format!("{ff}: {e}"))?;
            let name = Path::new(&ff).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            (f, d, format!("the release's own run, {name}"))
        }
        None => {
            let deep = !args.iter().any(|a| a == "--light");
            let mut gf = game_files(args, &base.build)?;
            gf.addon_sources = content_trees(args)?;
            let mut f: Vec<_> = view.archives.iter().flat_map(|a| a.diagnostics.iter().cloned()).collect();
            f.extend(lint::lint_resources(&Input { vpk_name: first_name.clone(), files: files.clone(), base: Some(&base), built_against: None, original_refs: &originals, game: Some(&gf), deep, fair_play: &policy.fair_play }));
            grade::compliance::set_severities(&mut f, &policy);
            (f, lint::report::Depth::from_flag(deep), "linted here".to_string())
        }
    };
    let (allowances, allow_names) = grade_allowances(args, toml_path.as_deref().zip(toml.as_deref()))?;
    let lf = grade::lintfacts::lint_facts(findings.clone(), &allowances, depth);
    let applied = lint::allow::apply(findings.clone(), &allowances, matches!(depth, lint::report::Depth::Deep), None);
    let (kept, stale) = (applied.kept, applied.stale);

    // What the grade credits: every path, less files byte-identical to Valve's at the same path (they change nothing).
    let valve_files = valves_own(&files, &base);
    let paths: std::collections::BTreeSet<String> = files.iter().map(|f| f.path.clone()).filter(|p| !valve_files.contains(p)).collect();
    let by_path: std::collections::HashMap<&str, &ModFile> = files.iter().map(|f| (f.path.as_str(), f)).collect();

    let sources = grade_sources(args)?;
    let fp = grade::footprint::build(&sources, &hero)?;
    // UI scenes are separate map VPKs: looked for beside each pak (`<dir>/maps/ui/...`, where `release` leaves them)
    // and under every `--scene-root`. Only a scene with entities of its own counts.
    let mut scene_roots: Vec<PathBuf> = flags(args, "--scene-root").into_iter().map(PathBuf::from).collect();
    if let Some(p) = scene_roots.iter().find(|p| !p.is_dir()) {
        return Err(Stop::Usage(format!("--scene-root {}: no such folder", p.display())));
    }
    for p in &paks {
        if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            if !scene_roots.contains(&d.to_path_buf()) {
                scene_roots.push(d.to_path_buf());
            }
        }
    }
    let game_citadel = game.join("citadel");
    let scene_list: Vec<String> = fp.by_cat(grade::footprint::Cat::Scene).map(|i| i.path.clone()).collect();
    let scene_maps = grade::evidence::carried_scenes(&scene_list, &scene_roots, &|rel| vpk::Vpk::open(game_citadel.join(rel)).ok(), &mut |m| say!("{m}"))?;
    let core = fp.hero_model().unwrap_or_default().to_string();
    let ours_model = by_path.get(core.as_str()).filter(|_| paths.contains(&core)).map(|f| f.data.clone());
    let valve_model = lint::Game::read(&valve_game, &core);
    let model_materials = ours_model.as_deref().map(|m| grade::evidence::model_materials(m, &paths)).unwrap_or_default();
    let declared_material = grade::manifest::string(t, "target", "material").map(|p| lint::deep::compiled(&p.replace('\\', "/")).to_ascii_lowercase());
    let effective_model = ours_model.as_deref().or(valve_model.as_deref());
    let part_material = declared_material.as_ref().filter(|p| paths.contains(*p) && effective_model
        .and_then(|data| mesh::parse(data).ok()).is_some_and(|model| model.surfaces(0).0.iter()
            .any(|s| lint::deep::compiled(&s.material).eq_ignore_ascii_case(p)))).cloned();

    // Identity: what kind of mod this is.
    let portrait: Vec<&grade::Item> = fp.by_cat(grade::footprint::Cat::UiArt).filter(|i| i.group == "ui" && !i.path.contains("/hero_names/") && !i.path.contains("/guns/")).collect();
    let loc: Vec<(String, String)> = files.iter().filter(|f| f.path.starts_with("resource/localization/") && f.path.ends_with(".txt")).map(|f| (f.path.clone(), String::from_utf8_lossy(&f.data).into_owned())).collect();
    let declared_name = grade::manifest::string(t, "identity", "name").or_else(|| grade::manifest::string(t, "mod", "name"));
    let rename = grade::evidence::renamed(&fp.hero_key, &fp.display, &fp.name_art, &paths, &loc, declared_name.as_deref());
    let signals = grade::identity::Signals {
        model_replaced: ours_model.is_some(),
        geometry: match (&ours_model, &valve_model) {
            (Some(o), Some(v)) => Some(grade::evidence::compare_models(o, v)),
            _ => None,
        },
        renamed: rename.0,
        rename_notes: rename.1,
        portrait: (portrait.iter().filter(|i| paths.contains(&i.path)).count(), portrait.len()),
        voice_declared: grade::manifest::string(t, "identity", "voice").as_deref() == Some("new"),
        materials_replaced: fp.by_cat(grade::footprint::Cat::Materials).any(|i| paths.contains(&i.path)),
        touches_hero: fp.items.iter().any(|i| paths.contains(&i.path)) || paths.iter().any(|p| fp.tokens.iter().any(|t| grade::footprint::has_token(p, t))),
        other_kind: grade::identity::other_kind(paths.iter()),
        weapon_declared: grade::manifest::string(t, "mod", "kind").as_deref() == Some("weapon"),
        beyond_weapon: grade::identity::beyond_weapon(&fp, &paths),
    };
    let mut identity = grade::identity::decide(&signals, &policy);
    if let Some(part) = &part_material {
        identity.evidence.push(("declared_part", format!("[target] material {part}: changed and drawn by the effective hero model")));
    } else if signals.weapon_declared || declared_material.is_some() {
        identity.evidence.push(("declared_part", match declared_material {
            Some(part) => format!("[target] material {part}: a change on a visible draw could not be established"),
            None => "weapon is the declared role; [target] material can identify the draw to verify".into(),
        }));
    }
    let material_slots = match (identity.kind, &valve_model) {
        (grade::identity::Kind::SameModel, Some(v)) => grade::evidence::material_slots(v, ours_model.as_deref(), &paths).ok(),
        _ => None,
    };

    // Fair play, from the same run.
    let fair_play = grade::compliance::judge(&findings, &allowances, depth, applicable(&files, &base), &policy);
    let facts = grade::ModFacts {
        model_anim_changed: model_anim_changed(&files, args).unwrap_or(false),
        paths,
        model_materials,
        scene_maps: scene_maps.clone(),
        dropped_deps: lf.dropped_deps,
        material_slots,
        part_material,
    };
    // Freshness is asked of these paks' bytes: the builds a recorded proof holds every one of them on (proofs.rs).
    let freshness = match toml_path.as_ref() {
        Some(p) => {
            let ledger = proofs::Ledger::for_toml(p)?;
            for problem in &ledger.problems {
                errln!("magician: note: {}: {problem} (the line counts for nothing)", ledger.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
            }
            let ctx = modctx::ModCtx::load(p, "--mod")?;
            let ids = paks.iter().map(|path| proofs::named(path, &ctx.owner_for(path, Some(&game))?))
                .collect::<Result<Vec<_>, _>>()?;
            let effective = ledger.has_effective().then(|| proofs::effective_for_paths(&paks, Some(&game), Some(&hero))).transpose()?;
            let b = proofs::Binding::for_effective(&ledger, &grade::manifest::proven(t), &ids, effective.as_ref().map(|e| e.digest.as_str()));
            grade::record::Freshness { beside: b.beside.iter().filter_map(|v| v.parse().ok()).collect(), ..grade::record::Freshness::bound(&b.bound, &b.unbound(), &target) }
        }
        None => grade::record::Freshness::new(&[], &target),
    };
    let mut evidence: Vec<String> = grade::manifest::list(t, "proven", "evidence");
    evidence.extend(scene_maps.iter().map(|s| format!("scene {s}")));
    let record = grade::record::build(grade::record::Inputs {
        toolchain: cli::version(),
        build: base.build.clone(),
        baseline_fingerprint: baseline_fingerprint(&base)?,
        policy: &policy,
        slug: grade::manifest::string(t, "mod", "slug"),
        name: grade::manifest::string(t, "mod", "name"),
        source_commit: toml_path.as_deref().and_then(source_commit),
        paks: pak_records,
        footprint: &fp,
        facts,
        lint: &lf,
        lint_source,
        fair_play,
        identity,
        valve_files,
        shadowed,
        freshness,
        rights,
        rights_notes: grade::manifest::string(t, "rights", "notes").or_else(|| grade::manifest::string(t, "rights", "policy")).unwrap_or_default(),
        allowance_files: allow_names,
        evidence,
    });
    if let Some(out) = flag(args, "--record-out") {
        write_output("--record-out", &out, &format!("{}\n", record.json()))?;
    }
    Ok(GradeOut {
        text: record.text(&style::mark),
        json: record.json(),
        label: record.label.clone(),
        gate_passes: record.gate_passes(),
        broken: record.broken(),
        blockers: record.blockers.clone(),
        hero: record.i.footprint.display.clone(),
        fair_play: record.i.fair_play.state.id(),
        fair_accepted: record.i.fair_play.allowances.len(),
        lint_errors: record.i.lint.errors,
        lint_warnings: record.i.lint.warnings,
        lint_allowed: record.i.lint.allowed_by_code.values().sum(),
        lint_stale: stale.iter().map(|a| format!("line {}: {} {} '{}'", a.line, a.code, a.path, a.needle)).collect(),
        lint_depth: record.i.lint.depth.label(),
        kept,
    })
}

/// Compare the ANIM/ASEQ blocks of every hero model in the mod with Valve's original. The select,
/// shop and postgame poses and the deaths live there as legacy sequences.
fn model_anim_changed(files: &[ModFile], args: &[String]) -> Result<bool, String> {
    let game = game_dir(args)?;
    let pak_path = game.join("citadel").join("pak01_dir.vpk");
    let pak = vpk::Vpk::open_shared(&pak_path).map_err(|e| format!("{}: {e}", pak_path.display()))?;
    let blocks = |data: &[u8]| -> Vec<Vec<u8>> {
        resource::parse(data)
            .map(|r| r.blocks.iter().filter(|b| &b.tag == b"ANIM" || &b.tag == b"ASEQ").map(|b| data[b.offset..b.offset + b.size].to_vec()).collect())
            .unwrap_or_default()
    };
    for f in files.iter().filter(|f| f.path.ends_with(".vmdl_c")) {
        let Some(orig) = pak.find(&f.path) else { continue };
        let a = blocks(&f.data);
        let b = blocks(&pak.read(orig).map_err(|x| x.to_string())?);
        if !a.is_empty() && a != b {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Every value of a repeatable flag (`--with a --with b`).
fn flags(args: &[String], name: &str) -> Vec<String> {
    args.windows(2).filter(|w| w[0] == name).map(|w| w[1].clone()).collect()
}

/// `--no-wait` fails at once when another build holds the addon; `--lock-timeout SECS` bounds the wait (default 1800).
fn lock_options(args: &[String]) -> Result<lock::Options, String> {
    let mut o = lock::Options::default();
    o.no_wait = args.iter().any(|a| a == "--no-wait");
    if let Some(t) = flag(args, "--lock-timeout") {
        o.timeout = std::time::Duration::from_secs(t.parse().map_err(|_| format!("--lock-timeout wants seconds, got {t}"))?);
    }
    Ok(o)
}

struct Built {
    package: build::Package,
    content: PathBuf,
    signed: markcmd::SignedNow,
}

/// Why an addon's sources can't be found: the CSDK is not where it was said to be, or it has no such addon.
pub(crate) fn no_addon(csdk: &Path, addon: &str) -> String {
    if !csdk.join("content").is_dir() {
        return format!("{} is not a CSDK: it has no content/ folder (--csdk, MAGICIAN_CSDK or `csdk =` in the config file says where it is)", csdk.display());
    }
    let at = csdk.join("content").join("citadel_addons").join(addon).display().to_string();
    let link = if cfg!(windows) { format!("mklink /J \"{at}\" \"<your mod folder>\\addon\"") } else { format!("ln -s \"<your mod folder>/addon\" \"{at}\"") };
    format!("no addon {addon} in the CSDK: {at} is not there. Link your mod's addon folder to it once: {link}")
}

/// Compile one CSDK addon (unless `--no-compile`) and choose what ships. See `build.rs` for the rules.
/// `explicit_bin` is `--bin`, honoured only for a single-addon build: a release compiles several addons, and each
/// gets its own compiler from its `.magician-compiler` marker or from its clips (build::choose_bin).
/// `sign` is a release's signing, with whether this is the release's own addon: under the addon's lock, before its
/// sources are read.
fn compile_addon(addon: &str, args: &[String], compile: bool, explicit_bin: Option<&str>, sign: Option<(&markcmd::ReleaseSigning, bool)>, facts: &mut build::Facts) -> Result<Built, Stop> {
    paths::addon_name(addon)?;
    let csdk = paths::csdk(flag(args, "--csdk"))?.path;
    let content = csdk.join("content").join("citadel_addons").join(addon);
    let game_out = csdk.join("game").join("citadel_addons").join(addon);
    if !content.is_dir() {
        return Err(no_addon(&csdk, addon).into());
    }
    // One run at a time per addon: the compiler writes into game_out and packaging reads it back.
    let _lock = lock::acquire(
        &game_out,
        &format!("magician {} {addon}", std::env::args().nth(1).unwrap_or_default()),
        &lock_options(args)?,
        &mut |m| say!("{addon}: {m}"),
    )?;
    let signed = match sign {
        Some((s, own)) if compile => s.sign(addon, &content, own)?,
        Some((s, _)) => s.check_compiled(addon, &content).map(|()| markcmd::SignedNow::default())?,
        None => markcmd::SignedNow::default(),
    };
    let mut rels = Vec::new();
    build::rel_files(&content, &content, &mut rels).map_err(|e| format!("{}: {e}", content.display()))?;
    let marker = std::fs::read_to_string(content.join(build::COMPILER_MARKER))
        .ok()
        .and_then(|t| t.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string));
    let needs = build::needs_nm(&content, &rels);
    let (bin, why) = build::choose_bin(&csdk.join("game").join("bin"), explicit_bin, marker.as_deref(), needs.as_ref())
        .map_err(|e| format!("{addon}: {e}"))?;
    facts.compiler = Some((bin.display().to_string(), why.to_string()));
    let rc = bin.join("resourcecompiler.exe");
    if compile
        && !rc.is_file() {
            return Err(format!("{addon}: no compiler at {} ({why})", rc.display()).into());
        }
    say!("{addon}: compiler {} ({why}){}", bin.display(), if compile { "" } else { ", not run (--no-compile)" });
    if compile {
        // which kit this is, so a log says what compiled it; CSDK 12 is described from the community's pages only
        let kit = csdk::describe(&csdk);
        let note = match kit.version {
            csdk::Version::V13 => String::new(),
            csdk::Version::V12 => ": its compiler has not been compared with CSDK 13's here; lint the pak and look at it in game".into(),
            csdk::Version::Unknown => format!(" ({}): `magician csdk` says what was found", kit.version_from),
        };
        say!("{addon}: {}, {}{}{note}", kit.version.label(), kit.version.base(), kit.game_build.as_ref().map(|b| format!(", game files from build {b}")).unwrap_or_default());
        facts.kit = Some((kit.version.label().to_string(), kit.version.base().to_string(), kit.game_build.clone()));
    }
    let sources = build::classify(&rels);
    // Nothing changed since the last good compile (same sources, same compiler, same outputs): resourcecompiler
    // would spend ~10 s starting up to report "up to date", so it isn't started. `--force-compile` runs it anyway.
    // build's own files live outside the game folder the CSDK launcher packs (build::STATE_DIR); an older build's are cleared
    let state = build::state_dir(&csdk, addon);
    for f in build::LEGACY_ROOT_FILES {
        let _ = std::fs::remove_file(game_out.join(f));
    }
    let stamp_path = state.join(build::BUILD_STAMP);
    let stamp_io = |e: std::io::Error| format!("{addon}: build fingerprint: {e}");
    let source_fp = if compile { build::tree_fingerprint(&content, &rels, "").map_err(stamp_io)? } else { String::new() };
    let compiler_fp = if compile { build::compiler_id(&rc).map_err(stamp_io)? } else { String::new() };
    let stale_reason = if !compile {
        None
    } else if args.iter().any(|a| a == "--force-compile") {
        Some("--force-compile was given")
    } else if let Ok(stamp) = std::fs::read_to_string(&stamp_path) {
        let fields: Vec<_> = stamp.split_whitespace().collect();
        match fields.as_slice() {
            ["3", previous, _, _] if *previous != source_fp => Some("source content changed"),
            ["3", _, previous, _] if *previous != compiler_fp => Some("the compiler executable or one of its libraries changed"),
            ["3", _, _, previous] => {
                let outs = build::compiled_outputs(&game_out);
                let intact = !outs.is_empty() && build::tree_fingerprint(&game_out, &outs, "").is_ok_and(|actual| actual == *previous);
                if intact { None } else { Some("compiled output changed or is missing") }
            }
            _ => Some("the cached fingerprint predates content tracking"),
        }
    } else {
        Some("there is no completed build fingerprint")
    };
    let up_to_date = compile && stale_reason.is_none();
    facts.why = stale_reason.map(str::to_string);
    if up_to_date {
        if let Ok(stamp) = std::fs::read_to_string(&stamp_path) {
            facts.fingerprint = stamp.split_whitespace().nth(3).map(|out| (source_fp.clone(), compiler_fp.clone(), out.to_string()));
        }
        say!("compiled {addon}: up to date, source, compiler and compiled output contents match the last compile (--force-compile runs it)");
    }
    if compile && !up_to_date {
        if let Some(reason) = stale_reason { say!("{addon}: recompiling because {reason}"); }
        // A UTF-8 BOM makes resourcecompiler reject a text source. Refuse rather than strip: the sources belong to
        // the departments (often mid-edit by another tool), the build never writes into them, and a silent fix
        // would hide the editor setting that keeps adding the BOM.
        let boms = build::bom_sources(&content, &rels);
        if !boms.is_empty() {
            for b in &boms {
                say!("  BOM: {}", content.join(build::native(b)).display());
            }
            facts.boms = boms.clone();
            return Err(Stop::Broken(format!(
                "{} source file(s) start with a UTF-8 byte-order mark, which resourcecompiler rejects (\"Expecting a .vtex file\"). \
                 Re-save without one: [IO.File]::WriteAllText(path, text) in Windows PowerShell, or Set-Content -Encoding utf8NoBOM \
                 in PowerShell 7; never Set-Content -Encoding utf8 in Windows PowerShell 5.1",
                boms.len()
            )));
        }
        // Valve's compiler is a Windows program: elsewhere it runs under Wine (paths::wine), or the build says what
        // is missing before it starts anything
        let wine = paths::wine().map_err(|e| Stop::Usage(format!("{addon}: {e}")))?.map(|(w, p)| (w.path, p.path));
        if let Some((w, p)) = &wine {
            // Wine makes the prefix on first use, but only inside a folder that is there
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            say!("{addon}: resourcecompiler.exe runs under Wine: {} (prefix {})", w.display(), p.display());
        }
        let started = std::time::Instant::now();
        facts.ran = true;
        std::fs::create_dir_all(&game_out).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&state).map_err(|e| format!("{}: {e}", state.display()))?;
        let log_path = state.join("magician_build.log");
        facts.log = Some(log_path.display().to_string());
        let mut log = std::fs::File::create(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
        let generated = build::GeneratedImageList::create(&content, &game_out, &sources).map_err(|e| format!("{addon}: temporary image list: {e}"))?;
        let paths: Vec<PathBuf> = sources.roots.iter().map(|r| content.join(build::native(r)))
            .chain(generated.iter().map(|input| input.source.clone())).collect();
        let (skels, rest): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vnmskel")));
        // model documents with distance fields compile against the gameinfo that allows them (build::distance_field_game)
        let dstf: Vec<PathBuf> = build::needs_distance_fields(&content, &sources.roots).iter().map(|r| content.join(build::native(r))).collect();
        let dstf_game = if dstf.is_empty() { None } else { build::distance_field_game(&csdk).map_err(|e| format!("{addon}: {e}"))? };
        facts.distance_documents = dstf.len();
        facts.distance_game = dstf_game.as_ref().map(|g| g.display().to_string());
        if let Some(g) = &dstf_game {
            say!("{addon}: {} model document(s) with distance fields compile with -game {}", dstf.len(), g.display());
        }
        // a document that replaces a Valve model with distance fields and asks for none: said now, not only by M142
        if let Ok(pak) = game_dir(args).and_then(|g| vpk::Vpk::open(g.join("citadel").join("pak01_dir.vpk")).map_err(|e| e.to_string())) {
            let valve = |p: &str| pak.find(p).and_then(|e| pak.read(e).ok());
            for (rel, n) in build::distance_fields_left_out(&content, &sources.roots, &valve) {
                facts.distance_dropped.push((rel.clone(), n));
                say!(
                    "{addon}: note: {rel} has no DistanceFieldList, and Valve's model at this path carries {n} distance field(s): the build drops them and the model loses their occlusion (M142). Put one back in the document (docs/reference/engine.md, the compiler, \"Distance fields\"); this build then compiles it against a gameinfo that allows it"
                );
            }
        }
        let (dstf, rest): (Vec<PathBuf>, Vec<PathBuf>) = rest.into_iter().partition(|p| dstf_game.is_some() && dstf.contains(p));
        let mut summary = build::CompileSummary::default();
        let mut result = Ok(());
        let plain = [skels].into_iter().filter(|b| !b.is_empty()).chain(build::batches(&rest)).map(|b| (b, None));
        let with_fields = build::batches(&dstf).into_iter().map(|b| (b, dstf_game.as_deref()));
        for (batch, game) in plain.chain(with_fields) {
            if let Err(e) = build::compile_batch(&rc, wine.as_ref(), &batch, game, &mut log, &mut summary) {
                result = Err(e);
                break;
            }
        }
        let source_count = sources.roots.len() + usize::from(generated.is_some());
        drop(generated);
        facts.sources = source_count;
        facts.inputs = sources.inputs;
        facts.ignored = sources.ignored.iter().map(|(e, n)| (e.clone(), *n)).collect();
        facts.seconds = started.elapsed().as_secs_f64();
        facts.summary = summary.clone();
        result?;
        let ignored: Vec<String> = sources.ignored.iter().map(|(e, n)| format!("{n} .{e}")).collect();
        say!(
            "compiled {addon} in {:.0}s: {} source(s) given to resourcecompiler ({} compiled, {} up to date, {} failed); {} input(s) compiled through them; not sources: {}",
            started.elapsed().as_secs_f64(),
            source_count,
            summary.compiled,
            summary.skipped,
            summary.failed,
            sources.inputs,
            if ignored.is_empty() { "none".into() } else { ignored.join(", ") }
        );
        if summary.warnings > 0 {
            say!("  {} compiler warning(s); full log {}", summary.warnings, log_path.display());
        }
        if summary.hung_killed > 0 {
            say!("  resourcecompiler hung after its summary {} time(s) and was ended (known CSDK exit hang)", summary.hung_killed);
        }
        if summary.failed > 0 || !summary.errors.is_empty() {
            say!("  resourcecompiler errors ({}):", summary.errors.len());
            for e in summary.errors.iter().take(30) {
                say!("    {e}");
            }
            if summary.errors.len() > 30 {
                say!("    ... {} more in the log", summary.errors.len() - 30);
            }
            let _ = std::fs::remove_file(&stamp_path);
            return Err(Stop::Broken(format!("{} file(s) failed to compile; log {}", summary.failed.max(1), log_path.display())));
        }
        let outs = build::compiled_outputs(&game_out);
        let out_fp = build::tree_fingerprint(&game_out, &outs, "").map_err(stamp_io)?;
        let current = build::tree_fingerprint(&content, &rels, "").map_err(stamp_io)?;
        if current != source_fp {
            return Err(Stop::Refused(format!("{addon}: source content changed during compilation; compile again before packaging")));
        }
        install::write_atomic(&stamp_path, format!("3 {source_fp} {compiler_fp} {out_fp}\n").as_bytes()).map_err(stamp_io)?;
        facts.fingerprint = Some((source_fp.clone(), compiler_fp.clone(), out_fp));
    }
    // A live output naming a leftover whose source was deleted fails here, unless the game ships that path
    // (then the reference falls back to Valve's file and the leftover is just left out).
    let base = load_base(args)?;
    let mut package = build::package_with(&game_out, &sources, &|p| base.contains(p)).map_err(|e| format!("{addon}: {e}"))?;
    // Console configs ship byte for byte (no compiler involved); a BOM would reach `exec` as junk on line 1.
    for v in &sources.verbatim {
        let data = std::fs::read(content.join(build::native(v))).map_err(|e| format!("{v}: {e}"))?;
        if build::has_bom(&data) {
            return Err(Stop::Broken(format!("{v} starts with a UTF-8 byte-order mark; re-save it without one")));
        }
        package.files.push((v.to_ascii_lowercase(), data));
    }
    // `magician.exclude`: path prefixes (one per line, `#` comments) that ship in another pak. They are compiled and
    // linted like everything else but left out of this pak, so a path never lives in two paks (the lower pak
    // number wins in game, and a later release of this pak could mask or regress the other's copy).
    let excl = excluded_prefixes(&content);
    if !excl.is_empty() {
        let (gone, kept): (Vec<_>, Vec<_>) = package.files.into_iter().partition(|(p, _)| excl.iter().any(|x| p.starts_with(x.as_str())));
        package.files = kept;
        if !gone.is_empty() {
            package
                .left_out
                .entry("excluded by magician.exclude (ship in another pak)")
                .or_default()
                .extend(gone.into_iter().map(|(p, _)| p));
        }
    }
    Ok(Built { package, content, signed })
}

/// The path prefixes in an addon's `magician.exclude`, lowercased with forward slashes.
fn excluded_prefixes(content: &Path) -> Vec<String> {
    std::fs::read_to_string(content.join("magician.exclude")).map(|t| exclude_lines(&t)).unwrap_or_default()
}

/// The path prefixes of a `magician.exclude` text: one per line, `#` comments, `\` read as `/`, lowercase.
fn exclude_lines(t: &str) -> Vec<String> {
    // a BOM (Windows PowerShell's Set-Content writes one) is not part of the first prefix
    t.trim_start_matches('\u{feff}').lines().map(|l| l.split('#').next().unwrap_or("").trim().replace('\\', "/").to_ascii_lowercase()).filter(|l| !l.is_empty()).collect()
}

fn print_left_out(left: &std::collections::BTreeMap<&'static str, Vec<String>>) {
    for (why, list) in left {
        let shown: Vec<&str> = list.iter().take(4).map(String::as_str).collect();
        say!("  left out {} {why}: {}{}", list.len(), shown.join(", "), if list.len() > 4 { ", ..." } else { "" });
    }
}

/// Compile a CSDK content addon and package the result.
/// Sources live in `<csdk>/content/citadel_addons/<addon>/`; resourcecompiler writes to
/// `<csdk>/game/citadel_addons/<addon>/`. Only real sources are compiled, and only outputs that map back
/// to a live source ship; build-only outputs and stale outputs are listed and left out (build.rs).
fn cmd_build(args: &[String]) -> R {
    let p = positional(args);
    let addon = p.first().ok_or("build <addon> <out/pakNN_dir.vpk>")?;
    let out = PathBuf::from(p.get(1).ok_or("build <addon> <out/pakNN_dir.vpk>")?);
    let compile = !args.iter().any(|a| a == "--no-compile");
    let timings = args.iter().any(|a| a == "--timings");
    let t = std::time::Instant::now();
    let mut facts = build::Facts::default();
    let document = |facts: &build::Facts| jsonout::Obj::new().str("schema", "magician.build/1").str("toolchain", &cli::version()).str("addon", addon).raw("compile", facts.json());
    let b = match compile_addon(addon, args, compile, flag(args, "--bin").as_deref(), None, &mut facts) {
        Ok(b) => b,
        // a source that doesn't compile is this command's own finding: the document carries the compiler's lines
        Err(Stop::Broken(why)) if json_mode() && facts.failed() => {
            errln!("magician: {why}");
            outln!("{}", document(&facts).bool("ok", false).str("error", &why).build());
            return Ok(ExitCode::from(1));
        }
        Err(e) => return Err(e),
    };
    let t_compile = t.elapsed().as_secs_f64();
    let mut files = b.package.files;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    say!("packaging {} resource(s) -> {}", files.len(), out.display());
    print_left_out(&b.package.left_out);
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let t = std::time::Instant::now();
    vpk::write(&out, &files).map_err(|e| e.to_string())?;
    let t_write = t.elapsed().as_secs_f64();
    let t = std::time::Instant::now();
    let mark = markcmd::mark_report(&files, std::slice::from_ref(&b.content)).lines;
    for l in &mark {
        say!("{l}");
    }
    if timings {
        say!("build timings: compile + package {t_compile:.2} s, write vpk {t_write:.2} s, maker's mark {:.2} s", t.elapsed().as_secs_f64());
    }
    let mut a = args.to_vec();
    if flag(args, "--allow").is_none() {
        a.push("--addon-root".into());
        a.push(b.content.to_string_lossy().into_owned());
    }
    if !json_mode() {
        return lint_vpk(&out, &a);
    }
    let lint = lint_run(&out, &a)?;
    let left = &b.package.left_out;
    outln!("{}", document(&facts)
        .bool("ok", lint.errors() == 0)
        .str("vpk", &out.display().to_string())
        .int("files", files.len() as i64)
        .raw("left_out", jsonout::arr(left.iter().map(|(why, l)| jsonout::Obj::new().str("why", why).strs("paths", l).build())))
        .strs("mark", &mark)
        .raw("lint", jsonout::lint_run(&lint.r, &lint.build, &lint.vpk, lint.deep).trim().to_string())
        .build());
    Ok(if lint.errors() == 0 { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// One release VPK from every department: the addon's compiled files plus any `--with` addons (e.g. a
/// separate animation addon), linted with the addon's allow file and graded, with a report beside it.
fn cmd_release(args: &[String]) -> R {
    let p = positional(args);
    let usage = "release <addon> --hero <hero> [--with <addon>]... [--out pakNN_dir.vpk] [--scene-root DIR]... [--mod mod.toml] [--no-compile] [--json]";
    let addon = p.first().ok_or(usage)?.to_string();
    // the hero is checked before anything is compiled, so a misspelling costs nothing
    let hero = hero_key(&flag(args, "--hero").ok_or(usage)?, args)?;
    // The lint and the grade run as their own processes with this policy: a policy that does not read stops the
    // release here, before anything is compiled.
    load_policy(args)?;
    let toml = flag(args, "--mod").map(|m| manifest::open(&manifest::at(m))).transpose()?;
    let claimed = toml.as_deref().map(grade::manifest::proven).unwrap_or_default();
    let signing = markcmd::ReleaseSigning::of(toml.as_deref())?;
    let compile = !args.iter().any(|a| a == "--no-compile");
    let out = flag(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| reference_root().join("work").join("release").join(&addon).join("pak10_dir.vpk"));
    let mut all: std::collections::BTreeMap<String, (Vec<u8>, String)> = Default::default();
    let mut left: std::collections::BTreeMap<&'static str, Vec<String>> = Default::default();
    let timings = args.iter().any(|a| a == "--timings");
    let mut phases: Vec<(&str, f64)> = Vec::new();
    let mut lap = std::time::Instant::now();
    let main = compile_addon(&addon, args, compile, None, Some((&signing, true)), &mut build::Facts::default())?;
    let content = main.content.clone();
    let mut addons = vec![(addon.clone(), main)];
    for w in flags(args, "--with") {
        let b = compile_addon(&w, args, compile, None, Some((&signing, false)), &mut build::Facts::default())?;
        addons.push((w, b));
    }
    let roots: Vec<PathBuf> = addons.iter().map(|(_, b)| b.content.clone()).collect();
    let mut signed = markcmd::SignedNow::default();
    for (_, b) in &mut addons {
        signed.lines.append(&mut b.signed.lines);
        signed.written.append(&mut b.signed.written);
    }
    for (name, b) in addons {
        for (path, data) in b.package.files {
            if let Some((_, from)) = all.get(&path) {
                return Err(format!("{path} is built by both {from} and {name}: one department must own it").into());
            }
            all.insert(path, (data, name.clone()));
        }
        for (why, l) in b.package.left_out {
            left.entry(why).or_default().extend(l);
        }
    }
    phases.push(("compile + package", lap.elapsed().as_secs_f64()));
    lap = std::time::Instant::now();
    let files: Vec<(String, Vec<u8>)> = all.iter().map(|(p, (d, _))| (p.clone(), d.clone())).collect();
    // A release that has to be signed is looked at before there is a pak to ship.
    let looked = if signing.signs() { Some(signing.signed(markcmd::mark_report(&files, &roots), compile)?) } else { None };
    if looked.is_some() {
        phases.push(("maker's mark, before the pak", lap.elapsed().as_secs_f64()));
        lap = std::time::Instant::now();
    }
    // Before the new pak is written: what it takes the place of may lie where it goes.
    let before = replaced(args, &addon, toml.as_deref(), &out, &files)?;
    phases.push(("against the last pak", lap.elapsed().as_secs_f64()));
    lap = std::time::Instant::now();
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    vpk::write(&out, &files).map_err(|e| e.to_string())?;
    phases.push(("write vpk", lap.elapsed().as_secs_f64()));

    let mut report = String::new();
    let mut line = |s: String| {
        say!("{s}");
        report.push_str(&s);
        report.push('\n');
    };
    line(format!("# Release: {addon} for {hero}"));
    line(format!("vpk {}  ({} files, {:.1} MB)", out.display(), files.len(), std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) as f64 / 1e6));
    let mut dept: std::collections::BTreeMap<&str, (usize, u64)> = Default::default();
    for (p, d) in &files {
        let e = dept.entry(build::department(p)).or_default();
        e.0 += 1;
        e.1 += d.len() as u64;
    }
    line("department  files  MB".into());
    for (d, (n, b)) in &dept {
        line(format!("{d:<11} {n:>5}  {:.1}", *b as f64 / 1e6));
    }
    for (why, l) in &left {
        line(format!("left out {} {why}", l.len()));
    }
    if let Some((what, gone)) = &before {
        line(String::new());
        line("## Since the last one".into());
        let l = gone.lines();
        line(if l.is_empty() { format!("nothing that is in {what} is missing here") } else { format!("not here any more, of what is in {what}:") });
        l.into_iter().for_each(|x| line(format!("  {x}")));
        line(String::new());
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let allow = content.join("magician.allow");
    let mut common: Vec<String> = Vec::new();
    for k in ["--game", "--baseline", "--policy"] {
        if let Some(v) = flag(args, k) {
            common.push(k.into());
            common.push(v);
        }
    }
    /// A Magician sub-command: whether it ran clean (exit 0), its stdout, and a refusal when it could not run at all
    /// (exit 2 or 3, a crash), so a failed lint is told from a lint that never started.
    fn run_sub(me: &Path, sub: &[String], ok_codes: &[i32]) -> Result<(bool, String), Stop> {
        let o = std::process::Command::new(me).args(sub).output().map_err(|e| e.to_string())?;
        let code = o.status.code();
        if !code.is_some_and(|c| ok_codes.contains(&c)) {
            let err = String::from_utf8_lossy(&o.stderr);
            let why = err.lines().rev().find(|l| l.starts_with("magician:")).unwrap_or(err.trim());
            return Err(Stop::Usage(format!("release: `magician {}` did not run (exit {}): {why}", sub[0], code.map_or("none".to_string(), |c| c.to_string()))));
        }
        Ok((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()))
    }
    // The grade judges this exact run (same depth, same findings) instead of linting again at its own depth.
    let findings_file = out.with_file_name("lint-findings.tsv");
    let lint_json = out.with_file_name("lint.json");
    let grade_json = out.with_file_name("grade.json");
    // A previous release's files would otherwise be read as this one's if a step dies before writing its own.
    for stale in [&findings_file, &lint_json, &grade_json] {
        if stale.exists() {
            std::fs::remove_file(stale).map_err(|e| format!("{}: {e}", stale.display()))?;
        }
    }
    let mut lint_args = vec![
        "lint".to_string(),
        out.to_string_lossy().into_owned(),
        "--deep".to_string(),
        "--timings".to_string(),
        "--findings-out".to_string(),
        findings_file.to_string_lossy().into_owned(),
        "--json-out".to_string(),
        lint_json.to_string_lossy().into_owned(),
    ];
    if allow.exists() {
        lint_args.extend(["--allow".to_string(), allow.to_string_lossy().into_owned()]);
    }
    // Every department's content tree, so lint can tell a live file from a compiled leftover (M032).
    for r in &roots {
        lint_args.extend(["--sources".to_string(), r.to_string_lossy().into_owned()]);
    }
    lint_args.extend(common.iter().cloned());
    // The lint (its own process, reading the VPK just written) runs while the maker's mark is measured here:
    // neither reads the other's result. Their output is still printed in the report's order.
    lap = std::time::Instant::now();
    let lint_job = std::thread::spawn({
        let (me, lint_args) = (me.clone(), lint_args.clone());
        move || run_sub(&me, &lint_args, &[0, 1])
    });
    line(String::new());
    line("## Maker's mark".into());
    let mark = looked.unwrap_or_else(|| markcmd::mark_report(&files, &roots));
    let bound = markcmd::bind_release(&out, &files, &signing, &addon, &roots)?;
    for l in signed.lines.iter().chain(&mark.lines).chain(&bound) {
        line(l.clone());
    }
    phases.push(("maker's mark", lap.elapsed().as_secs_f64()));
    let (lint_ok, lint_out) = lint_job.join().map_err(|_| "the lint thread panicked".to_string())??;
    phases.push(("lint (with the mark)", lap.elapsed().as_secs_f64()));
    lap = std::time::Instant::now();
    line(String::new());
    line("## Lint".into());
    for l in lint_out.lines() {
        line(l.to_string());
    }
    let mut grade_args = vec!["grade".to_string(), out.to_string_lossy().into_owned(), "--hero".into(), hero.clone()];
    for r in flags(args, "--scene-root") {
        grade_args.extend(["--scene-root".to_string(), r]);
    }
    grade_args.extend(["--addon-root".to_string(), content.to_string_lossy().into_owned()]);
    for r in &roots {
        grade_args.extend(["--sources".into(), r.to_string_lossy().into_owned()]);
    }
    grade_args.extend(["--findings".to_string(), findings_file.to_string_lossy().into_owned()]);
    grade_args.extend(["--record-out".to_string(), grade_json.to_string_lossy().into_owned()]);
    if let Some(m) = flag(args, "--mod") {
        grade_args.extend(["--mod".to_string(), m]);
    }
    grade_args.extend(common.iter().cloned());
    let (_, grade_out) = run_sub(&me, &grade_args, &[0])?;
    phases.push(("grade", lap.elapsed().as_secs_f64()));
    line(String::new());
    line("## Grade".into());
    for l in grade_out.lines() {
        line(l.to_string());
    }
    // A proof belongs to bytes: a new pak inherits none from the one it replaces. Only the same bytes again (the pack
    // is deterministic) keep theirs.
    line(String::new());
    line("## Proof".into());
    let proof_line = match flag(args, "--mod") {
        None => "no mod.toml (--mod): no proof ledger read; a pak is proven only by `magician prove` after its in-game pass".to_string(),
        Some(m) => {
            let toml = manifest::at(m);
            let ledger = proofs::Ledger::for_toml(&toml)?;
            let sha = grade::sha256::file(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let b = proofs::Binding::of(&ledger, &claimed, std::slice::from_ref(&sha));
            let note = b.unbound_note();
            if b.bound.is_empty() {
                format!(
                    "these bytes (sha256 {sha}) are proven on no build: no proof is carried over from an earlier pak{}. Install it, run its in-game pass, then `magician prove --evidence <the pass folder>`",
                    if note.is_empty() { String::new() } else { format!(" ([proven] builds {note})") }
                )
            } else {
                format!("these bytes (sha256 {sha}) are the ones already proven on {}: the same pak again, so its proofs hold", b.bound_text())
            }
        }
    };
    line(proof_line);
    let rp = out.with_file_name("release-report.txt");
    std::fs::write(&rp, &report).map_err(|e| e.to_string())?;
    say!("report -> {}", rp.display());
    if json_mode() {
        // The lint run and the grade record as their own commands wrote them, inside one document.
        let raw = |p: &Path| std::fs::read_to_string(p).map(|t| t.trim().to_string()).ok().filter(|t| t.starts_with('{')).unwrap_or_else(|| "null".into());
        let doc = jsonout::Obj::new()
            .str("schema", "magician.release/1")
            .str("toolchain", &cli::version())
            .str("addon", &addon)
            .str("hero", &hero)
            .str("vpk", &out.display().to_string())
            .int("files", files.len() as i64)
            .raw("departments", jsonout::arr(dept.iter().map(|(d, (n, b))| jsonout::Obj::new().str("name", d).int("files", *n as i64).int("bytes", *b as i64).build())))
            .raw("left_out", jsonout::arr(left.iter().map(|(why, l)| jsonout::Obj::new().str("why", why).int("count", l.len() as i64).build())))
            .bool("lint_ok", lint_ok)
            .bool("signs", signing.signs())
            .strs("signed_now", &signed.written)
            .strs("mark_missing", &mark.missing)
            .strs("mark", &mark.lines.iter().chain(&bound).cloned().collect::<Vec<_>>())
            .raw("since", before.as_ref().map_or_else(|| "null".to_string(), |(what, g)| jsonout::Obj::new().str("pak", what).raw("gone", g.json()).build()))
            .raw("lint", raw(&lint_json))
            .raw("grade", raw(&grade_json))
            .str("report", &rp.display().to_string())
            .build();
        outln!("{doc}");
    }
    if timings {
        say!("release timings: {}", phases.iter().map(|(n, t)| format!("{n} {t:.2} s")).collect::<Vec<_>>().join(", "));
    }
    // Last, so nothing stands between it and whoever reads the end of a release.
    if let Some(note) = signing.left_unsigned(&addon, &roots) {
        errln!("magician: {note}");
    }
    if let Some((what, gone)) = before.filter(|(_, g)| g.less()) {
        errln!("magician: this pak has less in it than {what}: {}. Nothing is wrong if you took it out. A forgotten `--with` looks the same: list them once, as `with = [...]` under [mod] in the mod.toml", gone.short());
    }
    Ok(if lint_ok { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// The pak a release takes the place of, by name, and what of it the release no longer has: the mod's own in the game
/// when it is installed, else the one that lies where the release goes. `None` when there is neither, or when the two
/// have no file in common.
fn replaced(args: &[String], addon: &str, toml: Option<&str>, out: &Path, files: &[(String, Vec<u8>)]) -> Result<Option<(String, gone::Gone)>, Stop> {
    let mut owners = vec![addon.to_string()];
    owners.extend(toml.and_then(|t| grade::manifest::string(t, "mod", "slug")));
    let now: std::collections::HashMap<&str, &Vec<u8>> = files.iter().map(|(p, d)| (p.as_str(), d)).collect();
    let paths: Vec<&str> = now.keys().copied().collect();
    let shares = |v: &vpk::Vpk| v.entries.iter().any(|e| now.contains_key(e.path.as_str()));
    // a pak that can't be read, or no game on this machine, is no reason to stop a release
    let installed = install_paths(args).ok().and_then(|ip| {
        let rows = install::read_installed(&ip.ledger()).ok()?;
        rows.iter().filter(|r| install::is_pak_name(&r.name) && install::is_owned(&owners, &r.owner)).find_map(|r| {
            let v = vpk::Vpk::open(ip.addons().join(&r.name)).ok().filter(|v| shares(v))?;
            Some((format!("the {} in the game ({})", r.name, r.owner), v))
        })
    });
    let last = installed.or_else(|| vpk::Vpk::open(out).ok().filter(|v| shares(v)).map(|v| (format!("the {} this one is written over", name_for_json(out)), v)));
    let Some((what, then)) = last else { return Ok(None) };
    let gone = gone::since(&then, &paths, &|p| now.get(p).map(|d| d.to_vec()))?;
    Ok(Some((what, gone)))
}

/// The two baselines and rig sidecars a drift compares. A missing baseline is an error that says how to get it; a
/// missing rig sidecar only turns the bone and parameter comparison off, and says so.
struct Eras {
    from: String,
    to: String,
    then: Baseline,
    now: Baseline,
    rigs: Option<(patchday::Rig, patchday::Rig)>,
    /// The names Valve's materials set per shader on both builds (`<build>/material_params.tsv`), when both are kept.
    mats: Option<(lint::matparams::MaterialParams, lint::matparams::MaterialParams)>,
}

fn load_eras(from: &str, to: &str) -> Result<Eras, String> {
    let load = |b: &str| {
        let p = default_baseline_path(b);
        if !p.is_file() {
            let have = patchday::builds_on_record(&reference_root());
            let have = if have.is_empty() { "it holds none yet".to_string() } else { format!("it holds {}", have.join(", ")) };
            return Err(format!("no baseline for build {b} at {} ({have}): capture it with the game on that build (`magician baseline`), or point --reference at the folder that holds it", p.display()));
        }
        Baseline::load(&p)
    };
    let (then, now) = (load(from)?, load(to)?);
    let rigs = match (patchday::Rig::load(&patchday::rig_path(&reference_root(), from)), patchday::Rig::load(&patchday::rig_path(&reference_root(), to))) {
        (Ok(a), Ok(b)) => Some((a, b)),
        _ => None,
    };
    let mats = match (gamefiles::material_params_kept(&reference_root(), from), gamefiles::material_params_kept(&reference_root(), to)) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    Ok(Eras { from: from.to_string(), to: to.to_string(), then, now, rigs, mats })
}

type ArchiveDrift = (PathBuf, usize, patchday::Drift);

fn drift_archives(paks: &[PathBuf], eras: &Eras, gf: Option<&gamefiles::GameFiles>) -> Result<Vec<ArchiveDrift>, String> {
    let (archives, groups, providers) = resources::View::open(paks)?.into_groups();
    let all_paths = providers.keys().map(String::as_str).collect();
    Ok(archives.into_iter().zip(groups).map(|(a, files)| (a.path, a.len, drift_files(&files, &all_paths, eras, gf))).collect())
}

fn drift_files(files: &[ModFile], all_paths: &std::collections::HashSet<&str>, eras: &Eras, gf: Option<&gamefiles::GameFiles>) -> patchday::Drift {
    let mut d = patchday::compare(files, all_paths, &eras.then, &eras.now, eras.rigs.as_ref().map(|(a, b)| (a, b)));
    if let Some((a, b)) = &eras.mats {
        d.shader_inputs = patchday::shader_inputs(files, a, b, &eras.from, &eras.to);
    }
    if let Some(gf) = gf {
        for f in files.iter().filter(|f| f.path.ends_with(".vmdl_c") && eras.now.contains(&f.path)) {
            let Some(valve) = lint::Game::read(gf, &f.path) else { continue };
            if let (Some(a), Some(b)) = (lint::deep::contract(&f.data), lint::deep::contract(&valve)) {
                d.contract_checked = true;
                // a cosmetic move of an attachment on the body, and a bone nothing a player sees moves with, are lint's
                // warnings, not breaks
                let read = |q: &str| lint::Game::read(gf, q);
                let ships = |q: &str| all_paths.contains(q);
                let breaches = lint::carry::judge(lint::deep::contract_breaches(&a, &b), &f.data, &valve, &read, &ships, lint::Game::bone_users(gf));
                // Drift judges what the patch changed under the mod. When Valve's model is the same bytes on both builds,
                // every breach is the mod's own choice (a hitbox it reshaped long ago), which lint judges; and a
                // fair-play finding never makes a mod broken.
                let valve_moved = patchday::original_changed(&eras.then, &eras.now, &f.path);
                let (breaks, own) = patchday::contract_breaks(lint::deep::judge_breaches(breaches, &f.data, &valve), valve_moved);
                d.contract.extend(breaks.into_iter().map(|m| format!("{}: {m}", f.path)));
                d.contract_own += own;
            }
        }
    }
    d
}

/// The last build before `build` that a recorded proof holds a mod's bytes on (`bound`, from `proofs::Binding`): the
/// era a proof on `build` answers to. A proof on the new build resolves a re-prove, because someone looked; a break
/// since that era is resolved only by new bytes, so `check` and `prove` still compare from it.
fn proven_before<'a>(bound: &'a [String], build: &str) -> Option<&'a String> {
    let n = build.parse::<u64>().unwrap_or(0);
    bound.iter().filter(|b| b.parse::<u64>().is_ok_and(|x| x < n)).max_by_key(|b| b.parse::<u64>().unwrap_or(0))
}

/// Drift of every pak of one mod from one build to another, judged as one: what `check` reports and `prove` refuses on.
struct ModDrift {
    paks: Vec<(PathBuf, patchday::Drift)>,
}

impl ModDrift {
    fn bad(&self) -> usize {
        self.paks.iter().map(|(_, d)| d.bad()).sum()
    }
    fn changed(&self) -> usize {
        self.paks.iter().map(|(_, d)| d.changed.len()).sum()
    }
    fn rig(&self) -> usize {
        self.paks.iter().map(|(_, d)| d.rig_deps().len()).sum()
    }
    fn dependencies(&self) -> usize {
        self.paks.iter().flat_map(|(_, d)| &d.deps).collect::<std::collections::BTreeSet<_>>().len()
    }
    /// `broken`, `re-prove` or `clean`.
    fn state(&self) -> &'static str {
        if self.bad() > 0 { "broken" } else if self.changed() + self.dependencies() > 0 { "re-prove" } else { "clean" }
    }
    /// What broke, the first `n` and how many more: `Valve removed x; ...; and 2 more`.
    fn broken_text(&self, n: usize) -> String {
        let mut first: Vec<String> = self.paks.iter().flat_map(|(_, d)| d.removed.iter().map(|x| format!("Valve removed {x}")).chain(patchday::group_broken(&d.broken)).chain(d.contract.iter().cloned()).chain(d.shader_inputs.iter().map(|x| format!("the shader no longer reads {x}")))).collect();
        let more = first.len().saturating_sub(n);
        first.truncate(n);
        format!("{}{}", first.join("; "), if more > 0 { format!("; and {more} more") } else { String::new() })
    }
}

/// Drift of a mod's paks from `from` to `to`, with the model-contract check when `gf` is the installed game (`to`).
fn mod_drift(paks: &[PathBuf], from: &str, to: &str, gf: Option<&gamefiles::GameFiles>) -> Result<ModDrift, String> {
    let eras = load_eras(from, to)?;
    let paks = drift_archives(paks, &eras, gf)?.into_iter().map(|(p, _, d)| (p, d)).collect();
    Ok(ModDrift { paks })
}

fn print_drift(label: &str, nfiles: usize, eras: &Eras, d: &patchday::Drift) {
    say!("drift {label} : from {} to {} ({nfiles} files)", eras.from, eras.to);
    let show = |title: &str, l: &[String]| {
        say!("  {title}: {}", l.len());
        for x in l.iter().take(25) {
            say!("    {x}");
        }
        if l.len() > 25 {
            say!("    ... {} more", l.len() - 25);
        }
    };
    show("replaced files whose Valve original changed", &d.changed);
    show("replaced files Valve removed", &d.removed);
    show("references that no longer resolve", &patchday::group_broken(&d.broken));
    let deps_v: Vec<String> = d.deps.iter().cloned().collect();
    show("game files the mod uses that changed", &deps_v);
    if d.contract_checked {
        let own = if d.contract_own > 0 { format!(" ({} more are the mod's own: Valve's model did not change between the builds, so `lint` judges them)", d.contract_own) } else { String::new() };
        say!("  rig: {} skeleton/graph/model dependency change(s); {} contract breach(es) against the current models{own}", d.rig_deps().len(), d.contract.len());
    } else {
        say!("  rig: {} skeleton/graph/model dependency change(s); model contract (bones, attachments, hitboxes) not checked: it needs Valve's models, so only when the checked build is the installed one", d.rig_deps().len());
    }
    for r in d.contract.iter().take(25) {
        say!("    {r}");
    }
    if eras.rigs.is_some() {
        show("skeleton bones absent on the new build", &d.skeleton);
        show("anim graph parameters absent on the new build", &d.params);
    } else if !d.rig_deps().is_empty() {
        say!("  note: no rig.tsv for {} and/or {} (`magician baseline` writes it), so a changed skeleton or graph can't be said to have lost a bone or parameter", eras.from, eras.to);
    }
    if eras.mats.is_some() {
        show("material inputs the shader no longer reads", &d.shader_inputs);
    } else {
        say!("  note: no material_params.tsv for {} and/or {} (`magician lint` on that build writes it), so a material input the shader stopped reading can't be told", eras.from, eras.to);
    }
    say!("  verdict: {}", d.verdict(&eras.from, &eras.to));
}

/// Compare a mod against the build it was proven on and the build installed now. Exit 1 when something is broken,
/// 4 when it loads but must be re-proven, 0 when nothing under it changed.
fn cmd_drift(args: &[String]) -> R {
    let p = positional(args);
    let usage = "drift <mod.vpk>... --from <build> [--to <build>] [--reference DIR]";
    if p.is_empty() {
        return Err(usage.into());
    }
    let from = flag(args, "--from").ok_or(usage)?;
    let game = game_dir(args)?;
    let installed = game_build(&game)?;
    let to = flag(args, "--to").unwrap_or(installed.clone());
    if to == installed && !default_baseline_path(&to).exists() {
        if let Ok(found) = paths::game(flag(args, "--game")) {
            auto_capture(&found, &installed_baseline(&found.path)?);
        }
    }
    let eras = load_eras(&from, &to)?;
    let gf = gamefiles::GameFiles::open(&game, None);
    let current_is_installed = to == installed;
    let mut states = Vec::new();
    let mut paks = Vec::new();
    let inputs: Vec<_> = p.iter().map(PathBuf::from).collect();
    for (vp, n, d) in drift_archives(&inputs, &eras, current_is_installed.then_some(&gf))? {
        let vp = vp.to_string_lossy();
        print_drift(&vp, n, &eras, &d);
        states.push(d.state());
        paks.push(jsonout::drift(&vp, n, &d, &eras.from, &eras.to));
    }
    let state = if states.contains(&"broken") { "broken" } else if states.contains(&"re-prove") { "re-prove" } else { "clean" };
    if json_mode() {
        let doc = jsonout::Obj::new()
            .str("schema", "magician.drift/1")
            .str("from", &eras.from)
            .str("to", &eras.to)
            .str("installed", &installed)
            .bool("rig_compared", eras.rigs.is_some())
            .str("state", state)
            .raw("paks", jsonout::arr(paks))
            .build();
        outln!("{doc}");
    }
    Ok(state_code(state))
}

/// The exit code of a drift state: 1 broken, 4 re-prove, 0 clean.
fn state_code(state: &str) -> ExitCode {
    ExitCode::from(match state {
        "broken" => cli::BROKEN,
        "re-prove" => cli::REPROVE,
        _ => cli::CLEAN,
    })
}

/// Whether this run prints JSON (`--json`) instead of the human report.
fn json_mode() -> bool {
    !TEXT.load(Ordering::Relaxed)
}

fn install_paths(args: &[String]) -> Result<install::Paths, String> {
    Ok(install::Paths { citadel: game_dir(args)?.join("citadel") })
}

/// Refuse to swap installed paks under a running game that another pipeline (or a player) is using. The game that
/// matters is the one in the folder being changed: a running game elsewhere (the real one, while a test changes a
/// scratch copy) does not block it; a running game whose executable can't be placed does.
fn game_seat(args: &[String]) -> Result<(), Stop> {
    if args.iter().any(|a| a == "--ignore-game") {
        return Ok(());
    }
    let lock_path = paths::game_lock().path;
    let lock = std::fs::read_to_string(&lock_path).ok();
    let me = flag(args, "--holder").or_else(|| std::env::var("MAGICIAN_GAME_HOLDER").ok());
    match install::game_running() {
        Ok(true) => {
            let here = game_dir(args).map(|g| install::runs_from(&g, &install::running_game_exes())).unwrap_or(true);
            install::seat_check(here, lock.as_deref(), me.as_deref())
        }
        Ok(running) => install::seat_check(running, lock.as_deref(), me.as_deref()),
        Err(why) => install::seat_check_unknown(&why, lock.as_deref(), me.as_deref()),
    }
    .map_err(Stop::Refused)
}

fn cmd_install(args: &[String]) -> R {
    let ip = install_paths(args)?;
    let game = game_dir(args)?;
    let build = game_build(&game)?;
    let gi_text = std::fs::read_to_string(ip.gameinfo()).map_err(|e| format!("{}: {e}", ip.gameinfo().display()))?;
    if json_mode() && !args.iter().any(|a| a == "--status") {
        return Err(Stop::Usage("`magician install` has a --json form only with --status".into()));
    }
    if args.iter().any(|a| a == "--status") {
        let has = install::add_addons_search_path(&gi_text)?.is_none();
        if json_mode() {
            let mut ledger = install::read_installed(&ip.ledger())?;
            let moved = install::reconcile(&mut ledger, &ip.addons());
            let rows: Vec<String> = ledger
                .iter()
                .map(|r| {
                    let present = ip.addons().join(&r.name).exists();
                    let was = moved.iter().find(|(_, new)| *new == r.name).map(|(old, _)| old.as_str());
                    jsonout::Obj::new()
                        .str("name", &r.name)
                        .str("crc", &r.crc)
                        .str("owner", &r.owner)
                        .str("state", if present { "installed" } else { "missing" })
                        .opt_str("renamed_from", was)
                        .build()
                })
                .collect();
            let backup = ip.backup(&build);
            let backup = backup.exists().then(|| backup.display().to_string());
            let (shared, unread) = install::collisions(&ip.addons());
            let shared: Vec<String> = shared
                .iter()
                .map(|c| {
                    jsonout::Obj::new()
                        .raw("paks", jsonout::arr(c.paks.iter().map(|p| jsonout::s(p))))
                        .str("wins", &c.paks[0])
                        .int("paths", c.paths.len() as i64)
                        .raw("sample", jsonout::arr(c.paths.iter().take(5).map(|p| jsonout::s(p))))
                        .build()
                })
                .collect();
            outln!(
                "{}",
                jsonout::Obj::new()
                    .str("schema", "magician.install-status/1")
                    .str("build", &build)
                    .bool("addons_search_path", has)
                    .opt_str("backup", backup.as_deref())
                    .raw("paks", jsonout::arr(rows))
                    .raw("shared_paths", jsonout::arr(shared))
                    .raw("unread_paks", jsonout::arr(unread.iter().map(|p| jsonout::s(p))))
                    .build()
            );
            return Ok(ExitCode::SUCCESS);
        }
        say!("build {build}: addons search path {}", if has { "present" } else { "MISSING (Steam reset gameinfo.gi?)" });
        say!("backup: {}", if ip.backup(&build).exists() { ip.backup(&build).display().to_string() } else { "none for this build".into() });
        let mut ledger = install::read_installed(&ip.ledger())?;
        let moved = install::reconcile(&mut ledger, &ip.addons());
        for r in ledger {
            let present = ip.addons().join(&r.name).exists();
            let was = moved.iter().find(|(_, new)| *new == r.name).map(|(old, _)| format!(" (the ledger says {old}: renamed by another tool)")).unwrap_or_default();
            say!("  {}  crc {}  for {}  {}{was}", r.name, r.crc, r.owner, if present { "installed" } else { "missing" });
        }
        // what the installed paks hold in common: the game reads each path from the lowest pak number
        let ledger = install::read_installed(&ip.ledger())?;
        let who = |p: &str| ledger.iter().find(|r| r.name == p).map_or("not installed by magician".to_string(), |r| format!("for {}", r.owner));
        let (shared, unread) = install::collisions(&ip.addons());
        if shared.is_empty() {
            say!("shared paths: none (no two installed paks hold different versions of a file)");
        }
        for c in &shared {
            let paks: Vec<String> = c.paks.iter().map(|p| format!("{p} ({})", who(p))).collect();
            let sample: Vec<&str> = c.paths.iter().take(3).map(String::as_str).collect();
            let more = if c.paths.len() > 3 { format!(" and {} more", c.paths.len() - 3) } else { String::new() };
            say!(
                "shared paths: {} hold {} of the same paths with different bytes ({}{more}): the game reads them from {}, the lowest number, and the others' copies do not show; move one with `--as`, or leave it if that is the order you want",
                paks.join(" and "),
                c.paths.len(),
                sample.join(", "),
                c.paks[0]
            );
        }
        for p in &unread {
            say!("shared paths: {p} does not open as a VPK, so what it holds was not compared");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let p = positional(args);
    if p.len() > 1 {
        if flag(args, "--as").is_some() { return Err("--as names one slot; install a group at its own slot filenames".into()); }
        let project = flag(args, "--project").map(|path| modctx::ModCtx::load(Path::new(&path), "--project")).transpose()?;
        let owner = flag(args, "--mod");
        let paks: Vec<_> = p.iter().map(PathBuf::from).collect();
        let plan = paks.iter().map(|src| {
            let route = install::route_for(src, None)?;
            let owner = match owner.clone() {
                Some(owner) => owner,
                None => project.as_ref().map(|ctx| ctx.owner_for(src, Some(&game))).transpose()?.unwrap_or_else(|| install::owner_for(src, None)),
            };
            Ok::<_, String>((src.clone(), route, owner))
        }).collect::<Result<Vec<_>, _>>()?;
        game_seat(args)?;
        let content_paks: Vec<_> = plan.iter().filter(|(_, route, _)| matches!(route, install::Route::Pak(_))).map(|(p, _, _)| p.clone()).collect();
        let force = args.iter().any(|a| a == "--force");
        if !content_paks.is_empty() {
            let run = lint_group(&content_paks, args)?;
            let code = print_lint(&run)?;
            refuse_fakes(&run)?;
            if code != ExitCode::SUCCESS && !force {
                return Err(Stop::Refused("lint errors: not installing the archive group (use --force to override)".into()));
            }
        }
        for (src, route, _) in &plan {
            if let install::Route::UiScene(file) = route { install::validate_scene(src, file)?; }
        }
        for (done, (_, _, owner)) in install::install_group(&ip, &build, &plan, force)?.into_iter().zip(&plan) {
            for note in &done.notes { say!("{note}"); }
            say!("installed {} for {owner} (crc {})", done.dst.display(), done.crc);
        }
        return Ok(ExitCode::SUCCESS);
    }
    let src = PathBuf::from(p.first().ok_or("install <pakNN_dir.vpk | maps/ui/hero_prefabs/<hero>.vpk> [--as pakNN_dir.vpk] [--mod NAME] [--force]")?);
    let force = args.iter().any(|a| a == "--force");
    game_seat(args)?;
    let route = install::route_for(&src, flag(args, "--as").as_deref())?;
    let project_owner = flag(args, "--project").map(|path| modctx::ModCtx::load(Path::new(&path), "--project"))
        .transpose()?.map(|ctx| ctx.owner_for(&src, Some(&game))).transpose()?;
    let owner = install::owner_for(&src, flag(args, "--mod").or(project_owner).as_deref());

    // 1. Lint first: nothing with errors goes into the game. A UI scene map is a map archive, not a pak of
    // resources: it is checked for being the hero's own scene instead.
    match &route {
        install::Route::Pak(slot) => {
            let run = lint_run(&src, args)?;
            let code = print_lint(&run)?;
            refuse_fakes(&run)?;
            if code != ExitCode::SUCCESS && !force {
                return Err(Stop::Refused("lint errors: not installing (use --force to override)".into()));
            }
            let from = src.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
            if from.as_deref() != Some(slot.as_str()) {
                say!("installing {} under the slot {slot} (--as); lower pak numbers win collisions", src.display());
            }
        }
        install::Route::UiScene(file) => {
            install::validate_scene(&src, file)?;
            say!("UI scene map {file}: holds its own scene and nothing else (the pak lint rules don't apply to a map)");
        }
    }

    // 2 and 3. Slot check, gameinfo.gi (backed up once per build), copy, ledger.
    let done = install::install_vpk(&ip, &build, &src, &route, &owner, force)?;
    for n in &done.notes {
        say!("{n}");
    }
    say!("installed {} for {owner} (crc {}); lower pak numbers win collisions", done.dst.display(), done.crc);
    Ok(ExitCode::SUCCESS)
}

/// `--force` overrides a judgement, not this: a compiled file that is not one costs the player a verify of the whole game
/// and every other mod until the search path is back, so it never goes in.
fn refuse_fakes(run: &LintOut) -> Result<(), Stop> {
    let fakes: Vec<&str> = run.r.kept.iter().filter(|f| f.code == "M021").filter_map(|f| f.path.as_deref()).collect();
    match fakes.first() {
        None => Ok(()),
        Some(first) => Err(Stop::Refused(format!(
            "not installing, with --force or without: {} file(s) named as compiled resources are not ones ({first}). The game takes one for a corrupt install, and Steam then verifies the whole game and resets gameinfo.gi, which switches every mod off",
            fakes.len()
        ))),
    }
}

fn cmd_uninstall(args: &[String]) -> R {
    let ip = install_paths(args)?;
    let p = positional(args);
    let all = args.iter().any(|a| a == "--all");
    let owner = flag(args, "--mod");
    if all || owner.is_some() {
        // Rollback: every install in the ledger (--all), or one mod's (--mod NAME). Anything not in the ledger stays.
        game_seat(args)?;
        let removed = install::uninstall_matching(&ip, owner.as_deref(), args.iter().any(|a| a == "--force"))?;
        for r in &removed {
            say!("removed {}", r.display());
        }
        say!("{} file(s) removed; gameinfo.gi left as it is (an addons mount with no paks costs nothing; docs/PATCH-DAY.md has the optional restore)", removed.len());
        return Ok(ExitCode::SUCCESS);
    }
    let name = p.first().ok_or("uninstall <pakNN_dir.vpk | maps/ui/hero_prefabs/<hero>.vpk> | uninstall --all | uninstall --mod NAME")?;
    game_seat(args)?;
    let dst = install::uninstall(&ip, name, args.iter().any(|a| a == "--force"))?;
    say!("removed {}", dst.display());
    Ok(ExitCode::SUCCESS)
}

fn cmd_rules(_args: &[String]) -> R {
    // `magician rules M062 m111 floating-shell`: only those rules, by code or name, in any case
    let mut only: Vec<&'static str> = Vec::new();
    for w in positional(_args) {
        let r = RULES.iter().find(|r| r.code.eq_ignore_ascii_case(w) || r.name.eq_ignore_ascii_case(w));
        match r {
            Some(r) => only.push(r.code),
            None => {
                let words: Vec<&str> = RULES.iter().flat_map(|r| [r.code, r.name]).collect();
                return Err(Stop::Usage(format!("{w}: no such rule{}; `magician rules` lists them all", cli::did_you_mean(w, &words, |c| format!("`{c}`")))));
            }
        }
    }
    let shown = |code: &str| only.is_empty() || only.contains(&code);
    // each rule's record on the installed build, when there is one: Valve's own content it fires on, and what the game
    // said of its findings in witnessed passes
    let build = game_dir(_args).ok().and_then(|g| game_build(&g).ok());
    let read = |f: &str| build.as_ref().and_then(|b| std::fs::read_to_string(reference_root().join(b).join(f)).ok()).unwrap_or_default();
    let corpus = lint::corpus::read_calibrations(&read("corpus.tsv"));
    let record = build.as_ref().map(|b| witness::record(&read("witness.tsv"), b)).unwrap_or_default();
    if json_mode() {
        let rec = build.as_deref().map(|b| jsonout::RuleRecord { build: b, corpus: &corpus, witness: &record });
        out!("{}", jsonout::rules_with_record(shown, rec.as_ref()));
        return Ok(ExitCode::SUCCESS);
    }
    for r in RULES.iter().filter(|r| shown(r.code)) {
        say!("{} {:<26} {:?}\n     {}", r.code, r.name, r.severity, r.in_game);
        for (_, fires, of, reading) in corpus.iter().filter(|c| c.0 == r.code) {
            say!("     on Valve's own content ({}): fires on {fires} of {of}: {reading}", build.as_deref().unwrap_or(""));
        }
        if let Some([c, x, n, f]) = record.get(r.code) {
            say!("     witnessed in game ({}): {c} confirmed, {x} contradicted, {n} not reached, {f} for a frame or the files", build.as_deref().unwrap_or(""));
        }
    }
    // No record is not "never fires": say which is missing, and what writes it.
    let missing: Vec<&str> = [(corpus.is_empty(), "`magician corpus` measures each rule on Valve's own content"), (record.is_empty(), "`magician witness` adds what the game said of a mod's findings")].iter().filter(|(m, _)| *m).map(|(_, w)| *w).collect();
    if !missing.is_empty() {
        say!(
            "\n{}: {}.",
            match &build {
                Some(b) => format!("{} on record for build {b}", if missing.len() == 2 { "Nothing" } else if corpus.is_empty() { "No corpus" } else { "No witness" }),
                None => "No record shown: the installed build could not be read".to_string(),
            },
            missing.join("; ")
        );
    }
    if !only.is_empty() && !only.iter().any(|c| *c == "M144" || grade::rubric::FAIR_PLAY_RULES.contains(c)) {
        return Ok(ExitCode::SUCCESS);
    }
    say!("\nThe severities are each rule's own. Fair play is lenient unless the policy enforces it ([fair_play] enforce = true): until then the fair-play rules ({}; M062 for hitboxes only) and M144 report as warnings.", grade::rubric::FAIR_PLAY_RULES.join(" "));
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod fuzz_tests;

#[cfg(test)]
mod option_tests;

/// Fuzz test binaries refuse any allocation a length in the input asked for (`crates/fuzz`).
#[cfg(test)]
#[global_allocator]
static CAP: fuzz::Capped = fuzz::Capped;

#[cfg(test)]
mod exclude_tests {
    use super::*;

    #[test]
    fn switches_take_no_value_so_positionals_survive_them() {
        let a: Vec<String> = ["--deep", "x.vpk", "--hero", "lash", "y.vpk", "--light"].iter().map(|s| s.to_string()).collect();
        assert_eq!(positional(&a), vec!["x.vpk", "y.vpk"]);
        // every switch is an option some command takes
        let known = spec().all();
        for s in SWITCHES {
            assert!(known.contains(*s), "{s} is not in the usage text");
        }
        // every command a typo can be matched to is one the usage documents
        for c in COMMANDS.iter().filter(|c| **c != "help") {
            assert!(USAGE.contains(&format!("\n  magician {c} ")) || USAGE.contains(&format!("\n  magician {c}\n")), "{c} is not in the usage text");
        }
    }

    #[test]
    fn findings_by_rule_put_errors_first_and_the_most_frequent_rule_first() {
        let f = |code: &str, path: &str| {
            let r = lint::rule(code);
            lint::Finding { code: r.code, name: r.name, severity: r.severity, path: Some(path.into()), message: "x".into() }
        };
        let run = vec![f("M064", "a"), f("M064", "b"), f("M064", "b"), f("M030", "c"), f("M031", "d"), f("M060", "e")];
        let t = rule_tally(&run);
        let order: Vec<(&str, usize, usize)> = t.iter().map(|t| (t.code, t.count, t.files)).collect();
        assert_eq!(order, vec![("M030", 1, 1), ("M064", 3, 2), ("M031", 1, 1), ("M060", 1, 1)]);
        assert_eq!(tally_line(&t.iter().take(2).collect::<Vec<_>>()), "M030 dangling-ref x1, M064 sound-louder x3");
        assert_eq!(t.iter().map(|t| t.count).sum::<usize>(), run.len(), "every finding is counted once");
    }

    #[test]
    fn a_path_in_a_pak_can_be_typed_as_its_source() {
        let pak = ["models/heroes_wip/x/x.vmdl_c", "README.txt"];
        let has = |p: &str| pak.contains(&p);
        assert_eq!(pak_path(&has, "models/heroes_wip/x/x.vmdl"), "models/heroes_wip/x/x.vmdl_c");
        assert_eq!(pak_path(&has, "Models\\heroes_wip\\x\\x.vmdl_c"), "models/heroes_wip/x/x.vmdl_c");
        assert_eq!(pak_path(&has, "README.txt"), "README.txt", "what the pak has wins, capitals and all");
        assert_eq!(pak_path(&has, "models/y.vmdl"), "models/y.vmdl", "a path the pak lacks is left as typed");
        assert!(not_in("models/y.vmdl", Path::new("my mod.vpk")).ends_with("(`magician ls \"my mod.vpk\"` lists its files)"));
    }

    #[test]
    fn a_run_of_numbered_siblings_is_one_line_and_a_shared_explanation_is_said_once() {
        let f = |code: &str, path: &str, m: &str| {
            let r = lint::rule(code);
            lint::Finding { code: r.code, name: r.name, severity: r.severity, path: Some(path.into()), message: m.into() }
        };
        let mut run: Vec<lint::Finding> = (1..=25).map(|i| f("M030", "soundevents/hero/x.vsndevts_c", &format!("needs 'sounds/melee/swing_long_{i:02}.vsnd_c'"))).collect();
        run.push(f("M030", "soundevents/hero/x.vsndevts_c", "needs 'sounds/other.vsnd_c'"));
        let why = "that is Valve's attachment with its axes in another order: the export turned it";
        for (n, at) in [("aim", "0,46,0"), ("zipline", "10,90,10"), ("root_aim", "0,46,0")] {
            run.push(f("M062", "models/x.vmdl_c", &format!("attachment '{n}' changed: at {at}; {why}")));
        }
        run.push(f("M062", "models/x.vmdl_c", "attachment 'mask' changed: at 2,4,0"));
        // two of a number counting up are left as they are; so is a number that skips
        run.push(f("M061", "models/x.vmdl_c", "original referenced 'fx_01.vsnap_c'"));
        run.push(f("M061", "models/x.vmdl_c", "original referenced 'fx_02.vsnap_c'"));
        run.push(f("M061", "models/y.vmdl_c", "original referenced 'fx_01.vsnap_c'"));
        run.push(f("M061", "models/y.vmdl_c", "original referenced 'fx_03.vsnap_c'"));
        run.push(f("M061", "models/y.vmdl_c", "original referenced 'fx_04.vsnap_c'"));
        // the last number there is has none after it
        run.push(f("M061", "models/z.vmdl_c", "original referenced 'fx_18446744073709551615.vsnap_c'"));
        run.push(f("M061", "models/z.vmdl_c", "original referenced 'fx_18446744073709551616.vsnap_c'"));
        let s: Vec<String> = shown(&run).into_iter().map(|x| format!("{} {}: {}", x.code, x.path, x.message)).collect();
        assert_eq!(s, vec![
            "M030 soundevents/hero/x.vsndevts_c: needs 'sounds/melee/swing_long_01..25.vsnd_c' (25 findings)".to_string(),
            "M030 soundevents/hero/x.vsndevts_c: needs 'sounds/other.vsnd_c'".into(),
            "M062 models/x.vmdl_c: attachment 'aim' changed: at 0,46,0 (*)".into(),
            "M062 models/x.vmdl_c: attachment 'zipline' changed: at 10,90,10 (*)".into(),
            "M062 models/x.vmdl_c: attachment 'root_aim' changed: at 0,46,0 (*)".into(),
            "M062 models/x.vmdl_c: attachment 'mask' changed: at 2,4,0".into(),
            format!("M062 models/x.vmdl_c: (*) {why}"),
            "M061 models/x.vmdl_c: original referenced 'fx_01.vsnap_c'".into(),
            "M061 models/x.vmdl_c: original referenced 'fx_02.vsnap_c'".into(),
            "M061 models/y.vmdl_c: original referenced 'fx_01.vsnap_c'".into(),
            "M061 models/y.vmdl_c: original referenced 'fx_03.vsnap_c'".into(),
            "M061 models/y.vmdl_c: original referenced 'fx_04.vsnap_c'".into(),
            "M061 models/z.vmdl_c: original referenced 'fx_18446744073709551615.vsnap_c'".into(),
            "M061 models/z.vmdl_c: original referenced 'fx_18446744073709551616.vsnap_c'".into(),
        ]);
    }

    #[test]
    fn a_grade_reads_the_mods_own_allowance_file_and_says_when_there_is_none() {
        let d = std::env::temp_dir().join(format!("magician-gradeallow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("addon")).unwrap();
        let toml = d.join("mod.toml");
        std::fs::write(&toml, "[mod]
slug = \"x\"
").unwrap();
        std::fs::write(d.join("addon").join("magician.allow"), "M140	models/x.vmdl_c	*	the skirt is the silhouette
").unwrap();
        let csdk = d.join("no-csdk").to_string_lossy().into_owned();
        let args: Vec<String> = vec!["--csdk".into(), csdk.clone()];
        let (a, names) = grade_allowances(&args, Some((&toml, "[mod]
slug = \"x\"
"))).unwrap();
        assert_eq!(a.len(), 1);
        assert!(names.len() == 1 && names[0].starts_with("allowances magician.allow (sha256 ") && names[0].ends_with(", beside the mod.toml, in addon)"), "{names:?}");
        // an explicit --addon-root wins over discovery, even when it holds no file
        let empty = d.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let with_root: Vec<String> = vec!["--csdk".into(), csdk.clone(), "--addon-root".into(), empty.to_string_lossy().into_owned()];
        let (a, names) = grade_allowances(&with_root, Some((&toml, ""))).unwrap();
        assert!(a.is_empty() && names == vec!["allowances: none found beside the mod.toml or in its CSDK addon".to_string()], "{names:?}");
        std::fs::remove_dir_all(d.join("addon")).unwrap();
        let (a, names) = grade_allowances(&args, Some((&toml, ""))).unwrap();
        assert!(a.is_empty() && names[0].starts_with("allowances: none found"), "{names:?}");
        let (_, names) = grade_allowances(&[], None).unwrap();
        assert_eq!(names, vec!["allowances: none given".to_string()]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn exclude_file_lists_prefixes() {
        let d = std::env::temp_dir().join(format!("magician-excl-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("magician.exclude"), "# sound ships in pak06\nSounds\\VO/  # voices\n\nsoundevents/\n").unwrap();
        assert_eq!(excluded_prefixes(&d), vec!["sounds/vo/".to_string(), "soundevents/".to_string()]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(excluded_prefixes(&d).is_empty());
        // written by Set-Content -Encoding utf8: a BOM in front of the first prefix
        assert_eq!(exclude_lines("\u{feff}sounds/vo/\nsoundevents/\n"), vec!["sounds/vo/".to_string(), "soundevents/".to_string()]);
    }
}
