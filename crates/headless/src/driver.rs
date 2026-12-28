//! What happens at the top of the server's update loop.
//!
//! The engine finishes a tick and asks to sleep until the next one is due; the host answers that call (`host::clock`)
//! and hands the moment to `Driver::tick`. Nothing of the game is running then: the driver writes down what the tick
//! changed, reads what a test has asked for since, and types the next command, which the engine takes at the start of
//! the next tick.
//!
//! The record (`ticks.jsonl`) is one JSON object a line, each with its `tick`:
//!
//! ```text
//! {"tick":1,"schema":"magician.headless-ticks/1","world":true}
//! {"tick":9,"time":0.1406,"new":{"206":{"class":"CCitadelPlayerPawn","kind":"player","name":""}},"set":{"206":{"m_iHealth":600}}}
//! {"tick":10,"time":0.1562,"set":{"206":{"m_iHealth":588}},"gone":[207]}
//! {"tick":10,"did":"citadel_bot_shoot 1"}
//! {"tick":12,"mark":"shooting"}
//! ```
//!
//! Every tick with something watched has a line. `set` holds only what changed, so a reader keeps the last value of
//! each field.

use crate::mem::Memory;
use crate::scan;
use crate::script::{self, Line, Test};
use crate::trace::{Query, Tracer, EVERY_SET, SOLID, UNSEEN_VOLUMES};
use crate::world::{quote, Entity, Value, World};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write;

/// The console the engine reads: the process's own, or a test's.
pub trait Keys {
    /// Has the engine taken everything typed so far?
    fn is_read(&self) -> bool;
    fn type_line(&self, line: &str);
}

/// Where a script's lines come from, and what holds the server still while there are none.
pub trait Lines {
    fn new_lines(&mut self) -> Vec<String>;
    /// Called over and over while the server is held.
    fn pause(&mut self);
}

enum Waiting {
    /// Until this tick.
    Tick(u64),
    /// Until the game's clock is at this many ticks.
    Clock(u64, String),
    /// Until this tick, then stand still for the next line.
    Hold(u64),
    Until { who: String, path: String, test: Test, value: f64, from: u64, limit: u64, line: String },
}

pub struct Driver<K, L, W> {
    keys: K,
    lines: L,
    out: W,
    /// The entities, once found; or why they can't be read on this build.
    world: Result<World, String>,
    queue: VecDeque<String>,
    waiting: Option<Waiting>,
    /// The script waits for something that isn't in the world yet.
    absent: bool,
    watches: Vec<(String, Vec<String>)>,
    last: HashMap<usize, (Entity, BTreeMap<String, String>)>,
    clock: Option<(Entity, f32)>,
    tick: u64,
    /// Turns of the loop before the map was up.
    early: u32,
    /// The server's physics, or why it can't be asked.
    tracer: Result<Box<dyn Tracer>, String>,
    /// The map it plays on, when that is known.
    map: Option<String>,
}

/// A skeleton is thousands of numbers, and a sixteenth of a second is as close as a camera looks: its bones are written
/// every fourth tick.
const BONES_EVERY: u64 = 4;

/// How many turns of the loop may pass with no entity before it is said that they can't be found: the engine turns a
/// few times before it loads a map, and loads it within one.
const EARLY: u32 = 2000;


impl<K: Keys, L: Lines, W: Write> Driver<K, L, W> {
    pub fn new(keys: K, lines: L, out: W, world: Result<World, String>) -> Self {
        Driver { keys, lines, out, world, queue: VecDeque::new(), waiting: None, absent: false, watches: Vec::new(), last: HashMap::new(), clock: None, tick: 0, early: 0, tracer: Err("no physics was looked for".into()), map: None }
    }

    /// Give it the server's physics, for `@ray` and `@scan`.
    pub fn with_tracer(mut self, tracer: Result<Box<dyn Tracer>, String>) -> Self {
        self.tracer = tracer;
        self
    }

    /// Say in the record which map this is.
    pub fn on_map(mut self, map: Option<String>) -> Self {
        self.map = map;
        self
    }

    /// Ticks since the map was up.
    pub fn ticks(&self) -> u64 {
        self.tick
    }

    /// Whether the script waits for something that hasn't come yet. What it is made from is read from the disk, which
    /// takes real time however fast the game's clock goes.
    pub fn awaits_arrival(&self) -> bool {
        self.absent
    }

