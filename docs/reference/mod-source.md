# A mod source for Deadlock Mod Manager

`magician source` (`tools/source.py`) turns release bundles into a static mod source: a few JSON files and the release zips on any HTTPS
host. A player adds the source to Deadlock Mod Manager (DMM) once; from then on the mods are in its Mods Store with a
one-click install, and a new release shows up as an update. The protocol is DMM's native source protocol,
[Build a mod registry](https://docs.deadlockmods.app/developer-docs/build-a-mod-registry). Nothing about it needs an
account, a key or DMM's own servers. (The same zip goes to a Nexus Mods page with `magician publish nexus`:
[nexus-mods.md](nexus-mods.md).)

**Which DMM.** Mod sources (Settings > Mods > Mod sources, and the `deadlock-mod-manager://sources/...` links)
arrive with DMM 2.4.0; 2.3.0 and older do not have them. Release builds accept only public HTTPS sources, so a source
is tested on its hosted copy.

## The spec

A small JSON file beside, not inside, the folder it writes:

```json
{
  "source_id": "my-skins",
  "name": "My Deadlock skins",
  "base_url": "https://example.github.io/deadlock-skins/",
  "out": "site",
  "taxonomy": "taxonomy.json",
  "mods": [
    {"bundle": "~/model-replacements/maid-lash/package/bundle.json", "zip": "D:/packages/MaidLash_1.0.0.zip"},
    {"bundle": "~/model-replacements/another-skin/package/bundle.json", "bundle_dir": "D:/packages/another-skin-rc2",
     "sections": ["The voice box"], "preselect": []}
  ]
}
```

