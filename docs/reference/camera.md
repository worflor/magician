# The camera

What Magician knows about filming: how it works out what a camera in the game will see, how it finds a better place,
how it reads a film afterwards, and where every number in it comes from. The commands are
[`magician camera`](../../cinema/look.py) (`--help` has the options) and `magician sight` under it; the geometry is
[`crates/sight`](../../crates/sight/src/lib.rs). What was read before it was built, and what was left out, is in
[research/camera.md](../research/camera.md).

## In use

```
magician camera check shots.txt --take take.dem --marks marks.tsv --fix better.txt
magician camera find "hat|crown" --take take.dem --beat heavy --at 0.5 --dur 3
magician camera cover changed --take take.dem --beat home --mod <mod>          # the fewest stills that show all the mod changed
magician camera live all --take take.dem --beat run --dur 3                    # a camera that follows as the take plays
magician camera home stage.txt --actor Lash --map new_player_basics --fix better.stage   # where the hero should stand to be filmed at all
magician session film --out <dir> shots.txt --take take.dem            # puts a camera that sees it in every shot, films, then reads the films
magician camera seen shots.txt <dir>/film --take take.dem --retakes 3 --fix again.txt --pictures <dir>/flaws
magician camera compare shots.txt <dir>/film <other>/film --again <dir2>/film --take take.dem   # what differs between two films of one take
magician camera views angles.txt --actor Venator --map new_player_basics                       # a scenario's stills, before the game is opened
magician camera views <dir>/*/views.json --actor Venator --map new_player_basics --mod <mod>   # the stills of a pass; `magician session` runs it
```

`check`, `find` and `cover` start nothing: they need the take, the installed game's files and the mod's pak. Exit 0 when every
shot shows what it is of, 1 when one doesn't, 2 for usage. Six shots of a take take 20 to 30 seconds, most of it
reading the map and looking for other places. Only the map within 1400 units of a shot is read, and whoever is farther than
that from the line of sight is left out, so three places on the full `dl_midtown` with twelve heroes take 14 seconds.

**Who it is of** is `--actor NAME`, or `actor=` on a shot line. With neither, it is the first hero who is in the take from
the shot's start to its end, and the command says who.

**What to see** is `all`, `upper` (hip to crown), `face`, `changed` (what the mod drew otherwise than the game), a word of a mesh's or material's name (`hat|crown` for
either), `bone hand_R 8` (what is within 8 units of a bone), `ahead 30 160` (the air in front of the hero, where shots
and thrown things fly), or a region the mod names:

```toml
[regions]
hat    = "hat|crown"
mirror = { see = "mirror_glass", keep = "dark" }     # nothing may light it: `seen` watches it in every film
```

`changed` holds the mod's hero against the game's own in the same pose. A triangle is changed when it lies more than 0.4 units off
the game's surface, or on a part of it whose material looks otherwise: another shader or parameter, or a texture that holds
other pixels. A recompile, or a copy under another name, is no change. A part that is seen through, like a glass hand, is
aimed at when nothing solid is meant, and it never hides what is behind it.

On a shot line it is `see=`, with commas for spaces. `size=` and `from=` say how a found shot should be. `from=front` and `from=back` reach 50 degrees to
either side; `left` and `right` only 30, since the view from the front quarter nearly always looks better and would be picked for a side every time.
`clip=NAME[@S]` says which clip the hero is in by then. A recording doesn't hold poses, so without it they are taken to stand, and somebody curled up asleep
comes out low in the picture.

**Who puts the camera there.** A shot line can say only what it is of: `dash beat=dash dur=4 see=upper from=front`. With no
`pos`, `ang`, `bear`, `dist`, `height`, `look` or `off` it names no camera, and `check` gives it one that stands still for
the whole shot, far enough back that everywhere the subject goes is in the picture. When a move would show more, it is offered beside the still one. A camera somebody typed is left alone as long as it shows what the shot is of.

`session film` films the list `check` writes, kept as `film/shots.txt` with every line it replaced above the new one. So a
typed camera behind a wall is filmed from the place in front of it. `--as-typed` films the cameras as they are typed. Use it with the
first film's `film/shots.txt` for the second film of a `compare`: two films are only comparable from the same cameras.

