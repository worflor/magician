//! What runs inside the seat: a small program beside the engine's DLLs that starts the engine as a server.
//!
//! `deadlock.exe` is itself only a few lines that load `engine2.dll` and call its `Source2Main`. This is another such
//! program, with a name of its own, that prepares the process first:
//!
//! 1. **Steam is hidden** (`win::hide_steam`): the server uses the seat's copy of Steam's library and never sees the
//!    player's Steam, login or cloud files.
//! 2. **The network is cut** (`net`): the modules that open sockets get loopback and nothing else. The server never
//!    logs on, asks for a match or tells anyone it exists.
//! 3. **The clock is the server's own** (`clock`): it never sleeps between ticks, so a tick takes as long as it takes to
//!    compute, and every frame is exactly one tick.
//! 4. **The update loop is hooked** (`clock` again): that sleep comes once a frame, on the engine's main thread, between
//!    one tick and the next. The driver gets that moment (`driver`): it records the tick and types the script's next
//!    console command into the process's own invisible console, the way a server's operator would.
//!
//! All of it goes through exported names and import tables, so none of it depends on where a game update puts code. If
//! an update takes one of the names away, the server runs in real time, console commands are typed all the same, and
//! `hook.txt` says what is gone.
#![allow(unsafe_code)]

use crate::driver::{Driver, Keys, Lines};
use crate::mem::Memory;
use crate::schema::Schema;
use crate::trace::{self, Tracer};
use crate::win::{self, Console, Module, Own};
use crate::world::World;
use crate::{COMMANDS, ERROR, HOOK, TICKS};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the supervisor tells the host, as `key value` lines in a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    /// The run's folder: `commands.txt` is read from it.
    pub run: PathBuf,
    /// Run at the wall clock's pace.
    pub realtime: bool,
    /// The engine's command line.
    pub engine: String,
}

impl Config {
    pub fn text(&self) -> String {
        format!("run {}\nrealtime {}\nengine {}\n", self.run.display(), self.realtime, self.engine)
    }
    pub fn parse(t: &str) -> Config {
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')).unwrap_or("").to_string();
        Config { run: PathBuf::from(get("run")), realtime: get("realtime") == "true", engine: get("engine") }
    }
}

/// The engine's command line for a local, insecure, empty server.
pub fn engine_args(port: u16, map: &str, extra: &[String]) -> String {
    let mut a = format!(
        "-dedicated -console -insecure -allow_no_lobby_connect -ip 127.0.0.1 +hostport {port} +sv_lan 1 +tv_enable 0 +spec_replay_enable 0 +sv_hibernate_when_empty 0 +sv_cheats 1"
    );
    for e in extra {
        a += &format!(" +{e}");
    }
    a + &format!(" +map {map}")
}

/// Become the server. Returns the engine's exit code; an `Err` is something that stopped it from starting.
pub fn run(config: &Path) -> Result<i32, String> {
    let c = Config::parse(&std::fs::read_to_string(config).map_err(|e| format!("{}: {e}", config.display()))?);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bin = exe.parent().ok_or("no folder")?.to_path_buf();
    std::env::set_current_dir(&bin).map_err(|e| e.to_string())?;
    let console = Console::open().map_err(|e| format!("this process has no console to type into: {e}"))?;
    win::hide_steam().map_err(|e| format!("could not set the process apart from Steam: {e}"))?;

    let load = |p: PathBuf| Module::load(&p).map_err(|e| format!("{}: {e}", p.display()));
    load(bin.join("steamclient64.dll"))?;
    load(bin.join("steamnetworkingsockets.dll"))?;
    load(bin.join("vconcomm.dll"))?;
    let engine = load(bin.join("engine2.dll"))?;
    let server = load(bin.join("..").join("..").join("citadel").join("bin").join("win64").join("server.dll"))?;
    net::cut()?;
    let hooked = clock::take(engine, !c.realtime);
    let say = |t: &str| std::fs::write(c.run.join(HOOK), t).map_err(|e| format!("{}: {e}", c.run.display()));
    match &hooked {
        Ok(()) => {
            let ticks = std::fs::File::create(c.run.join(TICKS)).map_err(|e| e.to_string())?;
            let (commands, errors) = (Tail::new(c.run.join(COMMANDS)), c.run.join(ERROR));
            HOOK_AT.set(Some(Hook::Waiting(Box::new(move || {
                let world = find_world(engine, server);
                let tracer = physics::find(server).map(|p| Box::new(p) as Box<dyn Tracer>);
                (Driver::new(console, commands, std::io::BufWriter::new(ticks), world).with_tracer(tracer), errors)
            }))));
            say("ok")?;
            watch_for_ticks(c.run.clone());
        }
        Err(why) => {
            say(why)?;
            type_alone(console, c.run.clone());
        }
    }
    start(engine, &c.engine, &bin)
}

