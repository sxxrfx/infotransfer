//! The part that stays in memory: it owns the key, the voice and the control
//! line, and starts the window program when there is something to show.

use crate::command::{Core, Options, finish, first_version, folder};
use crate::eyes::{self, Found, Search};
use crate::face::{self, Face};
use crate::hands::Hands;
use crate::mac::{self, Lane, Rect, Tap, Wish};
use crate::stage::Stage;
use crate::world::mpsc::channel;
use crate::world::process::{self, Child, Command, Stdio};
use crate::world::{Flag, Once, fs, thread, var_os};
use crate::{line, sight};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// Everything that only the main thread may touch.
pub struct App {
    pub core: Arc<Core>,
    /// For tests: everything works, but nothing is shown and no key is taken.
    pub unseen: bool,
    pub hands: Hands,
    pub stage: Stage,
    pub face: Face,
    pub may_see_text: bool,
    /// As of when a window last opened. macOS takes 8 ms to say it, too long for the main thread.
    pub may_see_screen: bool,
    /// Whether macOS opens the app when the user logs in, once that was asked.
    pub login: Option<bool>,
    /// Hears the reading key.
    key: Option<Tap>,
    /// Takes the keys and clicks that mean something only while reading.
    others: Option<Tap>,
    driver: Option<Child>,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
static CORE: Once<Arc<Core>> = Once::new();
/// From here on nothing is answered, so that a copy opened now runs itself.
static CLOSING: Flag = Flag::new(false);
/// Other apps are asked here, one question after the other.
pub static EYES: LazyLock<Lane> = LazyLock::new(|| Lane::new(c"eyes"));

/// Only on the main thread.
fn app<T>(work: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with_borrow_mut(|app| app.as_mut().map(work))
}

/// Does something with the app as soon as the main thread is free.
pub fn later(work: impl FnOnce(&mut App) + Send + 'static) {
    mac::on_main(|| {
        app(work);
    });
}

pub fn after(seconds: f64, work: impl FnOnce(&mut App) + Send + 'static) {
    mac::after(seconds, || {
        app(work);
    });
}

/// The same as `later`, and waits for the answer. Not for the main thread.
pub fn wait<T: Send + 'static>(work: impl FnOnce(&mut App) -> T + Send + 'static) -> Result<T, String> {
    let (done, answer) = channel();
    later(move |app| {
        let _ = done.send(work(app));
    });
    answer.recv().map_err(|_| "InfoTransfer is closing".into())
}

/// Starts the app and runs until it is quit.
pub fn run() -> i32 {
    // Two slow questions to macOS, asked at once and while the rest gets ready.
    thread::spawn(mac::meet_the_screen);
    let may_see_text = thread::spawn(mac::may_see_text);
    let folder = folder();
    let listener = match line::open(&folder) {
        // The copy that is already running has opened its settings instead.
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return 0,
        listener => listener,
    };
    let is_on = |name| var_os(name).is_some_and(|v| v == "1");
    let inside = crate::inside("Resources");
    let voice = if fs::exists(inside.join("words.bin")).unwrap_or(false) { inside } else { PathBuf::from("data") };
    // Tests do not wait as long as a user should be able to.
    let rest = var_os("INFOTRANSFER_REST").and_then(|v| v.to_str()?.parse().ok()).unwrap_or(20);
    let options = Options { folder, voice, first_version: first_version(), silent: is_on("INFOTRANSFER_SILENT"), rest: Duration::from_secs(rest) };
    let core = CORE.get_or_init(|| Arc::new(Core::new(options, Arc::new(changed)))).clone();
    mac::set_patience(eyes::ANSWER.as_secs_f32());
    let mut new = App {
        core,
        unseen: is_on("INFOTRANSFER_UNSEEN"),
        hands: Hands::default(),
        stage: Stage::default(),
        face: Face::default(),
        may_see_text: may_see_text.join().unwrap_or(false),
        may_see_screen: false,
        login: None,
        key: None,
        others: None,
        driver: None,
    };
    new.watch();
    let (welcomed, allowed, unseen) = (new.core.settings().welcomed, new.may_see_text, new.unseen);
    APP.set(Some(new));
    // Without the control line the app still reads; only the command line is lost.
    if let Ok(listener) = listener {
        thread::spawn(move || line::listen(listener, answer));
    }
    mac::answer_wishes(|wish| match wish {
        Wish::Reopen => face::show("settings"),
        Wish::Quit => later(App::quit),
    });
    // macOS says that the list changed a moment before the answer does.
    mac::when_announced("com.apple.accessibility.api", || after(0.4, App::permission));
    later(move |app| {
        if !welcomed {
            face::show("welcome");
            sight::prepare();
        } else if !allowed && !unseen {
            app.tell(eyes::NO_TEXT_PERMISSION);
        }
        app.ask_again();
        app.refresh();
        app.core.reader.warm();
    });
    mac::run();
    0
}

