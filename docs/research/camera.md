# A camera that knows what it will see

What was read before [the camera](../reference/camera.md) was built, what each paper gave it, and what was tried and left
out. December 2026, build 6965. "Read" means the paper itself; where only an abstract or a patent could be reached, it
says so.

The short answer: Magician knows the world a film is made of, so nearly every question about a shot has an exact or
nearly exact answer from rays and arithmetic. The one trained thing in it is a sum of five numbers.

## What was taken

- **Seeing: rays against the game's own triangles.** Oskam, Sumner, Thuerey and Gross, *Visibility Transition Planning
  for Dynamic Camera Control* (SCA 2009, [doi](https://doi.org/10.1145/1599470.1599478)), read through
  [its patent](https://patents.google.com/patent/US8576235B1/en), fills a level with overlapping spheres, works out ahead of
  time how well each sees each, and walks a camera through them. It is built for a game that must answer in
  milliseconds for a player who may go anywhere. A take is finished: everybody's place at every tick is known. So
  nothing is worked out ahead. The rays of one shot are cast against the map, every body and the hero's own hands, and
  that takes a second. What was kept is the idea that a path is worth what it hides against how far it travels. The
  method is our own, which also keeps it clear of the patent.
- **The path: a dynamic programme over the whole shot.** Bonatti, Zhang, Choudhury, Wang and Scherer, *Autonomous Drone
  Cinematographer* ([arXiv 1808.09563](https://arxiv.org/abs/1808.09563)), sums smoothness, occlusion, obstacles and the
  shot asked for, over a horizon the drone must predict. Ours is not predicted, so the best path through a grid of places
  at each moment can be found outright, then smoothed and looked at again. Occlusion as a cost over the whole path and
  never moment by moment is theirs.
- **Framing two angles.** Lino and Christie, *Intuitive and Efficient Camera Control with the Toric Space* (SIGGRAPH 2015,
  [HAL](https://hal.science/hal-01142876)), abstract only; read through Galvane and others, *Directing Cinematographic
  Drones* ([arXiv 1712.04216](https://arxiv.org/abs/1712.04216)). The toric surface holds the cameras that put two things
  at two points of the picture. With one hero it shrinks to a sphere, and what is left is turning the camera until the
  hero sits where the picture wants them, which takes a few steps of arithmetic. Two heroes in one frame is where the
  real thing would earn its place.
- **Whether a view is liked: five weights from people.** Secord, Lu, Finkelstein, Singh and Nealen, *Perceptual Models of
  Viewpoint Preference* (ACM TOG 2011, [paper](https://gfx.cs.princeton.edu/pubs/Secord_2011_PMO/)). They showed people two
  views of an object and asked which they liked, then fitted what is measurable. Their five-number model is used as
  printed: how much of the surface shows, a taste for looking down a little, the length of the outline, the size in the
  picture and the eyes. A difference of two scores is the share of people who would pick one over the other. They
  asked about single objects on a plain ground, and it shows: left alone, the model likes a hero's back, and to look
  down on them like a thing on a table. So a face and a lens near the hero's own height have rules of their own here, beside
  a clear outline, headroom, room in front of the way they face and nobody else's shoulder in the picture.

## What was read and left out

- **Occlusion foreseen in toric space.** Burg, Lino and Christie, *Real-time Anticipation of Occlusions for Automated Camera
  Control in Toric Space* (Eurographics 2020, [doi](https://doi.org/10.1111/cgf.13949)), abstract only. It guesses from shadow maps
  who is about to block the view, because a game in play can't know. A take does.
- **Steadying a path after the fact.** Grundmann, Kwatra and Essa, *Auto-Directed Video Stabilization with Robust L1
  Optimal Camera Paths* (CVPR 2011, [page](https://research.google/pubs/pub37041/)), abstract only. For footage whose
  camera shook. Ours is placed.
- **A picker written into a network's weights.** Takehi, Teoh, Zhang and Khattab, *Sparks of Weight-Space Programming*
  ([November 2026](https://rikiyat.github.io/blog/weight-space-programming/)): a language model writes the weights of small
  networks directly, and some play simple games better than ones trained for a hundred million steps. Two groups looked
  at it again within the month ([2611.21449](https://arxiv.org/abs/2611.21449), [2611.22055](https://arxiv.org/abs/2611.22055)); the
  second found that where the rule is known, a table or a plain procedure holds it in far less. That is our case.
  A viewpoint's worth here is a formula over things a ray measures, and working it out for every place costs under a
  second. Written into a network it would be the same formula, slower to check and harder to change. It would earn its
  place where the rule isn't known: a taste learnt from which shots get kept, once there are some hundreds of them.
- **Anomaly detection from good examples.** Roth and others' PatchCore ([arXiv 2106.08265](https://arxiv.org/abs/2106.08265),
  introduction read) learns what a part looks like from pictures of good ones and flags what doesn't. It needs the same view of the same thing, as on a
  factory line. Every film here is a new place, a new light and a hero in another pose, and the flaws met so far
  each had a plain measurement that finds them. Not tried.

## What was tried on our own films and left out

Each had to beat the plain rule it would replace, on films from the game.

- **Depth Anything V2 Small** (24.8 million weights, [Apache 2.0](https://huggingface.co/depth-anything/Depth-Anything-V2-Small-hf)),
  for things that come between the lens and the hero. The depth it guesses was fitted to the depth worked out from the
  map, and whatever came out twice as near was a stranger. It is good at it: no false alarm in 234 frames of six films, at 13 to 29 ms a
  frame on an RTX 3060. The plain rule (a hard outline, in nobody's place, that hides the set behind it) raised none
  either and found about as many of the discs painted into those films:

  | A disc for 8 frames, 60 of each, some half out of the picture or behind the hero | Plain rule | With the model |
  |---|---|---|
  | 15% of the picture | 28 | 23 |
  | 30% of the picture | 50 | 49 |

  A tie doesn't pay for a 99 MB file, PyTorch and a graphics card. It could come back for shots whose camera moves, where
  the plain rule has nothing to hold a frame against.
- **Telling the hero by their colours.** A histogram of the hero's colours, learnt from five films and tried on the sixth, to
  measure whether they showed. It said yes on 62 to 80% of the cells the hero was on and on 14 to 46% of those they
  weren't, since the street has the same colours. The matte pass answers the same question exactly, at the cost of a
  second film.

## Still research

- **The same shot with and without the mod**, frame against frame. The take, the camera and the clock are the same, so what differs is
  the mod. It would find a flaw nobody wrote a rule for. Effects are random from one play to the next, so the first job is
  to measure how much two films without the mod differ.
- **Real bones.** With each hero's bones at a tick, the forecast of a hand would be as exact as that of a wall.
- **Evidence on the surface.** Which triangles of a mod a pass has shown, how close and how squarely: the rays already
  say it. A pass could then list the parts nobody has seen yet.
- **Two in a frame**, with the toric surface, for a fight.