type Server = Driver<Console, Tail, std::io::BufWriter<std::fs::File>>;

/// The driver, made at the first tick: the entity system is there by then.
enum Hook {
    Waiting(Box<dyn FnOnce() -> (Server, PathBuf)>),
    Running(Box<Server>, PathBuf),
}

thread_local! {
    /// The engine's main thread is the one that called `run`.
    static HOOK_AT: std::cell::Cell<Option<Hook>> = const { std::cell::Cell::new(None) };
}
static TICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The top of the update loop: a tick has ended and the next has not begun. Returns the ticks since the map was up.
fn on_tick() -> u64 {
    TICKED.store(true, std::sync::atomic::Ordering::Relaxed);
    let (mut d, errors) = match HOOK_AT.take() {
        Some(Hook::Running(d, e)) => (d, e),
        Some(Hook::Waiting(make)) => {
            let (d, e) = make();
            (Box::new(d), e)
        }
        None => return u64::MAX,
    };
    if let Err(why) = d.tick(&Own) {
        let _ = std::fs::write(&errors, why);
    }
    let ticks = d.ticks();
    HOOK_AT.set(Some(Hook::Running(d, errors)));
    ticks
}

/// The entities, through the engine's resource service and the server's own class tables.
fn find_world(engine: Module, server: Module) -> Result<World, String> {
    let (size, data) = server.extent().ok_or("server.dll's headers can't be read")?;
    let schema = Schema::scan(&Own, (server.base, size), data);
    if schema.classes.len() < 100 {
        return Err(format!("only {} of the game's classes were found in server.dll: its tables have a new shape", schema.classes.len()));
    }
    let service = engine.interface("GameResourceServiceServerV001").ok_or("engine2.dll no longer offers GameResourceServiceServerV001")?;
    World::find(&Own, schema, service)
}

/// The server's own ray caster: `CNavPhysicsInterface`, found by the name of its class, whose fourth function casts a
/// shape along a line and says what it met first. The class keeps nothing that the call reads, so it is given an object
/// that is only its function table. (CounterStrikeSharp and Ray-Trace ask CS2's the same way; the slot is a fact about
/// the class, and no code of theirs is here.)
mod physics {
    use super::*;
    use crate::trace::{Hit, Query, Tracer, RESULT};

    const SLOT: usize = 3;

    /// The engine's filter, then what is ours behind it: the one object to hit.
    #[repr(C)]
    struct Filter {
        table: *const Table,
        attributes: [u8; 56],
        iterate: [u8; 8],
        only: usize,
    }

    #[repr(C)]
    struct Table {
        destroy: unsafe extern "system" fn(*mut Filter, u8),
        hit: unsafe extern "system" fn(*const Filter, usize) -> u8,
    }

    unsafe extern "system" fn destroy(_: *mut Filter, _: u8) {}
    /// SAFETY: the engine calls it with the filter it was given.
    unsafe extern "system" fn hit(filter: *const Filter, entity: usize) -> u8 {
        u8::from((*filter).only == 0 || (*filter).only == entity)
    }
    static TABLE: Table = Table { destroy, hit };