/// For the next test.
#[cfg(test)]
pub fn forget() {
    APP.take();
}

/// For tests: the core itself, as long as it answers.
#[cfg(test)]
pub fn core() -> Option<Arc<Core>> {
    CORE.get().filter(|_| !CLOSING.load(SeqCst))
}

fn event(event: mac::Event) -> bool {
    app(|app| app.event(event)).unwrap_or(false)
}

/// The core has something new; many changes at once are looked at once.
fn changed() {
    static WAITING: Flag = Flag::new(false);
    if !WAITING.swap(true, SeqCst) {
        later(|app| {
            WAITING.store(false, SeqCst);
            app.refresh();
        });
    }
}

impl App {
    /// Takes the keys; needed again after the user gives permission.
    fn watch(&mut self) {
        (self.key, self.others) = (None, None);
        // Asking for keys without the permission would make macOS ask for a second one.
        if self.unseen || !self.may_see_text {
            return;
        }
        self.key = Tap::new(&[mac::FLAGS], false, event);
        // Before the first reading it has nothing to take, so the start does not wait for it.
        later(|app| {
            app.others = Tap::new(&[mac::KEY_DOWN, mac::KEY_UP, mac::MOUSE_DOWN], true, event);
            app.take_keys();
        });
    }

    /// Other keys than the reading key pass through here only while they mean something, and until one that was taken is up.
    pub fn take_keys(&self) {
        if let Some(others) = &self.others {
            others.turn(self.can_stop() || self.hands.taken.is_some());
        }
    }

    fn permission(&mut self) {
        let before = (self.may_see_text, self.may_see_screen);
        self.may_see_text = mac::may_see_text();
        if self.face.window.is_some() {
            self.may_see_screen = mac::may_see_screen();
        }
        if before.0 != self.may_see_text {
            self.watch();
            self.ask_again();
        }
        if before != (self.may_see_text, self.may_see_screen) {
            self.refresh();
        }
    }

    /// A busy macOS can say no for a minute although the user has said yes, and it does not announce that it was wrong.
    fn ask_again(&self) {
        if !self.may_see_text {
            after(3.0, |app| {
                app.permission();
                app.ask_again();
            });
        }
    }

    pub fn tell(&mut self, notice: &str) {
        self.core.reader.tell(notice);
        self.refresh();
    }

    /// Silence, and nothing on its way may start any more.
    pub fn stop(&mut self) {
        self.core.stop();
        self.cancel();
    }

    fn quit(&mut self) {
        CLOSING.store(true, SeqCst);
        self.drive(false).ok();
        self.face.all().for_each(mac::end);
        self.core.reader.close();
        process::exit(0);
    }