    /// A tick has ended. `Err` is a script that can't go on; its reason is in the record too.
    pub fn tick(&mut self, mem: &dyn Memory) -> Result<(), String> {
        if let (0, Ok(w)) = (self.tick, &mut self.world) {
            if !w.is_up(mem) {
                self.early += 1;
                if self.early < EARLY {
                    return Ok(());
                }
                self.world = Err("the entity system no longer keeps its entities where they were looked for".into());
            }
        }
        // tick 1 is the first of the map
        self.tick += 1;
        if self.tick == 1 {
            let why = self.world.as_ref().err().map_or(String::new(), |e| format!(",\"why\":{}", quote(e)));
            let map = self.map.as_ref().map_or(String::new(), |m| format!(",\"map\":{}", quote(m)));
            self.write(&format!("\"schema\":\"magician.headless-ticks/1\",\"world\":{}{why}{map}", self.world.is_ok()));
        }
        let wants = !self.watches.is_empty() || matches!(self.waiting, Some(Waiting::Until { .. } | Waiting::Clock(..)));
        let now = match &mut self.world {
            Ok(w) if wants => w.entities(mem),
            _ => Vec::new(),
        };
        self.observe(mem, &now)?;
        self.absent = false;
        self.go_on(mem, &now)?;
        let _ = self.out.flush();
        Ok(())
    }

    fn write(&mut self, body: &str) {
        let _ = writeln!(self.out, "{{\"tick\":{},{body}}}", self.tick);
    }
    fn fail(&mut self, why: String) -> Result<(), String> {
        self.write(&format!("\"error\":{}", quote(&why)));
        let _ = self.out.flush();
        self.queue.clear();
        self.waiting = None;
        Err(why)
    }

    /// The game's own time: the latest an entity was simulated at.
    fn time(&mut self, mem: &dyn Memory, now: &[Entity]) -> Option<f32> {
        const FIELD: &str = "m_flSimulationTime";
        let world = self.world.as_mut().ok()?;
        let mut read = |e: &Entity| match world.read(mem, e, FIELD) {
            Ok(Some(Value::Num(t))) => Some(t),
            _ => None,
        };
        if let Some((e, was)) = &mut self.clock {
            if let Some(t) = now.iter().any(|n| n == e).then(|| read(e)).flatten().filter(|t| t > was) {
                *was = t;
                return Some(t);
            }
        }
        // the one it was read from stood still or went away: whichever is latest now
        let best = now.iter().filter_map(|e| read(e).map(|t| (e.clone(), t))).max_by(|a, b| a.1.total_cmp(&b.1));
        self.clock = best;
        self.clock.as_ref().map(|c| c.1)
    }

    /// Write what the watched entities changed.
    fn observe(&mut self, mem: &dyn Memory, now: &[Entity]) -> Result<(), String> {
        if self.watches.is_empty() {
            return Ok(());
        }
        let time = self.time(mem, now);
        let (mut new, mut set, mut wrong) = (Vec::new(), Vec::new(), None);
        for e in now {
            let paths: Vec<&String> = self.watches.iter().filter(|(who, _)| e.is(who)).flat_map(|(_, p)| p).collect();
            if paths.is_empty() {
                continue;
            }
            // an index used again is another entity; one that has got its name is told again
            if self.last.get(&e.index).is_none_or(|(k, _)| k != e) {
                self.last.insert(e.index, (e.clone(), BTreeMap::new()));
                new.push(format!("\"{}\":{{\"class\":{},\"kind\":{},\"name\":{}}}", e.index, quote(&e.class), quote(&e.kind), quote(&e.name)));
            }
            let (Ok(world), Some((_, seen))) = (&mut self.world, self.last.get_mut(&e.index)) else { continue };
            let mut changed = Vec::new();
            for p in paths {
                if p == "bones" && !self.tick.is_multiple_of(BONES_EVERY) {
                    continue;
                }
                match world.read(mem, e, p) {
                    Ok(v) => {
                        let v = v.map_or("null".to_string(), |v| v.json());
                        if seen.get(p) != Some(&v) {
                            changed.push(format!("{}:{v}", quote(p)));
                            seen.insert(p.clone(), v);
                        }
                    }
                    Err(why) => wrong = Some(why),
                }
            }
            if !changed.is_empty() {
                set.push(format!("\"{}\":{{{}}}", e.index, changed.join(",")));
            }
        }
        let gone: Vec<usize> = self.last.keys().copied().filter(|i| !now.iter().any(|e| e.index == *i)).collect();
        for i in &gone {
            self.last.remove(i);
        }
        let mut body = format!("\"time\":{}", time.map_or("null".into(), |t| Value::Num(t).json()));
        for (what, list) in [("new", new), ("set", set)] {
            if !list.is_empty() {
                body += &format!(",\"{what}\":{{{}}}", list.join(","));
            }
        }
        if !gone.is_empty() {
            body += &format!(",\"gone\":[{}]", gone.iter().map(usize::to_string).collect::<Vec<_>>().join(","));
        }
        self.write(&body);
        match wrong {
            // a field that isn't there would read as one that never changes
            Some(why) => {
                self.watches.clear();
                self.fail(format!("@watch: {why}"))
            }
            None => Ok(()),
        }
    }