`source_id` is permanent: with the descriptor's origin it is the source's identity in every player's DMM. `base_url`
is where the folder is served (`--base-url` overrides it). Each mod is a `bundle.json` with the zip `magician bundle --zip`
wrote (`zip`, or `bundle_dir` and the zip is found beside it; `zips`, a list, for a
[release of several downloads](#one-listing-several-versions-of-the-mod)). `sections` are README sections copied into the
listing's description (default none); `preselect` ticks optional mods by default; `pictures`
(`[{image, made, edited, of}]`) are the listing's own pictures, shown on its page and in DMM in place of the bundle's
previews, so new pictures need no new release and DMM offers no update for them. A picture is a JPEG, a PNG, or an
animated WebP (at most 2 MiB and 1920 px), which is served as itself beside a JPEG of its first frame: DMM and the
pages play it, and link previews and people who asked their system for less motion get the still. Optional keys:
`downloads_url` (default `base_url` + `files/`; may hold `{id}` and `{version}`), `media_url`, `download_origins`,
`icon`, `description` (one plain line up to 300 characters, which DMM's source directory shows under the name), `homepage`, `taxonomy` (a copy of `https://deadlockmods.app/v1/taxonomy.json`, to check hero and content-type
ids). The full list is at the top of `tools/source.py`.

From `bundle.json` a listing needs `release`, `date`, `hero_id`, `content_type` and an explicit `nsfw` (DMM hides an
unknown classification along with adult content); the tool refuses a spec without them and a zip whose paks do
not match what the spec says. A release zip holds only paks, readme, changelog and previews
([release.md](release.md)), so the spec names each mod's pak: `pak` (its path under the zip's top folder, with
`sha256` and `size`) or the mod's files' names, which `bundle.py` puts at the top. A zip from before that, with a
`mod-interchange.json`, is read from that file, and one built from another spec or release is refused.

The listing and the mod's page say which game builds the release was proven on in game, and only for the bytes in
the zip: the mod's proof ledger (`proofs.tsv` beside its `mod.toml`, an entry's `mod_toml` or the one beside the
bundle's folder, written by `magician prove`) is read, and a build counts when one complete proof of it holds the
sha256 of every VPK in the zip. `[proven] builds` names no bytes and is not read. A release whose paks have no proof
(a rebuild) says nothing about proofs; a re-prove after a game update shows on the next run without a new release.

## The command

```
magician source source.json [--out DIR] [--base-url URL] [--taxonomy FILE] [--prune]   # runs python -I tools/source.py
```

It writes `dmm-source.json` (the URL players add; also `.well-known/dmm-source.json` when the source is at the root of
its origin), `catalog.json`, `mods/<id>.json`, `mods/<id>/releases.json`, `media/<id>/*.jpg`, `files/<zip>` (when
downloads live on the same host), `index.html`, a page per mod (`<id>/index.html`), `feed.xml`, `sitemap.xml` and
`.nojekyll`. URLs inside the tree are relative, so the folder works wherever it is served. It writes only files it
wrote before (listed in `.dmm-source-files`) or new ones, never over anything else, so the folder can be a git
repository with its own README. Same inputs, same bytes.

DMM's repository has an offline checker for static sources with relative URLs:
`node examples/mod-source/check.mjs <out>`. A tree whose downloads live on another host is outside what it checks;
the tool runs the same rules on its own output (origins for every URL, artifact names, the component plan, the size
limits).

## What a listing is

One listing per bundle. The artifact is the release zip itself, with its size and SHA-256, so a player gets the same
bytes from DMM as from the landing page's download link. The installation plan is `components`: each mod of the
bundle names its VPK inside the zip, in load order; the skin is required, and an optional pak (a voice box, say) is
its own choice with `minSelections: 0`, unticked unless `preselect` names it.

Separate `.vpk` downloads were the other way. They would let a player who skips the voice box skip its bytes, but
the paks are three times the size of the zip (Maid Lash's is 111 MB, its zip 46 MB), one of them is over GitHub's
100 MB file limit, and the zip would still have to be hosted for the scene. The zip wins on every count that matters.

### One listing, several versions of the mod

A skin that comes in four colours is one mod to a player, so it is one listing, with the colour as a choice inside it.
The bundle says so in its `choice`, and each alternative is one of the bundle's mods:

```json
"choice": {"id": "colour", "label": "Colour", "of": ["red", "blue"], "default": "red"},
"mods": [
  {"slug": "red", "name": "Red", "description": "As first cut.", "order": 0, "zip": "skin-red-1.0.0.zip",
   "files": [{"name": "pak10_dir.vpk", "src": "red/pak10_dir.vpk"}]},
  {"slug": "blue", "name": "Blue", "description": "The late edition.", "order": 1, "zip": "skin-blue-1.0.0.zip",
   "files": [{"name": "pak10_dir.vpk", "src": "blue/pak10_dir.vpk"}]}
]
```

- **In DMM** the choice is one group with exactly one selection. DMM opens its picker on install, titled with the
  `label`, with the default already picked, and downloads only what the pick needs.
- **On the mod's page** the same choice is a picker above the Install button. The button's link names the download of
  the version picked, so DMM installs it without asking a second time, and the plain download link follows the pick too.
  With no script running, the button leads to DMM's own picker.
- **The downloads.** With each alternative in a zip of its own (the entry's `zips`, and each mod's `zip`), a player
  downloads the version they picked. Alternatives can also share one zip under different pak names; then everybody
  downloads all of them, and DMM always asks.
- A picture in the listing's `pictures` can be `of` one alternative: the page shows it while that one is picked. DMM's
  gallery has no such link, so there it is a picture like the others.
- An optional pak beside the choice stays a choice of its own.

A source can't run installation scripts, and a release zip carries none: a hero-page scene ships inside the pak as
far as a pak can take it ([release.md](release.md)). When the spec also lists `scenes` (the full scene, with the
page's lights), the listing's description links the zip and points at its README's pasted block.

## The pages

The tree is also a small website. `index.html` leads with the Add to Deadlock Mod Manager button, under the title and
the intro, with a line saying what one click does; then a card per mod, and at the bottom the source's address for
adding it by hand when the button does nothing. Each mod has its own
page at `<id>/` (the listing's `homepageUrl`, which DMM shows as "View post on <source name>") with its pictures, the
Install with DMM button, the same description DMM shows, every release with its notes and zip, and the checksum.
`feed.xml` is an Atom feed of releases. Every page carries Open Graph tags, so a pasted link shows the cover.

The look is the spec's `page` block: `title` and `intro` for the front page, `css` (a stylesheet appended to the
built-in one, which is written on a handful of variables), and `head`, `header` and `footer` (HTML files put on every
page, with `{root}` standing for the way back to the top of the tree). That is enough to make the pages one with the
site they are served from. `front` is one more HTML file, for the front page only: it goes at the end of the top block,
under the title, the intro and the Add button (or under the intro when `add_source` is false), for what the source
wants said before the cards, such as a notice or an offer. Pictures it shows are not copied: the site serves them
beside the tree. Per mod, `tagline`, `blurb` and `links` (a trailer) feed its card and page, and
`badge` (a short label such as `early`) is a pill beside the version on both. DMM has no badge, so a listing that must
say it is early says so in its description too.

Every picture can say how it was made. A preview in `bundle.json` takes `made`, one of a closed list (`game` In game,
`viewer` Source 2 Viewer, `tools` Workshop Tools, `sfm` Source Filmmaker, `blender` Blender render, `render` 3D
render, `drawn` Digitally illustrated, `ai` AI-generated), and `edited: true` when it was retouched or put together from several. A
picture an AI model changed is `ai`, whatever it started as. The pages show it as a small badge in the corner of the
big picture and the card's cover (the gallery's script changes it with the picture), in each picture's alt text, and
in the data. DMM shows the pictures with nothing on them, so the description carries one sentence: "How the pictures
were made: 1 and 2 are Blender renders; 3 to 8 are screenshots from the game." The point is trust: a player can tell
the skin as it will look in their game from a staged picture of it. An upcoming card's image takes `made` too.

The button is a plain link to `deadlock-mod-manager://sources/add?url=<descriptor>`: one click, no script, keyboard
reachable, full width on a phone, with a plus drawn inline (none of DMM's artwork). It is on unless the page block says
`"add_source": false`; `"add_source": {"label": "...", "note": "..."}` changes its words (plain text; the note takes
inline Markdown), so a store of skins can say "every skin here". The default note: "One click adds every mod here to
the mod manager's store. It flags each update." DMM never installs an update by itself, so the note does not promise
that.

`"add_source": {"shiv": true}` splits the button 70:30 with [Shiv](https://github.com/baxter-society/shiv), a second mod
manager that reads the same `dmm-source.json`. Shiv has no link that adds a source, but its window takes a pasted
`.json` address and opens it for review, so its half copies the address and says to press Ctrl+V in Shiv (read out by
a screen reader too). With no script, or no clipboard, that half is a link to the address on the front page. Nothing
else is written for it: one catalogue, one zip, one plan. It is off by default, for the reason below.

`upcoming` lists what is coming: `title`, `hero`, `when`, `note`, `image`. Each is a card on the front page. With
`in_manager` (plus `id`, `author`, `hero_id`, `nsfw`) it is also written as a listing with `availability:
"unavailable"`: DMM shows the card, picture and description and offers nothing to install. DMM has no "coming soon"
state, so the description says what it is. When the mod is released under the same `id`, that listing becomes the
download. With a `page` (its copy, the same simple HTML as a mod's page) and an `id`, it also gets its own page at
`<id>/`: the picture with its badge, the `tagline`, the copy, its `links`, and the button that adds the source, since
that is how a player gets it the day it is out. The listing's description is that copy (the `note` stays the card's
text), with its videos and how the picture was made, and its `homepageUrl` is the page. On release the mod's own page
takes the same address, so a link shared before the release keeps working.

A mod's `tagline` opens its DMM description, said once: DMM has no place for a tagline, and page copy that already
opens with it is not made to say it twice. The page shows it in its header, and the copy below it leaves it out.

### For search engines and agents

Each page carries schema.org structured data (JSON-LD) built from what the listing already says, so a search engine
or an agent reads the mod's name, author, version, dates, pictures, download and checksum without guessing. A mod
is a `SoftwareApplication` with its `downloadUrl`, `fileSize`, `softwareVersion`, `releaseNotes` and `installUrl`
(the Install with DMM link); the game is its `softwareRequirements`, and the zip a `MediaObject` under `encoding`,
the type that has a `sha256`. `datePublished` is the first release's date, `dateModified` the current one's. The
front page is a `CollectionPage` listing every mod's page. A picture that says how it was made is an `ImageObject`
with that as its `caption` and its IPTC digital source type (`screenCapture` for in game, `compositeCapture` for in
game and edited, `digitalCreation` for a render or a drawing, `trainedAlgorithmicMedia` for AI) as
`digitalSourceType`. The builds a mod was proven on are on the page and not in the data: schema.org has no property
for "tested on", and `softwareRequirements` would say the mod needs that build.

A link says what it is with `kind`. `"same"` is the mod itself on another site (its Nexus Mods page) and becomes
`sameAs`, which is how a search engine learns the pages are one work; `"video"` is a video of it (a trailer), a
`VideoObject` the mod is the `subjectOf`, and a Videos section of the description, so DMM lists it too. A link
without a kind is related material. All three are plain anchors on
the page with the label as their text, so give it the words a reader needs. The bundle's own `link`, when it points
off the store, is `sameAs` too.

```json
"links": [{"label": "Trailer", "url": "https://youtu.be/...", "kind": "video"},
          {"label": "Nexus Mods", "url": "https://www.nexusmods.com/deadlock/mods/123", "kind": "same"}]
```

`authors`, beside `mods` in the spec, maps an author, as `bundle.json` names them, to their own site
(`"authors": {"you": "https://example.com/"}`): the mod's page links the name with `rel="author"` and the data gives
the `Person` its `url`.

`sitemap.xml` lists the front page and every mod's page, each with the date of its newest release. A store served
under a path does not own its domain's `robots.txt`, so the site's owner adds one line to the one at the root (or
submits the sitemap in Google Search Console and Bing Webmaster Tools):

```
Sitemap: https://example.com/deadlock-skins/sitemap.xml
```

The head of each page also links the JSON it is a view of (`rel="alternate"`: the catalog from the front page, the
listing from a mod's page) beside the Atom feed. Every word is in the HTML without scripts; the gallery's script only
swaps the big picture when a thumbnail is clicked.

## What DMM shows of a source

Read from DMM's code at commit `7634a34` (December 2026).

- The source is an entry in the Mods Store's source menu beside GameBanana, with its `iconUrl` (a PNG, JPEG, WebP or
  GIF up to 128 KiB; the tool writes `icon` as a 256 px JPEG, or a PNG when it has see-through pixels, so a round icon
  keeps its corners on DMM's dark cards) and `name`. There is no banner, colour, font or theme for a source.
- DMM's source directory (the Mod Sources page) lists public sources players can add with one click: a card with the
  icon, name, `description` (two lines), the first picture of the first three listings that are not NSFW, in catalog
  order, the mod count, and how many players added it. A source gets there when a player adds it with "Suggest to the
  directory" ticked, or when its publisher pings `POST https://api.deadlockmods.app/api/v2/source-directory/ping`
  with `{"descriptorUrl": ...}` (unauthenticated, rate-limited; it also queues a re-check, which otherwise comes every
  six hours). Listing there needs a sha256 and size on every artifact, `isNsfw` on every listing and DMM's taxonomy
  ids, all of which this tool writes. A moderator's approval adds a Verified badge.
- A card is the first image, the title, the author and `updatedAt`. Only the first four `images` are fetched, each
  up to 2 MiB, as PNG, JPEG, WebP or GIF, and shown as a plain image, so an animated WebP plays on the card, on the
  mod's page and in the directory. The first is also the wide banner of the mod's page, cropped hard top and bottom,
  so lead with a picture that survives a letterbox. Listings appear in catalog order; there is no sorting, featuring
  or hero filter for a source.
- DMM keeps every listing with its pictures in one saved copy, at most 64 MiB with the pictures as text (a third larger
  than their files). A refresh that would pass it fails, and players keep seeing the last store that fit. The tool adds
  it up and refuses a tree over it.
- The description is Markdown (GitHub flavour) with links; images and HTML in it are dropped. No video, donation
  links, author pages, download counts, likes or comments: those are GameBanana's.
- An update is any change of release id or `contentRevision`. DMM looks every five minutes while it is open, for
  sources with an installed mod; opening the Store does not refresh a source. It shows an update badge and never
  installs an update by itself. Older releases can be read (the Changelog tab) but not installed.
- There are no release channels, drafts, schedules or unlisted mods. What is not in the catalog does not exist to
  DMM; `unavailable` is the one in-between state.
- Outside that directory, nothing in DMM helps a player find a source: they need its address or a `sources/add` link.

## The second reader: Shiv

Read from Shiv's code at v0.34.0 (December 2026). Earlier versions refused `components` plans and ignored `sources/add`
and `sources/install` links; **v0.34.0 supports both**, along with inline catalog listings without `detailUrl` or
`hashes.md5`. Keep the plan as `components` for the DMM reasons below. What still matters if you host behind a proxy
or object store:

- Shiv sends `If-Range` alongside `Range` when resuming an interrupted download, so a proxy or R2 Worker needs to
  honour `If-Range` with a strong `ETag` (or `Last-Modified`) and fall back to `200` on mismatch.
- Shiv lets players approve changed API or download origins in place, while still refusing redirects outside the
  accepted origins.

**Why the plan stays `components` for a mod of one pak**, which `manual` could describe too. Read from DMM at
`803aa96`:

- The mode is part of a published release: the same `contentRevision` with another mode is refused ("Installable
  content changed without a new contentRevision"), so changing it means an update with the same bytes.
- That update fails. DMM sends the installed mod's saved component ids with it, and a `manual` release accepts none
  ("Manual release cannot accept component selections"). The player has to delete the mod and install it again.
- With `manual`, DMM remembers the pak by its path in the zip. The top folder carries the version, so every update
  would ask the player which file to install.

## Updates

Build the new bundle and zip with `magician bundle --zip` (a new `release` in `bundle.json`), point the spec at the new zip and
run the tool again. The release's `contentRevision` is a hash of the zip's bytes and of the plan's ids and paths; the
release id is the version plus the start of that hash. New bytes are always a new release, and DMM offers it as an
update; a description, tag or screenshot change is not one. The previous release moves into `releases.json` (DMM's
Changelog tab). Its zip stays in `files/` for downloads already under way until `--prune`.

## Hosting

`magician source` keeps the descriptor, catalog and images relative so the same output works across three hosting
models:

1. **GitHub Pages (`files/` in the same site).** The simplest setup for a small catalog: a public repository with Pages
   on, publishing the folder the tool wrote (branch `main`, folder `/`). Zips go in `files/`: under GitHub's 100 MB
   per-file limit (git warns over 50 MB); the tool refuses a hosted zip over 100 MiB. A Pages site may be up to 1 GB
   with a 100 GB/month soft bandwidth limit, and each release adds its zip to repository history unless pruned.

   The descriptor, catalog and images must be served without a redirect: DMM does not follow redirects for JSON or
   media. A user site with a custom domain redirects `<user>.github.io` to that domain, and project sites follow it, so
   `base_url` must be the final address (`https://<custom domain>/<repo>/`, not the `github.io` one). Check with
   `curl -sI <base_url>dmm-source.json`: it must be `200`.

2. **GitHub Releases directly (`downloads_url`).** Point `downloads_url` at
   `https://github.com/<user>/<repo>/releases/download/{id}-{version}/` so large zips avoid GitHub Pages' 1 GB site
   and 100 GB soft bandwidth limits. A release download answers with a redirect to
   `https://release-assets.githubusercontent.com` (it has been `objects.githubusercontent.com` before). DMM follows
   artifact redirects only to declared download origins, so the tool declares both `https://github.com` and that host
   and prints what to upload where. The cost is that GitHub owns the redirect: if it moves to another host, downloads
   fail until the descriptor declares it, and any change to the declared origins makes every DMM player remove and
   re-add the source.

3. **Same-origin edge proxy (e.g. Cloudflare Worker + R2).** Keep `base_url` and the default `downloads_url`
   (`<base_url>files/`) unchanged so `networkOrigins` stays locked to a single host you own, keep GitHub Releases as
   the canonical archive, and route `/<repo>/files/*` through a Worker backed by R2 (zero egress, no 100 GB Pages
   limit, and historical releases keep answering `200`/`206` at their original URLs). When serving from an R2 Worker
   binding, handle `If-Range` explicitly with `head()` because R2 ignores `Range` whenever `If-Range` is present, and
   avoid `caches.default` + `response.clone()` on large zips (128 MB isolate memory limit, and `cache.put()` rejects
   `206`). Publish and verify new objects in R2 before updating the catalog so nothing is advertised before its bytes
   are downloadable. No changes to `magician source` are needed: it writes the same static tree as method 1.

## What has been proven

By test: DMM's offline checker passes on the tree, with and without an `unavailable` listing, and
`tools/test_source.py` holds the guards (spec checks, the same bytes twice, the revision moving only with the bytes,
history and pruning, foreign files untouched, GitHub release origins, proofs counted only for the zip's own paks,
the structured data against a hostile name, the sitemap). The
descriptor and listing shapes follow DMM's own validation code (`apps/desktop/src-tauri/src/providers/native_sources/`).

In the app, DMM `2.4.0-nightly.20261110` against a hosted source: adding the source by address, the Store listing with
cover, hero, tags, description, changelog and files, an install whose pak is the release's bytes, delete, and the
`sources/install` link from the page.

The checker and DMM's validation code accept the component picker with an optional pak, an update from one release to
the next, and the card of an `unavailable` listing.