**All of it.** `find` gives the best places to choose from, and they are often much alike. `cover` gives places that belong
together: the first shows the most, and each one after it adds the most to those before it. 400 points spread over the
target are looked at from every place a camera may stand, and one counts as shown when nothing hides it, it is in the
picture, and its surface is turned towards the lens by at least 20 degrees. After each it says how much has been shown of
what can be seen at all, and at the end how much no place sees: the inside of a skirt, the soles of the feet. It stops at
`--count` (6), or when one more would add less than 2%.

## A place to stand

The best camera there is can't film a hero whose back is in a corner. `camera home` looks at the place itself. It takes a plan
(its first `home` is where the hero starts) or a typed `X,Y,Z,PITCH,YAW`, goes over every place within `--within` units (800) that the
hero could stand on, and orders them by:

- how many of the places a camera could stand round them see all of them, for the size of picture asked for (`--size`);
- the same for the side they face, since most shots are from there;
- whether they have room for what the plan does. The keys a plan holds are walked at that hero's own speed, checking
  headroom up to their crown against overhangs and intermediate ground against pits, and each path is judged by its
  tightest stop along the way as well as its end;
- staying near the requested level when open ground exists there, and how far they are moved. A place close by is
  preferred to one a little better across the street.

```
as typed: a camera sees all of them from 79% of the places round it, 58% where the plan takes them; they have no room to do what the plan does
better:
  home 1396 -1306 0 30 39       100% of the places round it, 168 units away
```

`--fix` writes the plan with every `home` on that spot moved and turned together. `--pictures DIR` saves clay previews of
the typed spot and each candidate (`home_there.png`, `home_1.png`, ...). A place the plan would walk into a teleporter
or a pit from is passed over. Exit 1 when there is a better place than the one typed, 0 when it is as good as any.

In a plan, `home near X Y Z PITCH YAW` says that the spot is only a neighbourhood. A session finds the place before it plays the
plan, and keeps the plan it played beside its frames. Plain `home` stays exactly where it is typed: before the launch the
session says when somewhere near would do better, and plays it as written.

## A live camera

`find` plans with the whole take in hand. `camera live` doesn't read ahead: [Cue-T](../../crates/cuet/README.md) places the
camera moment by moment from what has happened so far, against the map's own triangles and the other bodies, as it would
during a match. It knows how tall the target is and how far it reaches to the sides, and stands back until all of it is in the picture, so
a small hero with a long tail is framed as well as a big one. When the take says which side everyone is on, teammates are kept
out of the fight framing while still kept clear of. `--size` stands it closer or farther and `--from` keeps it on one side. What comes back is judged like any shot, and written as a scene `film.py` can film, with any mid-shot cuts marked `cut = true` so the path stays a cut rather than crossing between angles. `--mode` says what the
shot is for: `universal`, `skill`, `tactical`, `drama` or `continuity`. A film can crop the game's lens but not widen it, so no mode is
wider than that.

It is stepped 64 times a second. A step against a map takes under a millisecond.

## What is known, and what is a forecast