    /// Where the first entity that is `who` can be hit, as a record line's body.
    fn scan(&mut self, mem: &dyn Memory, who: &str, step: f32) -> Result<String, String> {
        let Ok(world) = &mut self.world else { return Err("the entities can't be read".into()) };
        let tracer = self.tracer.as_ref().map_err(String::clone)?;
        let e = world.entities(mem).into_iter().find(|e| e.is(who)).ok_or_else(|| format!("there is no {who}"))?;
        let origin = match world.read(mem, &e, "m_CBodyComponent.m_skeletonInstance.m_vecAbsOrigin")? {
            Some(Value::Vector(v)) => v,
            other => return Err(format!("it has no place to scan at ({other:?})")),
        };
        // the box round the entity that a ray has to cross before the engine looks at its hitboxes, from its origin
        let mut bounds = [[0.0f32; 3]; 2];
        for (b, field) in bounds.iter_mut().zip(["m_pCollision.m_vecSurroundingMins", "m_pCollision.m_vecSurroundingMaxs"]) {
            if let Some(Value::Vector(v)) = world.read(mem, &e, field)? {
                *b = v;
            }
        }
        let mut name = |hitbox: usize, bone: i16| {
            let text = |f: &str| world.text_of(mem, "CHitBox", hitbox, f).filter(|n| !n.is_empty());
            let follows = text("m_sBoneName").unwrap_or_else(|| format!("bone {bone}"));
            let group = world.number_of(mem, "CHitBox", hitbox, "m_nGroupId").map_or(String::new(), |g| format!(" group {g}"));
            (text("m_name").unwrap_or_else(|| follows.clone()), format!("{follows}{group}"))
        };
        let s = scan::scan(tracer.as_ref(), e.object, origin, step, &mut name)?;
        let v = |v: [f32; 3]| Value::Vector(v).json();
        Ok(format!("\"scan\":{},\"entity\":{},\"bounds\":[{},{}],{}", quote(who), e.index, v(bounds[0]), v(bounds[1]), scan::json(&s, origin, step)))
    }