    type Cast = unsafe extern "system" fn(*const usize, *const [u8; trace::RAY], *const [f32; 3], *const [f32; 3], *const Filter, *mut [u8; RESULT]) -> u8;

    #[repr(C, align(16))]
    struct Out([u8; RESULT]);

    pub struct Physics {
        table: usize,
        cast: Cast,
    }

    pub fn find(server: Module) -> Result<Physics, String> {
        let (size, _) = server.extent().ok_or("server.dll's headers can't be read")?;
        let table = crate::rtti::table(&Own, (server.base, size), "CNavPhysicsInterface")?;
        let f = Own.ptr(table + 8 * SLOT).filter(|f| (server.base..server.base + size).contains(f)).ok_or("CNavPhysicsInterface has no fourth function")?;
        // SAFETY: the address is a function of server.dll's table; it is called only with the arguments that function takes.
        Ok(Physics { table, cast: unsafe { std::mem::transmute::<usize, Cast>(f) } })
    }

    impl Tracer for Physics {
        fn trace(&self, q: &Query) -> Result<Option<Hit>, String> {
            let filter = Filter { table: &TABLE, attributes: trace::attributes(q.with, q.without, q.objects), iterate: [1, 0, 0, 0, 0, 0, 0, 0], only: q.only.unwrap_or(0) };
            let (ray, object) = ([0u8; trace::RAY], self.table);
            let mut out = Out(trace::empty_result());
            // SAFETY: the engine's own function, on its main thread between two ticks, with live locals of the layouts it
            // expects; it writes the answer into `out`, which is as large as that answer.
            unsafe { (self.cast)(&object, &ray, &q.from, &q.to, &filter, &mut out.0) };
            trace::answer(&out.0)
        }
    }
}