    /// Starts the user's own cua-driver as a child, so that it shares this app's permissions.
    fn drive(&mut self, on: bool) -> Result<Value, String> {
        if !on {
            if let Some(mut driver) = self.driver.take() {
                let _ = driver.kill();
                let _ = driver.wait();
            }
            return Ok(Value::Null);
        }
        let home = var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let places = [home.join(".local/bin/cua-driver"), "/opt/homebrew/bin/cua-driver".into(), "/usr/local/bin/cua-driver".into()];
        let program = places.iter().find(|p| fs::exists(p).unwrap_or(false)).ok_or("cua-driver is not installed on this Mac")?;
        let socket = folder().join("drive.sock");
        if !self.is_driving() {
            let mut child = Command::new(program);
            child.args([Path::new("serve"), Path::new("--embedded"), Path::new("--socket"), &socket]);
            if self.unseen {
                // It would draw a pointer of its own on the user's screen.
                child.arg("--no-overlay");
            }
            child.env("CUA_DRIVER_EMBEDDED", "1").env("CUA_DRIVER_HOST_BUNDLE_ID", "app.infotransfer.two");
            self.driver = Some(child.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?);
        }
        Ok(json!({ "socket": socket }))
    }

    fn is_driving(&mut self) -> bool {
        self.driver.as_mut().is_some_and(|d| matches!(d.try_wait(), Ok(None)))
    }
}