    /// Carry out the script as far as this tick lets it go.
    fn go_on(&mut self, mem: &dyn Memory, now: &[Entity]) -> Result<(), String> {
        loop {
            self.queue.extend(self.lines.new_lines());
            match self.waiting.take() {
                None => {}
                Some(Waiting::Tick(t)) if self.tick >= t => {}
                Some(Waiting::Hold(t)) if self.tick >= t => {
                    if self.queue.is_empty() {
                        let _ = self.out.flush();
                        self.waiting = Some(Waiting::Hold(t));
                        self.lines.pause();
                        continue;
                    }
                }
                Some(Waiting::Clock(t, line)) => {
                    let now = self.time(mem, now).map_or(0.0, |t| (t * script::RATE as f32).round()) as u64;
                    if now < t {
                        self.waiting = Some(Waiting::Clock(t, line));
                        return Ok(());
                    }
                    // two runs that are to begin at the same moment must not begin whenever they can
                    if now > t {
                        return self.fail(format!("{line}: the game's clock is past that already ({:.2} s)", now as f64 / script::RATE as f64));
                    }
                }
                Some(Waiting::Until { who, path, test, value, from, limit, line }) => {
                    let mut met = false;
                    if let Ok(w) = &mut self.world {
                        for e in now.iter().filter(|e| e.is(&who)) {
                            match w.read(mem, e, &path) {
                                Ok(v) => met |= v.and_then(|v| v.number()).is_some_and(|n| test.holds(n, value)),
                                Err(why) => return self.fail(format!("{line}: {why}")),
                            }
                        }
                    }
                    if met {
                        self.write(&format!("\"met\":{}", quote(&line)));
                    } else if self.tick - from >= limit {
                        return self.fail(format!("{line}: not so after {limit} ticks"));
                    } else {
                        self.absent = !now.iter().any(|e| e.is(&who));
                        self.waiting = Some(Waiting::Until { who, path, test, value, from, limit, line });
                        return Ok(());
                    }
                }
                still => {
                    self.waiting = still;
                    return Ok(());
                }
            }
            let Some(text) = self.queue.pop_front() else { return Ok(()) };
            let line = match script::parse(&text) {
                Ok(l) => l,
                Err(why) => return self.fail(why),
            };
            let needs_world = matches!(line, Line::Until { .. } | Line::At(_) | Line::Watch { .. } | Line::Entities | Line::Fields(_) | Line::Scan { .. });
            if let (true, Err(why)) = (needs_world, &self.world) {
                let why = format!("{text}: the entities can't be read on this build: {why}");
                return self.fail(why);
            }
            match line {
                Line::Console(c) => {
                    if !self.keys.is_read() {
                        // the engine takes one line a tick
                        self.queue.push_front(text);
                        return Ok(());
                    }
                    self.keys.type_line(&c);
                    self.write(&format!("\"did\":{}", quote(&c)));
                    return Ok(());
                }
                Line::Ray(from, to) => {
                    let hit = match &self.tracer {
                        Ok(t) => t.trace(&Query { from, to, with: SOLID, without: UNSEEN_VOLUMES, only: None, objects: EVERY_SET }),
                        Err(why) => Err(why.clone()),
                    };
                    match hit {
                        Ok(None) => self.write("\"ray\":null"),
                        Ok(Some(h)) => {
                            let class = crate::schema::class_of(mem, h.entity).unwrap_or_default();
                            let box_name = match &self.world {
                                Ok(w) if h.hitbox != 0 => w.text_of(mem, "CHitBox", h.hitbox, "m_name").unwrap_or_default(),
                                _ => String::new(),
                            };
                            let v = |v: [f32; 3]| Value::Vector(v).json();
                            let body = format!("\"ray\":{{\"fraction\":{},\"point\":{},\"normal\":{},\"class\":{},\"hitbox\":{},\"bone\":{},\"inside\":{}}}", Value::Num(h.fraction).json(), v(h.point), v(h.normal), quote(&class), quote(&box_name), h.bone, h.inside);
                            self.write(&body);
                        }
                        Err(why) => return self.fail(format!("{text}: {why}")),
                    }
                }
                Line::Scan { who, step } => match self.scan(mem, &who, step) {
                    Ok(body) => self.write(&body),
                    // a server that can't be scanned still says everything else: the record holds why
                    Err(why) => self.write(&format!("\"unscanned\":{}", quote(&format!("{text}: {why}")))),
                },
                Line::Wait(n) => self.waiting = Some(Waiting::Tick(self.tick.saturating_add(n))),
                Line::At(t) => {
                    self.waiting = Some(Waiting::Clock(t, text));
                    return Ok(());
                }
                Line::Step(n) => self.waiting = Some(Waiting::Hold(self.tick.saturating_add(n))),
                Line::Mark(m) => self.write(&format!("\"mark\":{}", quote(&m))),
                Line::Watch { who, paths } => self.watches.push((who, paths)),
                Line::Until { who, path, test, value, limit } => {
                    // judged from the next tick on, which has the entities
                    self.waiting = Some(Waiting::Until { who, path, test, value, from: self.tick, limit, line: text });
                    return Ok(());
                }
                Line::Entities => {
                    let list = self.world.as_mut().map(|w| w.entities(mem)).unwrap_or_default();
                    let rows: Vec<String> = list.iter().map(|e| format!("\"{}\":{{\"class\":{},\"kind\":{},\"name\":{}}}", e.index, quote(&e.class), quote(&e.kind), quote(&e.name))).collect();
                    self.write(&format!("\"entities\":{{{}}}", rows.join(",")));
                }
                Line::Fields(c) => {
                    let mut rows = Vec::new();
                    let mut next = vec![c.clone()];
                    if let Ok(w) = &self.world {
                        while let Some(k) = next.pop().filter(|_| rows.len() < 20_000) {
                            if let Some(d) = w.schema.classes.get(&k) {
                                rows.extend(d.fields.iter().map(|f| format!("{}:{}", quote(&f.name), quote(&f.kind))));
                                next.extend(d.bases.iter().map(|(b, _)| b.clone()));
                            }
                        }
                    }
                    if rows.is_empty() {
                        return self.fail(format!("{text}: server.dll describes no class {c}"));
                    }
                    self.write(&format!("\"class\":{},\"fields\":{{{}}}", quote(&c), rows.join(",")));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::tests::world;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default, Clone)]
    struct Typed(Rc<RefCell<(Vec<String>, bool)>>);
    impl Keys for Typed {
        fn is_read(&self) -> bool {
            !self.0.borrow().1
        }
        fn type_line(&self, l: &str) {
            self.0.borrow_mut().0.push(l.into());
        }
    }
    /// Each call gives the next batch; a held server is given the next one at once.
    struct Batches(Rc<RefCell<VecDeque<&'static str>>>, Rc<RefCell<usize>>);
    impl Lines for Batches {
        fn new_lines(&mut self) -> Vec<String> {
            self.0.borrow_mut().pop_front().map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
        }
        fn pause(&mut self) {
            *self.1.borrow_mut() += 1;
        }
    }
    struct Rig {
        typed: Typed,
        paused: Rc<RefCell<usize>>,
        d: Driver<Typed, Batches, Vec<u8>>,
    }
    fn rig(batches: &[&'static str], w: Result<World, String>) -> Rig {
        let (typed, paused) = (Typed::default(), Rc::default());
        let b = Batches(Rc::new(RefCell::new(batches.iter().copied().collect())), Rc::clone(&paused));
        Rig { typed: typed.clone(), paused, d: Driver::new(typed, b, Vec::new(), w) }
    }
    impl Rig {
        fn record(&self) -> Vec<String> {
            String::from_utf8(self.d.out.clone()).unwrap().lines().map(String::from).collect()
        }
    }

    #[test]
    fn commands_go_one_a_tick_and_wait_for_the_engine() {
        let (m, w) = world();
        let mut r = rig(&["a\nb\n@wait 2\nc"], Ok(w));
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0, ["a"]);
        r.typed.0.borrow_mut().1 = true;
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0.len(), 1, "the engine has not read the first");
        r.typed.0.borrow_mut().1 = false;
        r.d.tick(&m.mem).unwrap();
        r.d.tick(&m.mem).unwrap();
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0, ["a", "b"], "waiting");
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0, ["a", "b", "c"]);
        assert_eq!(r.record()[0], "{\"tick\":1,\"schema\":\"magician.headless-ticks/1\",\"world\":true}");
        assert_eq!(r.record().last().unwrap(), "{\"tick\":6,\"did\":\"c\"}");
    }