/// Type a run's commands with no hook, as they come. A line that needs the update loop stops the script.
fn type_alone(console: Console, run: PathBuf) {
    std::thread::spawn(move || {
        let mut tail = Tail::new(run.join(COMMANDS));
        loop {
            for l in tail.new_lines() {
                if l.starts_with('@') {
                    let why = std::fs::read_to_string(run.join(HOOK)).unwrap_or_default();
                    let _ = std::fs::write(run.join(ERROR), format!("{l}: the update loop isn't hooked on this build ({why}), so a script can only have console commands"));
                    return;
                }
                let _ = console.type_line(&l);
                while !console.is_read() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
}

/// The names were there but the loop may still not come by them. If commands wait and no tick does, say so.
fn watch_for_ticks(run: PathBuf) {
    std::thread::spawn(move || {
        while std::fs::metadata(run.join(COMMANDS)).map_or(true, |m| m.len() == 0) {
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_secs(20));
        if TICKED.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let why = "the engine no longer sleeps through ThreadNanoSleep between ticks";
        let _ = std::fs::write(run.join(HOOK), why);
        // the driver has the console of the main thread; this is another way into the same one
        if let Ok(c) = Console::open() {
            type_alone(c, run);
        }
    });
}

impl Keys for Console {
    fn is_read(&self) -> bool {
        Console::is_read(self)
    }
    fn type_line(&self, line: &str) {
        let _ = Console::type_line(self, line);
    }
}

/// Call the engine's entry point, as `deadlock.exe` does: (instance, previous, arguments, show, its folder, the game).
fn start(engine: Module, args: &str, bin: &Path) -> Result<i32, String> {
    type Main = extern "C" fn(usize, usize, *const i8, i32, *const i8, *const i8) -> i32;
    let main = engine.symbol("Source2Main").ok_or("engine2.dll no longer exports Source2Main, so this build's server can't be started this way")?;
    let text = |s: &str| CString::new(s).map_err(|_| "a NUL in the command line".to_string());
    let (args, bin, game) = (text(args)?, text(&bin.to_string_lossy())?, text("citadel")?);
    // SAFETY: the exported entry point with the arguments the game's own program passes; the strings outlive the call.
    Ok(unsafe { std::mem::transmute::<usize, Main>(main)(0, 0, args.as_ptr().cast(), 0, bin.as_ptr().cast(), game.as_ptr().cast()) })
}

/// The new whole lines of a file another process appends to.
pub struct Tail {
    path: PathBuf,
    at: u64,
}

impl Tail {
    pub fn new(path: PathBuf) -> Tail {
        Tail { path, at: 0 }
    }
}

impl Lines for Tail {
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(1));
    }
    fn new_lines(&mut self) -> Vec<String> {
        use std::io::{Read, Seek, SeekFrom};
        // asked every tick: a file that hasn't grown isn't opened
        if std::fs::metadata(&self.path).map_or(true, |m| m.len() <= self.at) {
            return Vec::new();
        }
        let mut b = Vec::new();
        let read = std::fs::File::open(&self.path).and_then(|mut f| {
            f.seek(SeekFrom::Start(self.at))?;
            f.read_to_end(&mut b)
        });
        let Some(end) = read.ok().and_then(|_| b.iter().rposition(|c| *c == b'\n')) else { return Vec::new() };
        self.at += end as u64 + 1;
        String::from_utf8_lossy(&b[..end]).lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).collect()
    }
}

/// Loopback and nothing else, through the import tables of the modules that open sockets. A connection or a datagram to
/// any other address fails as it would on a machine with no network, a name never resolves, and a socket opened to
/// every interface is opened to this machine only.
mod net {
    use super::*;

    const UNREACHABLE: i32 = 10051;
    const NOT_SUPPORTED: i32 = 10045;
    const HOST_NOT_FOUND: i32 = 11001;
    const GET_EXTENSION: u32 = 0xC800_0006;

    #[link(name = "ws2_32")]
    extern "system" {
        fn WSASetLastError(e: i32);
        fn bind(s: usize, a: *const u8, n: i32) -> i32;
        fn connect(s: usize, a: *const u8, n: i32) -> i32;
        fn sendto(s: usize, b: *const u8, n: i32, f: i32, a: *const u8, l: i32) -> i32;
        fn WSASendTo(s: usize, b: usize, n: u32, sent: usize, f: u32, a: *const u8, l: i32, ov: usize, done: usize) -> i32;
        fn WSASendMsg(s: usize, m: *const *const u8, f: u32, sent: usize, ov: usize, done: usize) -> i32;
        fn WSAIoctl(s: usize, code: u32, i: usize, il: u32, o: usize, ol: u32, got: usize, ov: usize, done: usize) -> i32;
    }

    /// Is a socket address this machine's own? IPv4 127.x, IPv6 ::1 and ::ffff:127.x.
    pub fn is_loopback(a: &[u8]) -> bool {
        match a {
            [2, 0, _, _, ip, ..] => *ip == 127,
            [23, 0, _, _, _, _, _, _, ip @ ..] if ip.len() >= 16 => ip[..16] == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1] || (ip[..12] == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF] && ip[12] == 127),
            _ => false,
        }
    }
    /// The same address on this machine only, its port kept.
    pub fn to_loopback(a: &[u8]) -> Vec<u8> {
        let mut v = a.to_vec();
        match a {
            [2, 0, _, _, ..] if a.len() >= 8 => v[4..8].copy_from_slice(&[127, 0, 0, 1]),
            [23, 0, ..] if a.len() >= 24 => {
                v[8..24].fill(0);
                v[23] = 1;
            }
            _ => {}
        }
        v
    }

    /// SAFETY: a socket address the caller passes to Winsock is readable for its length.
    unsafe fn local(a: *const u8, n: i32) -> bool {
        // no address: a connected socket, and only loopback connects
        a.is_null() || is_loopback(std::slice::from_raw_parts(a, n.max(0) as usize))
    }
    fn refuse(e: i32) -> i32 {
        // SAFETY: sets this thread's last socket error.
        unsafe { WSASetLastError(e) };
        -1
    }

    // SAFETY of each: it stands in the import slot of the function it calls, with that function's arguments.
    unsafe extern "system" fn my_bind(s: usize, a: *const u8, n: i32) -> i32 {
        if local(a, n) {
            return bind(s, a, n);
        }
        bind(s, to_loopback(std::slice::from_raw_parts(a, n.max(0) as usize)).as_ptr(), n)
    }
    /// The remote console's: this machine only, on whatever port is free, so that it can't take the one a game or
    /// another server uses. (The engine won't start without a remote console, or with one that can't listen.)
    unsafe extern "system" fn quiet_bind(s: usize, a: *const u8, n: i32) -> i32 {
        let mut v = to_loopback(std::slice::from_raw_parts(a, n.max(0) as usize));
        if v.len() >= 4 {
            v[2..4].fill(0);
        }
        bind(s, v.as_ptr(), n)
    }
    unsafe extern "system" fn my_connect(s: usize, a: *const u8, n: i32) -> i32 {
        if local(a, n) { connect(s, a, n) } else { refuse(UNREACHABLE) }
    }
    unsafe extern "system" fn my_sendto(s: usize, b: *const u8, n: i32, f: i32, a: *const u8, l: i32) -> i32 {
        if local(a, l) { sendto(s, b, n, f, a, l) } else { refuse(UNREACHABLE) }
    }
    unsafe extern "system" fn my_send_to(s: usize, b: usize, n: u32, sent: usize, f: u32, a: *const u8, l: i32, ov: usize, done: usize) -> i32 {
        if local(a, l) { WSASendTo(s, b, n, sent, f, a, l, ov, done) } else { refuse(UNREACHABLE) }
    }
    /// WSAMSG begins with the address and its length.
    unsafe extern "system" fn my_send_msg(s: usize, m: *const *const u8, f: u32, sent: usize, ov: usize, done: usize) -> i32 {
        if local(*m, *m.add(1).cast::<i32>()) { WSASendMsg(s, m, f, sent, ov, done) } else { refuse(UNREACHABLE) }
    }
    /// The extension functions (ConnectEx, WSASendMsg) would be called past the slots, so they are not given out.
    unsafe extern "system" fn my_ioctl(s: usize, code: u32, i: usize, il: u32, o: usize, ol: u32, got: usize, ov: usize, done: usize) -> i32 {
        if code == GET_EXTENSION { refuse(NOT_SUPPORTED) } else { WSAIoctl(s, code, i, il, o, ol, got, ov, done) }
    }
    extern "system" fn my_resolve(_: usize, _: usize, _: usize, _: usize) -> i32 {
        HOST_NOT_FOUND
    }
    /// `gethostbyname` answers with a pointer.
    extern "system" fn my_host_by_name(_: usize) -> usize {
        // SAFETY: sets this thread's last socket error.
        unsafe { WSASetLastError(HOST_NOT_FOUND) };
        0
    }

    /// The modules of a server that open sockets.
    const MODULES: &[&str] = &["steamclient64.dll", "steamnetworkingsockets.dll", "networksystem.dll", "engine2.dll", "server.dll", "client.dll", "tier0.dll", REMOTE_CONSOLE];
    /// The engine's remote console, which listens on every interface at a fixed port.
    const REMOTE_CONSOLE: &str = "vconcomm.dll";

    pub fn cut() -> Result<(), String> {
        let mut connects = 0;
        for (file, m) in MODULES.iter().filter_map(|f| Some((*f, Module::loaded(f)?))) {
            for (_, name, slot) in m.imports().into_iter().filter(|(d, _, _)| d == "ws2_32.dll" || d == "wsock32.dll") {
                let new = match name.as_str() {
                    "#2" if file == REMOTE_CONSOLE => quiet_bind as *const () as usize,
                    "#2" => my_bind as *const () as usize,
                    "#4" => {
                        connects += 1;
                        my_connect as *const () as usize
                    }
                    "#20" => my_sendto as *const () as usize,
                    "WSASendTo" => my_send_to as *const () as usize,
                    "WSASendMsg" => my_send_msg as *const () as usize,
                    "WSAIoctl" => my_ioctl as *const () as usize,
                    "getaddrinfo" => my_resolve as *const () as usize,
                    "#52" => my_host_by_name as *const () as usize,
                    _ => continue,
                };
                // SAFETY: an import slot of a loaded module, given a function with that import's signature.
                unsafe { win::swap_pointer(slot, new) }.map_err(|e| format!("could not cut the network: {e}"))?;
            }
        }
        if connects == 0 { Err("could not cut the network: Steam's library no longer imports connect, and a server that could reach out is not started".into()) } else { Ok(()) }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn v6(ip: [u8; 16]) -> Vec<u8> {
            [vec![23, 0, 0x6A, 0x40, 0, 0, 0, 0], ip.to_vec(), vec![0; 4]].concat()
        }

        #[test]
        fn only_this_machine_is_loopback() {
            let v4 = |a, b, c, d| [2, 0, 0x69, 0x88, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0];
            assert!(is_loopback(&v4(127, 0, 0, 1)));
            assert!(!is_loopback(&v4(10, 0, 0, 1)) && !is_loopback(&v4(0, 0, 0, 0)));
            assert!(is_loopback(&v6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])));
            assert!(is_loopback(&v6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 127, 0, 0, 1])));
            assert!(!is_loopback(&v6([0; 16])) && !is_loopback(&v6([0x20; 16])));
            assert!(!is_loopback(&[]) && !is_loopback(&[2]) && !is_loopback(&[23, 0, 1, 2]));
        }

        #[test]
        fn an_open_bind_becomes_this_machines_with_its_port() {
            let v4 = to_loopback(&[2, 0, 0x69, 0x88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(v4[..8], [2, 0, 0x69, 0x88, 127, 0, 0, 1]);
            let six = to_loopback(&v6([0; 16]));
            assert!(is_loopback(&six) && six[2..4] == [0x6A, 0x40] && six.len() == 28);
            assert_eq!(to_loopback(&[2, 0]), [2, 0]);
        }
    }
}