/// Opens a list in System Settings, and puts this app on it.
fn allow(what: &str) -> Result<Value, String> {
    let pane = match what {
        "text" => "Privacy_Accessibility",
        "screen" => "Privacy_ScreenCapture",
        _ => return Err("there is a permission for text and one for the screen".into()),
    };
    if !wait(|app| app.unseen)? {
        if what == "text" { mac::ask_to_see_text() } else { mac::ask_to_see_screen() }
        let list = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        Command::new("/usr/bin/open").arg(list).status().map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

/// Asks macOS about opening at login, or changes it. A child does it, because
/// the library for this would stay in memory.
fn login(on: Option<bool>) -> Result<Value, String> {
    let word = on.map_or("ask", |on| if on { "on" } else { "off" });
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let done = Command::new(program).args(["--login", word]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    let now = done.is_ok_and(|done| done.stdout.starts_with(b"on"));
    let failed = on.is_some_and(|on| on != now);
    wait(move |app| {
        app.login = Some(now);
        if failed {
            app.tell("macOS did not allow this change. Look under Login Items in System Settings.");
        }
        app.refresh();
    })?;
    Ok(json!({ "on": now }))
}

/// Reads a text the way the key would, and answers with it. Finding it can
/// take a moment; what the user does meanwhile comes first.
fn read(app: Option<i32>, size: Option<Value>, find: impl FnOnce(i32, &Search) -> Result<Option<Found>, String>) -> Result<Value, String> {
    let (number, face, core) = wait(|app| (app.ask(), app.face.app, app.core.clone()))?;
    let search = Search::new(app.unwrap_or_else(mac::front_app), true, move || core.reader.is_current(number));
    let found = find(face, &search);
    wait(move |app| app.answer(number, found, size))?
}

/// Runs one command, from the command line or from a window.
pub fn answer(request: &Value) -> Value {
    if CLOSING.load(SeqCst) {
        return finish(Err("InfoTransfer is closing".into()));
    }
    match command(request) {
        Some(answer) => finish(answer),
        None if matches!(request["do"].as_str(), Some("read" | "sample")) => {
            let request = request.clone();
            wait(move |app| app.read_alone(&request)).unwrap_or_else(|problem| finish(Err(problem)))
        }
        None => CORE.get().map_or(Value::Null, |core| core.run(request)),
    }
}

/// The commands that need the Mac itself; nothing for all others.
fn command(request: &Value) -> Option<Result<Value, String>> {
    let number = |name: &str| request[name].as_f64().ok_or_else(|| format!("{name} must be a number"));
    let rect = || Ok::<_, String>(Rect { x: number("x")?, y: number("y")?, width: number("width")?, height: number("height")? });
    let text = |name: &str| request[name].as_str();
    let pid = request["pid"].as_i64().map(|pid| pid as i32);
    let on = request["on"].as_bool().or(text("on").map(|on| on != "off"));
    let done = Ok(Value::Null);
    let looks = matches!((text("do")?, text("what").unwrap_or("tap")), ("read-selection" | "read-point", _) | ("key", "tap" | "down"));
    if looks && pid.is_none() && wait(|app| app.unseen).unwrap_or(false) {
        return Some(Err("a hidden copy only reads from an app that is named with pid".into()));
    }
    Some(match text("do")? {
        "state" => state(),
        "stop" => wait(App::stop).map(|()| Value::Null),
        "read-selection" => read(pid, None, |_, search| Ok(eyes::selection(search)?)),
        "read-clipboard" => clipboard(),
        "read-point" => (|| {
            let place = [number("x")?, number("y")?];
            read(pid, Some(request["size"].clone()).filter(|s| !s.is_null()), |face, search| match eyes::block(place, pid, true, search)? {
                None => Ok(sight::page(place, pid, true, face)?),
                found => Ok(found),
            })
        })(),
        "read-area" => rect().and_then(|area| read(pid, None, |face, _| Ok(sight::boxed(area, face)?))),
        "key" => {
            let what = text("what").unwrap_or("tap").to_string();
            wait(move |app| app.key(&what, pid)).and_then(|answer| answer)
        }
        "draw" => (|| {
            let area = rect()?;
            wait(|app| app.hands.holding)?.then_some(()).ok_or("hold the key down first")?;
            face::ask(json!({ "do": "draw", "box": area }))?;
            face::settle();
            Ok(Value::Null)
        })(),
        "show" => {
            let name = text("window").unwrap_or("settings");
            match name {
                "welcome" | "settings" => face::ask(json!({ "do": "show", "window": name, "step": request["step"].as_u64().unwrap_or(1) })),
                _ => Err("there is a welcome window and a settings window".into()),
            }
        }
        // Closing the welcome is a change of the settings.
        "close" => face::ask_if_open(request).inspect(|_| face::settle()),
        "press" => face::ask_if_open(request).and_then(|answer| match answer {
            Value::Null => Err(format!("there is nothing called {} to press", text("name").unwrap_or_default())),
            answer => {
                face::settle();
                Ok(answer)
            }
        }),
        "screenshot" => face::ask_if_open(request).and_then(|answer| if answer.is_null() { Err("nothing is open to take a picture of".into()) } else { Ok(answer) }),
        "login" => login(on),
        "allow" => allow(text("what").unwrap_or("text")),
        "drive" => wait(move |app| app.drive(on != Some(false))).and_then(|answer| answer),
        "quit" => {
            CLOSING.store(true, SeqCst);
            after(0.1, App::quit);
            done
        }
        _ => return None,
    })
}

fn clipboard() -> Result<Value, String> {
    let number = wait(App::ask)?;
    let copied = face::ask(json!({ "do": "clipboard" }));
    wait(move |app| {
        if !app.asked(number) {
            return Ok(json!({ "late": true }));
        }
        let copied = copied?;
        match copied["text"].as_str() {
            _ if copied["hidden"] == true => app.tell(eyes::PASSWORD),
            Some(text) if !text.trim().is_empty() => _ = app.read_alone(&json!({ "do": "read", "text": text })),
            _ => app.tell("Nothing readable has been copied."),
        }
        Ok(Value::Null)
    })?
}

fn state() -> Result<Value, String> {
    let may_see_screen = mac::may_see_screen();
    let (mut all, open) = wait(move |app| {
        let mut all = app.core.state();
        all["may_see_text"] = json!(app.may_see_text);
        all["may_see_screen"] = json!(may_see_screen);
        all["holding"] = json!(app.hands.holding);
        all["looking"] = json!(app.hands.looking);
        all["drive"] = json!(app.is_driving());
        all["pid"] = json!(process::id());
        all["memory_mb"] = json!((mac::memory_mb() * 10.0).round() / 10.0);
        all["window_pid"] = json!(app.face.app);
        (all, app.face.is_open())
    })?;
    let mut windows = json!({ "window": null, "step": 1, "bar": [], "bar_text": null, "marked": false, "controls": [], "menu_bar": false });
    if open && let Ok(Value::Object(seen)) = face::ask_if_open(&json!({ "do": "state" })) {
        windows = Value::Object(seen);
    }
    if let (Value::Object(all), Value::Object(windows)) = (&mut all, windows) {
        all.extend(windows);
    }
    Ok(all)
}