| | From | Good to |
|---|---|---|
| The set | The map's own files: world nodes, props, breakables and their collision | What the game draws. Effects, decals and moving scenery are not in it |
| Where everybody stands and looks | The take: a recording, through Boon, or [a run of the game's server](headless.md#a-run-as-a-take) | The take's own ticks |
| How the cast is posed | The hero's own clips on its compiled model, the mod's when it has one. A hero who has stood about for a while is in another idle than one who just fought (`out_of_combat_stand_idle` after `weapon_stand_idle`), and a recording says neither which nor how far in, so a shot's moments go through four poses of each and a camera has to do for all of them. Everybody is bent to where the take says they look, up or down, with the hero's own aim clips laid on as the game's `hero_aim` graph does it. `--clip NAME[@S]` names one pose, as it is in its file. The rest of the cast hold `weapon_stand_idle` | A hand's width for somebody standing, a limb's for somebody casting or running |
| The same, in a take from the server | Every bone as the animation graph held it, at each moment looked at | The game's own pose, without cloth and what else only a client moves |
| The camera | The shot line or the scene | `spec_goto`'s |
| What flies through | Nothing | Not forecast. The film says |

So `check` gives a forecast, and says so. `seen` gives measurements, except how much of the target showed, which it
takes from the forecast unless there is a matte. A forecast is never printed as if the film had said it.

**The lens.** The spectator's lens is 90 degrees across a 4:3 picture whatever the window's shape: 73.74 degrees up and
down, 106.26 across at 16:9. It was measured by laying the worked-out edges of the set on six films (build 6965,
`new_player_basics`): they fall on the film's own edges to within two cells of 320 by 180.

## What makes a shot wrong

`check` sends a shot back for these, each with who, when and how much. They are advice about a picture, not rules of the
game: a shot nothing better was found for is filmed as it is.

| Line (`plan::lines`) | Value | Why there |
|---|---|---|
| A moment is hidden under this much of the target in sight | 50% | Half a hat still reads as a hat |
| Hidden for this much of a shot | 15% | Half a second of three: a passer-by is a flaw, a hand crossing for four frames isn't |
| One thing in front takes this much of the picture | 12% | The training dummy that spoiled a real shot took 33%; the good shots of that pass had 0.3% at most |
| The subject gets this many times farther away | 1.8 | An anchored camera whose subject dashed off went from 72 to 153 units, 2.1 times; none of the good shots got past 1.3 |
| The target is a speck under this much of the picture | 0.04% | 830 pixels at 1080p |
| A found place keeps this much of the target at its worst | 85% | What shows, not what could: half of any body faces away and isn't counted |

A camera also needs 10 units of clear room round it, and can't stand in a wall or in somebody.

**A whole pass.** Each shot can be fine and the pass still miss the point, so `check` and `seen` end with a `note:` for what
three or more shots of one thing have in common (`together` in the JSON). A note never changes the exit code: a pass of
one side can be what you wanted.

| Note | When |
|---|---|
| Most of the shots don't show it, and what is in the way | Half of them or more |
| They look at it from far above or below | Half of them or more, past 50 degrees from start to end |
| They are all from one side | Every camera is inside 90 degrees round the hero. Not said of a face, which has one side, or of `ahead` |

**Two scores, kept apart.** *Can you see it* is the share of the target in sight, and it is a floor: no picture is offered
because it is pretty. *Is it lovely* only orders the places that see. It is Secord's five-number model of which view of
a thing people pick, times how well the outline stands clear of what is behind it, headroom, room in front of the way the
hero faces, a face that shows, a lens near their own height, and nobody else in the picture. "88 people in 100 would pick
it over yours" is that model's own unit: people were shown pairs. It was fitted on single objects, so read it as a hint.

**Other places.** With `--count`, the places given beside the best are other views of it: at least 35 degrees round the
target from one another, and never one that makes less than 35% of the best one's picture. There can be fewer than you asked for.

**A move** is offered when no still place sees the target all the way through. It is planned over the whole shot at
once: which way round the subject sees it, which looks better, and where no wall stands between one moment and the next.
Then it is smoothed into the path that jerks least while staying as near, kept 10 units off walls and people, looked at
again and written as a scene for [`film.py`](../../cinema/README.md). The camera's own
choices are kept to about 160 units a second. It goes faster only with a subject that does, and eases into a dash no more
than it can without being left behind.

## The stills of a pass

A scenario's `@shot`, `@turntable` and `@orbit` pictures come from the player's own camera, and a camera offset with a slip in it
films a street with nobody in it. So the scenario keeps where the camera and the hero were for each still (`views.json` in its folder), and
at the end of a pass `camera views` says in `index.md` which stills don't show what they are of. It is advice: a pass is never failed for it.
It needs no take and no Boon.

A scenario can be asked about before it is run, `camera views angles.txt`, and `magician session` does that before it launches the game. A still
there names its line. What it can't tell ahead it counts and says why: the mouse has turned the view, the inspect orbit is on, or a key
has moved the hero since the last `setpos`.

- **The player's camera ahead of time** is on the hero's model. `standing_pivot` is what it turns about, and `far_00`, `far_01` and `far_02` are where it
  is while the player looks level, straight down and straight up; between them it goes from one to the next. With the camera overrides on it is the typed
  offset from a place 86 units above any hero's feet. The hero comes down to the ground they were set over, and a wall behind them brings the camera in front of it.
  Held against `spec_pos` for 96 stills of Lash and Haze on build 6965, it was 1.5 units out on average, at most 4 without the overrides and 10
  with them.

- **Where they were** is what `spec_pos` and `getpos_exact` print: the view with the camera overrides and the inspect orbit in it, and
  the hero's place and heading, both of one moment. They are typed in front of the scenario's next command, so they take no step of their
  own. A still whose view the mouse turned before anything was typed is counted as not known. Bursts aren't looked at. A take
  can't answer this: it runs on the game's time, and slow motion put one 22 seconds away from the clock.
- **What a still is of** is the hero, or whichever of them it shows best when a bot of the same hero is there too. A bot counts where
  `ent_setpos` put it, while `citadel_bot_brain_disable_movement 1` holds it there. A close-up crops on purpose, so a hero is
  missed when under 3% of them is in the picture, or when over half of what is in it is behind something.
- **`@show hat|crown`** in a scenario says what the stills after it are of, in the words of `--see`. A part is also missed when less than half of it is
  in the picture and it fills less than a tenth of that. Three or more stills of one part are spoken of as a pass (above). `@show nothing` is for stills of something
  else, a menu or an effect, and `@show all` goes back to the hero.
- **The lens** is the spectator's, 90 degrees across 4:3, unless the camera overrides are on. Then it is `citadel_camera_override_fov`, which
  the game holds to 50 to 150: a scenario that asks for 40 is filmed at 50. Both were read off stills by laying the set's
  worked-out edges on them (build 6965).

## What a film is read for

`seen` lays the forecast on the film, at 320 by 180.

**A scene's films.** `check`, `seen` and `compare` take a scene file of the [film kit](../../cinema/README.md) where a shots.txt could
stand. The scene names its take, and each shot is of the actor its camera goes by, or of what it says itself (`see = "hat"`).
`seen scene.toml` finds what `film.py` rendered, and `film.py` runs it after every render. The render has the whole picture, since
its zoom is a crop the encode makes later, so it is judged without the zoom. The first render it was tried on, eight shots of
slow motion by the realtime route, stood still in seven of them, up to 3 seconds in all.

**When.** A recorder takes its time to start and a console its time to be typed into: over 27 films the take began to
run 0.55 to 0.8 seconds into the film, and on a busy machine it had sometimes begun before the film did. So each
film's clock is read off its own picture: it opens on the paused take, where nothing moves but the grain, and the
first thing to move is the start. Where that can't be seen, `seen` says the times are loose and won't count a matte on
them.

| Said | How it is told | What it can't tell |
|---|---|---|
| The film was cut off | It ends more than 0.4 s of the take before the shot does (a full drive, a recorder that was stopped). It is filmed again as it is, and nothing else is said about it | |
| The film stands still | The game draws its grain anew in every frame, so a frame that is the last one again to the cell was never drawn. A third of a second of them, and the shot is filmed again as it is. 7 of 32 films had one, three of them filmed while this toolkit was being compiled: leave the machine alone while it films | |
| The camera wasn't where the shot put it, or a menu covers the picture | The set's worked-out edges on the film's edges, against the same edges moved elsewhere. Eleven films against eleven forecasts: each fitted its own by at least 0.18 of the picture's spread of steepness, none of the 110 others by more than 0.09, and the line is 0.12. A fit within two cells only has to be the best there is and stand 0.08 above everything four and five cells off, since a wall of the same windows over and over fits almost as well a window along. The right camera of 45 more films always stood 0.095 or more above that; of 88 wrong ones, none that came so close stood more than 0.064 | A picture with hardly any set in it: it says so |
| Something looms | A thing with a hard outline that is in nobody's worked-out place, hides what is behind it and fills 12% of the picture. Held against the shot's usual picture and against the few seconds round the frame. Light has no outline of its own and hides nothing | What crosses the hero's own body, and anything in a shot whose camera moves. No good film raised one. Of discs painted over films for 8 frames, it found 28 in 60 at 15% of the picture and 50 in 60 at 30% |
| The hero blinks | Their brightness jumps, by more than 22 of 255 in a tenth of a second and three times what the rest of the picture does, at least four times over at least a second, on a beat | A flicker that is over in under a second, and a hero who runs too small or too fast for their worked-out place to hold them |
| A material is missing | The game's error material is flat red (`error.vfx`, tint 1 0 0), and nothing else on a hero is that red with no green or blue at all | A missing texture that falls back to white or grey |
| An effect is missing something | The red and orange checkers the game draws instead, both at once | |
| A region that must stay dark lit up | The dark patch of its shape with something brighter round it, near where it was worked out to be, followed frame by frame by its surround | A shot too wide to show it: come within a couple of metres. It says which films could tell |

Everything here points at a time, a place in the picture and a frame. None of it accepts a film: that takes someone who
looked.

**Which flaw gets a retake.** A blocked view, a wrong size, a camera that was elsewhere or a thing that loomed is the
shot's to put right, and gets one, at most `--retakes` a pass, the shots that show least first. A blink, a missing
material or a lit region is the mod's, and filming again won't change it. Where the checkers are, so is what looms.

`magician session film` does this while the game still has the take up: it looks, films the retakes once
(`film/again.txt`), looks at those, and only then gives the game back. A shot that no place would do better for isn't
filmed again and leaves its turn to the next: ask for another side or moment of it. A retake that is no better is left at
that, with both films kept. With `--retakes 0` the films are looked at after the game has closed, and the lines to film
are in `film/retakes.txt`.

**Two films of one take.** A take plays back the same every time, so two films of the same shot of it can be held against
each other: with a mod and without, or before a change and after. `compare` sets both clocks by the picture, again after
every moment one of them stood still, and calls a cell different when what it shows is outside everything the other film
shows a cell and a frame either way of there.

Not all of it plays back the same. Snow falls anew, and so do the sparks and smoke of an ability, and those can cover a
hero whole: in three films of one take with the same paks (build 6965, a hero flying past three cameras onto a zipline),
nothing differed until the zipline's burst, and in it up to all of him did. So `--again` takes a third film, a second one of
what the first is of. Where those two differ, and 3 cells round it, nothing is said, and he is called different only when he
differs by a third as much again as they do. Against that:

| Three shots of the take | Said |
|---|---|
| The same paks, a third time | The same on the hero in all three |
| No mod | Different in all three, at 7 of the 10 moments he could be judged at |
| The version whose zipline clip was changed | Different in two, at the moment he reaches it, and the same in the third |

He can be judged when he takes 0.2% of the picture and the burst leaves half of him. The lines were set on this one take, so
look at the picture `--pictures` saves of the place. Without `--again` it says that some of it may be chance.

**The matte.** `matte` writes the mod's pak with the target painted flat magenta and the rest of the hero flat green, in
the game's own unlit material. The same shots of the same take filmed with it say where the target really was, with
the game's own poses, cloth and passers-by. `seen --matte` counts it. It costs a second pass of the seat and is the
only thing here that measures what showed. The pak is for filming on the machine that made it.

## `magician sight`

`magician sight <question.json | -> [--pictures DIR] [--passes DIR] [--matte OUT_dir.vpk]`. `look.py` writes the question and
reads the answer; anything that knows where everybody stands can ask one.

```json
{"schema": "magician.sight.question/1", "map": "new_player_basics", "aspect": 1.7778, "paks": ["C:/mods/x_dir.vpk"],
 "cast": [{"name": "Lash#0", "hero": "Lash", "clip": "weapon_stand_idle"}, {"name": "TargetDummy#5", "model": "models/..."}],
 "shots": [{"name": "close", "see": "hat|crown", "find": true, "from": [0, 50], "tall": [80], "count": 3,
            "samples": [{"t": 0.0, "cam": [120, 40, 70, 5, 200], "at": [[0, 0, 0, 90], [60, 10, 0, 180]]}],
            "film": {"file": "close.mkv", "matte": "matte/close.mkv", "width": 1920, "height": 1080, "fps": 60, "matte_fps": 30,
                     "zero": 4.75, "speed": 0.4, "dark": [{"name": "mirror", "see": "mirror_glass"}]}}]}
```

The cast's first member is the subject; a cast entry may carry `team` (number or name) so a live director keeps teammates out
of fight framing. A sample is one moment: seconds into the shot, the camera (x, y, z, pitch, yaw and
maybe a zoom; none when a place is wanted) and where each of the cast stands (x, y, z, yaw; `null` for somebody who isn't
there). A shot with `"live": true` (or a mode's name) needs no `cam`: Cue-T places the camera from the samples up to each
moment, and the answer's `path` says where (x, y, z, pitch, yaw, zoom, with `"cut": true` on moments the director cut to another place). In place of `cam`, `player` is the camera one of the cast looks through: `who` (their place in the cast), `view` (pitch, yaw), `zoom` and, with the
camera overrides on, their `offset` (forward, left, up); everybody in that sample comes down to the ground. `bones` says how each of the
cast is held at that moment (`null` where it isn't known): for every bone of their model in its own order, its place against its parent, its size and its turn (x y z w), as `@take` writes them. `clip` stands in for the rest. `film.zero` is the film's second at which the shot starts and `speed` how much of the shot a film's second holds;
with `film.warm`, the film seconds the take plays before the shot, the start is read off the film and `zero` is for when it can't be.
`film.against` is another film of the same shot of the same take and `film.twin` a second one of what `film.file` is of, with
`against_fps` and `twin_fps`. `find` with `"still": true` gives places that don't move, for the whole of where the subject goes. `cover` in place of `find` asks for places that show all of it between them.

`home` asks where the first of the cast should stand, with or without shots beside it: `near` (x, y, z, yaw), `within`, `scale` (the size of the
pictures), `count` and `paths`, the ways a plan takes them as places [ahead, left, up] of where they start. The answer's `home` has `typed` and `found`: `at`,
`yaw`, the shares `open`, `front` and `along`, the `room` round them in units and `fits`, whether the paths are clear.

The answer (`magician.sight/1`) has, for each shot, `typed` (`seen`, `worst`, `hidden_for`, `people`, `wrong` in words, and
`looks`: every moment with what hid it and what stood in front), `found` (the same for each place found, with its `path`,
`lovely` and `picked_over_typed`), `path` for a live shot, with `cover`, `shown` after each of them and `never`, the share none sees; and `film` (`camera`: `there`, `elsewhere` or `can't tell`; `shown`, `shown_worst`, `hidden_for`
from a matte; `began`, the film's second at which the take began to run; `stuck`, where it stood still; `dark`;
`against`, with `read` and its `moments`: `on` and `off` the subject, `own` the same two between the twins, `chance`, the share round
the subject they differ in, `size` and `place`; `flaws`, each with `kind`, `from`, `to`, `look_at` in the film's seconds, `share`, `place` and `says`). `notes` says
what couldn't be read: a map with no geometry, a hero whose model wouldn't open and has a box standing in.

`--passes` writes the forecast of every moment as a renderer would, 320 by 180: `<shot>.id.raw` (a byte a cell: 0 nothing, 1
the set, 2 the subject, 3 the target, 4 and up the rest of the cast) and `<shot>.depth.raw` (32-bit depth, along the lens's axis).

## Held against the game's own rays

2,200 lines of sight, 200 from each of eleven real shots' cameras, were cast in the server's physics
([`@ray`](headless.md#scripts-and-the-record)) and here. Of the 1,480 that met something within 400 units, where a
subject and what blocks it stand, 90% stopped within 2 units of each other, 94% within 3% of the distance and 98%
within 10%. Every line the forecast stopped, the server stopped too. What is left is mostly what physics is for: a
chair or a crate is a plain hull there, and players' walls stand where nothing is drawn. So the forecast keeps the
drawn triangles for what is seen.

A small thing in a hand is the hard case. It was painted and filmed again in seven shots. The share of it the forecast
expected, and the share counted:

| | Standing | Reload | Two casts from behind | Cast from the front | Run | From the hero's far side |
|---|---|---|---|---|---|---|
| Forecast | 88% | 89% | 89%, 89% | 78% | 72% | 38% |
| Counted | 77% | 85% | 77%, 79% | 64% | 66% | 40% |

On average it is close. Moment by moment it isn't: in every cast the hand sweeps the thing behind the body for a
moment, down to 1 to 24% of it, and one still pose can't know that. A take from the server has the pose of every moment.

## Where it is weakest

- **Poses in a recording.** A recording says where everybody stood and looked, not how they were posed, so they stand in
  their own idles, bent to where they look, unless the shot names a clip. A cast, a slide or a run moves a hand or a coat
  by as much as a limb's length, so a small target in a hand is forecast to within that. The matte measures it. A take
  from [the game's server](headless.md#a-run-as-a-take) has the game's own pose and no such gap.
- **What flies.** Cards, bolts and smoke aren't forecast. `see = "ahead 30 160"` keeps the air they fly through in
  the picture.
- **Doors and breakables** are where the map file has them, whatever the match did to them.