/// The server's own clock. The engine's main thread reads the time through tier0's exports and sleeps through
/// `ThreadNanoSleep` until the next tick is due. From its first sleep on, a sleep moves this clock instead of waiting,
/// and each reading moves it a microsecond (so a loop that waits for a time still ends). The time no longer depends on
/// the machine: a tick is never late, so a frame never holds two. In real time the sleep is the engine's own, and only
/// the hook is ours.
mod clock {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

    /// Ticks of a map that go by in real time: two seconds.
    const SETTLE: u64 = 128;

    static MAIN: AtomicU32 = AtomicU32::new(0);
    static FAST: AtomicBool = AtomicBool::new(false);
    static RUNNING: AtomicBool = AtomicBool::new(false);
    /// Nanoseconds since the clock was taken over.
    static NOW: AtomicU64 = AtomicU64::new(0);
    /// The real functions, and what each said when the clock was taken over.
    static REAL: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
    static BASE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    static FREQUENCY: AtomicU64 = AtomicU64::new(0);

    fn elapsed() -> u64 {
        if win::this_thread() == MAIN.load(Relaxed) { NOW.fetch_add(1000, Relaxed) } else { NOW.load(Relaxed) }
    }
    // SAFETY of the calls below: each slot holds the tier0 export of that name, with the signature it is called by.
    fn real_float() -> f64 {
        unsafe { std::mem::transmute::<usize, extern "C" fn() -> f64>(REAL[0].load(Relaxed))() }
    }
    fn real_int(i: usize) -> u64 {
        unsafe { std::mem::transmute::<usize, extern "C" fn() -> u64>(REAL[i].load(Relaxed))() }
    }
    extern "C" fn float_time() -> f64 {
        if !RUNNING.load(Relaxed) {
            return real_float();
        }
        f64::from_bits(BASE[0].load(Relaxed)) + elapsed() as f64 * 1e-9
    }
    extern "C" fn us_time() -> u64 {
        if !RUNNING.load(Relaxed) {
            return real_int(1);
        }
        BASE[1].load(Relaxed) + elapsed() / 1000
    }
    extern "C" fn relative_ticks() -> u64 {
        if !RUNNING.load(Relaxed) {
            return real_int(2);
        }
        BASE[2].load(Relaxed) + (elapsed() as f64 * 1e-9 * FREQUENCY.load(Relaxed) as f64) as u64
    }
    extern "C" fn nano_sleep(n: u64) {
        let main = win::this_thread() == MAIN.load(Relaxed);
        let ticks = if main { on_tick() } else { 0 };
        let fast = FAST.load(Relaxed);
        // A map's heroes come when their files are read, which takes real time however fast the game's clock goes. Its
        // first ticks therefore keep to the wall, so that they come on the same tick every time.
        if !main || !fast || (1..=SETTLE).contains(&ticks) {
            unsafe { std::mem::transmute::<usize, extern "C" fn(u64)>(REAL[3].load(Relaxed))(n) };
        }
        if !main || !fast {
            return;
        }
        if !RUNNING.load(Relaxed) {
            BASE[0].store(real_float().to_bits(), Relaxed);
            BASE[1].store(real_int(1), Relaxed);
            BASE[2].store(real_int(2), Relaxed);
            RUNNING.store(true, Relaxed);
        }
        NOW.fetch_add(n & 0xFFFF_FFFF, Relaxed);
    }