    #[test]
    fn the_record_says_which_map_it_is_of() {
        let (m, w) = world();
        let mut r = rig(&[], Ok(w));
        r.d = r.d.on_map(Some("dl_midtown".into()));
        r.d.tick(&m.mem).unwrap();
        assert!(r.record()[0].ends_with("\"world\":true,\"map\":\"dl_midtown\"}"));
    }

    #[test]
    fn a_watched_field_is_written_when_it_changes() {
        let (mut m, w) = world();
        let mut r = rig(&["@watch player m_iHealth m_vecAbilities[1].m_flCooldownEnd"], Ok(w));
        for health in [600u32, 600, 588] {
            let pawn = m.schema().offset("CPawn", "m_iHealth").unwrap();
            let e = World::find(&m.mem, m.schema(), 0).err().is_some();
            assert!(e);
            let at = r.d.world.as_mut().unwrap().entities(&m.mem)[1].object + pawn;
            m.mem.put_u32(at, health);
            r.d.tick(&m.mem).unwrap();
        }
        assert_eq!(r.record()[1..], [
            "{\"tick\":2,\"time\":0,\"new\":{\"3\":{\"class\":\"CPawn\",\"kind\":\"player\",\"name\":\"\"}},\"set\":{\"3\":{\"m_iHealth\":600,\"m_vecAbilities[1].m_flCooldownEnd\":12.5}}}",
            "{\"tick\":3,\"time\":0,\"set\":{\"3\":{\"m_iHealth\":588}}}",
        ]);
    }

