# Proof

How a mod is shown to work in the game, and what gets recorded.

Compile-clean is not proof. A mod is done when it has been seen working in the game.

- [`ingame/`](../../ingame/README.md) drives the retail game: launch, type console commands as hardware scancodes, capture the window, diff the console log against a vanilla run of the same build, read crash dumps. `magician session` is one session for any mod with a `mod.toml`: the seat, its pak, the launch, its hero, scenarios and timed takes, a SourceTV take filmed from free cameras, the stop and the hand-back, contact sheets. `magician reprove` runs those sessions for every mod a game update left unproven. A game lock keeps two pipelines from driving one game at once, and binds the game to the holder that launched it, so nobody types into or stops another's.
- `qa/` and `harness/` check and render models offline in Blender: x-ray, lookdev, motion and hole detection, contact sheets. Two of them judge HUD art at the size the game draws it: `harness/hud_native_scale.py` the ability icons in the real bar, `harness/hud_topbar.py` a hero card in the top bar among Valve's.
- [`cinema/`](../../cinema/README.md) is an optional, dev-only film kit for trailers and stills: a scene file becomes an animatic, then a frame-exact render from a SourceTV take of the retail game. Nothing else depends on it, and it is never installed during QA or play.

A mod's scenarios, QA configs and scene patches live with the mod; this repository carries worked examples on a stock hero (Haze).

## A proof belongs to bytes

`magician prove` is the step after an in-game pass was looked at. It records, in `proofs.tsv` beside the `mod.toml`, the game build, the date, every file the install ledger holds for the mod (owner, file name, crc32, sha256) and the folder the pass was written into (`--evidence DIR`, with the sha256 of its `index.md`), and adds the build to `[proven] builds`. Everything that asks whether a mod is proven on a build (`check`, `grade`'s freshness and release gate, `patchday`, `drift`, `doctor`, the mod-source page) asks it of the bytes it is judging: a recorded proof of that build that holds every one of them. So a rebuilt pak starts unproven, whatever `[proven] builds` lists, and a build listed there with no proof for these bytes is shown as "claimed for other bytes or never recorded" and counts for nothing; the list itself is never rewritten or trimmed. `prove` refuses (exit 3, nothing written) when nothing is installed for the mod, or what is installed is not the bytes the install ledger put there.

```
magician reprove accept <pass folder>                                      after the pass was looked at: checks it is whole, then runs prove
magician prove --evidence <pass folder>                                    the same without that check, in the mod's folder
magician prove mod.toml --build 6865 --date 2026-11-24 --evidence <file>  a pass on an earlier build, the same files installed
magician prove mod.toml --build 6864 --pak <release copy>/pak10_dir.vpk    bytes that are no longer installed
```

A session that ends keeps what its pass filmed in `filmed.tsv` in the pass folder (`prove --hold`), before it takes a pak out or puts one back. A proof with that folder as its evidence is of those files, so a pass from `session qa --restore` can be looked at and recorded with other paks installed. `filmed.tsv` is no proof: `accept` still refuses a vanilla pass, one with a failed scenario and one from another build.

A proof of installed files also holds a digest of everything the game loaded for them. When another mod's pak wins one of those files, or the pak that did is gone, the proof stops counting for the build, and `check`, `patchday` and `doctor` name that pak, its owner and the files. When the proof was seen without that pak, `check` and `doctor` add that taking it out makes the proof count again, and `check` puts that first in its `next:` line. Paks that lie over each other in the same file are named together.

The ledger is plain text, one row per file per proof, sorted, and deterministic:

```
build  date        proof             owner          file                           crc32     sha256       evidence                       evidence_sha256
6866   2026-11-24  03abbf6e4c9a86a3  lash_showcase  maps/ui/hero_prefabs/lash.vpk  d287ca64  81f9345a...  .../work/passes/maid-lash/...  c0314ba1...
6866   2026-11-24  03abbf6e4c9a86a3  maid_lash      pak10_dir.vpk                  24994007  8fdb0ea4...  .../work/passes/maid-lash/...  c0314ba1...
```

A row stands on its own, so two machines' copies merge as a union of their lines (`merge=union` in git does it; so does keeping both sides of a conflict). The `proof` id is a hash of the build and the proof's (owner, sha256) pairs: the same bytes proven on one build from two machines are one proof with two dates, and a proof that lost a row in a merge no longer adds up to its id and counts for nothing. A line that does not read is reported, never dropped, and `prove` will not rewrite the file until it is fixed.