    pub fn take(engine: Module, fast: bool) -> Result<(), String> {
        FAST.store(fast, Relaxed);
        MAIN.store(win::this_thread(), Relaxed);
        let tier0 = Module::loaded("tier0.dll").ok_or("tier0.dll isn't loaded")?;
        let f = tier0.symbol("Plat_CPUTickFrequency").ok_or("tier0.dll no longer exports Plat_CPUTickFrequency")?;
        FREQUENCY.store(unsafe { std::mem::transmute::<usize, extern "C" fn() -> u64>(f)() }, Relaxed);
        let mine: [(&str, usize); 4] = [
            ("Plat_FloatTime", float_time as *const () as usize),
            ("Plat_USTime", us_time as *const () as usize),
            ("Plat_RelativeTicks", relative_ticks as *const () as usize),
            ("ThreadNanoSleep", nano_sleep as *const () as usize),
        ];
        let imports = engine.imports();
        // all of them, or none: a clock that half the engine reads would be worse than a slow one
        let mut slots = Vec::new();
        for (i, (name, new)) in mine.iter().enumerate() {
            let slot = imports.iter().find(|(_, n, _)| n == name).map(|(_, _, s)| *s).ok_or_else(|| format!("engine2.dll no longer imports {name}"))?;
            REAL[i].store(Own.ptr(slot).unwrap_or(0), Relaxed);
            slots.push((slot, *new));
        }
        for (slot, new) in slots {
            // SAFETY: an import slot, given a function with that import's signature.
            unsafe { win::swap_pointer(slot, new) }.map_err(|e| format!("the clock: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_survives_its_file() {
        let c = Config { run: PathBuf::from("x y").join("run"), realtime: true, engine: engine_args(27200, "new_player_basics", &["citadel_hero_testing_dummy_target 31".into()]) };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse(""), Config::default());
    }

    #[test]
    fn every_server_is_insecure_local_and_loads_its_map_last() {
        let a = engine_args(27201, "m", &["a 1".into()]);
        for must in ["-insecure", "-dedicated", "+sv_lan 1", "-ip 127.0.0.1", "+hostport 27201"] {
            assert!(a.contains(must), "{must}");
        }
        assert!(a.ends_with("+a 1 +map m"));
    }

    #[test]
    fn a_tail_gives_whole_lines_once() {
        let p = std::env::temp_dir().join(format!("magician-tail-{}", std::process::id()));
        std::fs::write(&p, "one\r\ntw").unwrap();
        let mut t = Tail::new(p.clone());
        assert_eq!(t.new_lines(), ["one"]);
        assert!(t.new_lines().is_empty());
        std::fs::write(&p, "one\r\ntwo\n\nthree\n").unwrap();
        assert_eq!(t.new_lines(), ["two", "three"]);
        std::fs::remove_file(&p).unwrap();
    }
}
