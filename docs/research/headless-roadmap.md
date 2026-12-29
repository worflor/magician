# Where the headless server can go

Research for `magician headless`, December 2026, against Deadlock build 6965. What others have built, what was proven on the real game, and what to build next. Only facts with a right answer belong in lint; nothing here judges taste.

## Proven on build 6965

| Fact | How it was shown |
|---|---|
| The engine's trace can be called with no byte signature | The class is found by its C++ type name in `server.dll`; `TraceShape` is slot 3 of its table |
| Hitboxes come back by name | `head_capsule`, `spine_0_capsule`, `spool_back` and so on, the model's own |
| A hero's movement hull hides its hitboxes | It is a keyframed body around them; leaving keyframed bodies out reaches the boxes |
| The server repeats itself | Two runs, 108,269 rays that met a hitbox: none differed by a hundredth of a unit |
| World rays see the map | A ray down met the floor at height 0, normal up; a level one met a wall, normal back along the ray |
| A broken hitbox is caught | Head box 1.5 times: `MOVED` at 17 of 17 moments, up to 12.6 units. Right hand's box removed: 17 of 17 |
| Released skins stay silent | Four skins and a pak that changes nothing: no `MOVED` at any of 17 moments |
| Jumping is exact arithmetic | 107 of the 109 tick-to-tick changes of vertical speed in a recorded jump scene are -12.5 units a second (800 / 64); the other two are the jumps |

## Who else is doing this

Ideas and facts are free to learn from; code is copied only where its licence allows, and none was.

| Project | Licence | The idea worth taking |
|---|---|---|
| [Deadworks](https://github.com/Deadworks-net/deadworks) | MIT | Trace layouts; a server can be hosted by a program of one's own |
| [modlock](https://github.com/hideouthq/modlock) | MIT | The physics query interface and its layouts |
| [CounterStrikeSharp](https://github.com/roflmuffin/CounterStrikeSharp) | GPL-3.0, facts only | Physics interfaces found by class name, not by pattern |
| [ModSharp](https://github.com/Kxnrl/modsharp-public) | AGPL-3.0, facts only | Functions found by the strings they mention, which survives updates better than bytes |
| [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat) | MIT | How collision is stored in `PHYS` blocks and `world_physics`: spheres, capsules, hulls, triangle meshes with their trees |
| [boon](https://github.com/pnxenopoulos/boon) | MIT | A demo file records bullets as the engine resolved them (start, impact, normal, bone, hit group): ground truth for any reimplementation |
| [awpy](https://github.com/pnxenopoulos/awpy) | MIT | Visibility from a BVH of the map's collision, with no engine |
| [DeadlockMCP](https://github.com/johnsusek/DeadlockMCP) | MIT | A way for a client-side script to report assertions back out of the running game |
| [Deadlock Mod Builder](https://github.com/OverseerAlbedo/deadlock-mod-builder) | AGPL-3.0 | Repairing a stale mod, not only reporting it |
| [deadlock-ai-mod-kit](https://github.com/UnExploration/deadlock-ai-mod-kit) | MIT | Three-way merge of a UI override across a patch |
| [dezlock-dump](https://github.com/dougwithseismic/dezlock-dump), [Source2SchemaDumper](https://github.com/GammaCase/Source2SchemaDumper) | none / MIT | Finding singletons through their tables; schema dumps to diff across builds |

None of them reads posed bone transforms without a byte signature. Magician does since 0.13.0, for the camera ([`@take`](../reference/headless.md#a-run-as-a-take)). Hit questions don't need it: the engine poses the skeleton itself when a trace asks.

## Roadmap

Each step is useful without the next.

| # | Step | How hard | Rules it unlocks |
|---|---|---|---|
| 1 | **Hitbox comparison** (done) | done | A hitbox added, removed, resized or moved; model bounds changed |
| 2 | **Floor and ground**: one `@ray` down at each scan, lowest hit box against the floor | small | A box under the floor where the game's is not |
| 3 | **Collision from files**: read `PHYS` in Magician, check it against the engine's rays on the same pose | medium | Without a server: hitbox set or hull differs from Valve's, a physics body on a bone that no longer exists, a ragdoll body with no parent |
| 4 | **More moments**: dash, slide, mantle, zipline, ragdoll on death; abilities that need a target | medium | The same hitbox and event checks over everything a hero does |
| 5 | **Fit the laws, then judge**: gravity, speeds and drag fitted from a record, so walking bots are judged by the law they follow and not tick by tick | medium | A movement constant changed; motion a mod made that no law of the game's explains |
| 6 | **Attachments in motion**: rays or bone reads at effect attachment points | medium, now that the bones are read | An attachment left behind, or inside the body |
| 7 | **Cloth**: the server doesn't simulate it. An offline solver from the model's cloth data, checked against the client | large | A cloth that blows up (distance from rest grows without bound), a cloth node with no parent |
| 8 | **Demo differential**: replay the engine's recorded bullets against our own file-based traces | medium | No mod rule; it proves step 3 correct |

### Where a small model earns a place

Steps 1 to 4 are exact: the server repeats to a hundredth of a unit, so a model could only add error. A model earns a place where the right answer exists but can't be written down, and the examples are cheap to make:

- **Is this cloth or clip about to explode?** Label by running the solver long; predict from the first few ticks. A few thousand weights, trained on deliberately broken copies of real models, held out by hero.
- **Which difference caused which symptom** when a patch breaks a mod.

It should first have to beat the plain rule (a threshold on energy or distance from rest) on held-out heroes, and ship with a fixed hash.

## The bet

A **shootability fingerprint**: for every hero and every clip, the set of boxes each of a fixed grid of rays meets at each tick, built from Valve's files once a patch. Then a mod's animation is checked in milliseconds with no server, patch notes gain an objective line ("Valve's head box moved 3 units on this hero"), and the server is kept for proving that the fast path agrees with it.