    #[test]
    fn until_goes_on_when_it_is_so_and_fails_when_it_never_is() {
        let (m, w) = world();
        let mut r = rig(&["@until player m_iHealth = 600\nnext\n@until player m_iHealth < 5 3"], Ok(w));
        r.d.tick(&m.mem).unwrap();
        assert!(r.typed.0.borrow().0.is_empty());
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0, ["next"]);
        r.d.tick(&m.mem).unwrap();
        r.d.tick(&m.mem).unwrap();
        assert!(!r.d.awaits_arrival(), "the player is there and only has too much health");
        let e = (0..9).find_map(|_| r.d.tick(&m.mem).err()).unwrap();
        assert_eq!(e, "@until player m_iHealth < 5 3: not so after 3 ticks");
        assert!(r.record().last().unwrap().contains("\"error\""));
        assert!(r.d.tick(&m.mem).is_ok(), "the server goes on");
    }

    #[test]
    fn only_a_wait_for_what_has_not_come_is_one_for_the_disk() {
        let (m, w) = world();
        let mut r = rig(&["@until nobody m_iHealth > 0 2"], Ok(w));
        assert!(!r.d.awaits_arrival());
        r.d.tick(&m.mem).unwrap();
        r.d.tick(&m.mem).unwrap();
        assert!(r.d.awaits_arrival());
        assert!(r.d.tick(&m.mem).is_err() && !r.d.awaits_arrival(), "and it ends");
    }

    #[test]
    fn at_goes_on_when_the_games_clock_is_there_and_fails_past_it() {
        let (mut m, w) = world();
        let mut r = rig(&["@at 10s\nnow\n@at 5s"], Ok(w));
        r.d.tick(&m.mem).unwrap();
        let clock = r.d.world.as_mut().unwrap().entities(&m.mem)[2].object + 0x38;
        m.mem.put_u32(clock, 9.98f32.to_bits());
        r.d.tick(&m.mem).unwrap();
        assert!(r.typed.0.borrow().0.is_empty());
        m.mem.put_u32(clock, 10f32.to_bits());
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0, ["now"]);
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.d.tick(&m.mem).unwrap_err(), "@at 5s: the game's clock is past that already (10.00 s)");
    }

    #[test]
    fn a_step_holds_the_server_until_there_is_another_line() {
        let (m, w) = world();
        let mut r = rig(&["@step 2", "", "", "", "go"], Ok(w));
        r.d.tick(&m.mem).unwrap();
        r.d.tick(&m.mem).unwrap();
        assert_eq!(*r.paused.borrow(), 0);
        r.d.tick(&m.mem).unwrap();
        assert!(*r.paused.borrow() > 0, "it stood still inside the third tick");
        assert_eq!(r.typed.0.borrow().0, ["go"]);
    }

    #[test]
    fn a_wait_longer_than_any_run_is_a_wait_not_an_overflow() {
        for line in ["@wait 18446744073709551615", "@step 18446744073709551615"] {
            let (m, w) = world();
            let mut r = rig(&["", line, "go"], Ok(w));
            for _ in 0..4 {
                r.d.tick(&m.mem).unwrap();
            }
        }
    }

    #[test]
    fn what_a_build_no_longer_has_is_a_plain_failure() {
        let (m, w) = world();
        let mut r = rig(&["@watch player m_iMana"], Ok(w));
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.d.tick(&m.mem).unwrap_err(), "@watch: CPawn has no m_iMana on this build");
        let mut r = rig(&["say hi\n@entities"], Err("moved".into()));
        r.d.tick(&m.mem).unwrap();
        assert_eq!(r.typed.0.borrow().0, ["say hi"], "the console needs no entities");
        assert!(r.d.tick(&m.mem).unwrap_err().contains("moved"));
        assert!(r.record()[0].contains("\"world\":false,\"why\":\"moved\""));
    }

    #[test]
    fn entities_and_fields_are_listed() {
        let (m, w) = world();
        let mut r = rig(&["@entities\n@fields CPawn\n@mark here"], Ok(w));
        r.d.tick(&m.mem).unwrap();
        let rec = r.record();
        assert!(rec[1].contains("\"5\":{\"class\":\"CAbility\",\"kind\":\"ability_two\"") && rec[2].contains("\"m_iHealth\":\"int32\"") && rec[2].contains("m_pEntity"));
        assert_eq!(rec[3], "{\"tick\":1,\"mark\":\"here\"}");
    }
}
