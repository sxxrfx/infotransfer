//! Drives the built app the way a user would, unseen and silent:
//! `sh app/build.sh && cargo test --test app -- --ignored`

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const APP: &str = "target/InfoTransfer 2.app/Contents/MacOS/InfoTransfer";
const LONG: &str = "The old bridge was closed for the winter, so we walked along the river until the first houses came into view. \
    Nobody had lit a lamp yet. A dog looked at us from a doorway and went back to sleep, and we went on in the dark.";

/// A running copy with a folder of its own.
struct Copy {
    folder: PathBuf,
    app: Child,
}

impl Copy {
    /// `name` is short, because the path of a socket has at most 104 letters.
    fn start(name: &str, settings: Value) -> Copy {
        let folder = PathBuf::from("target/t").join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("settings.json"), settings.to_string()).unwrap();
        let app = Copy::program(&folder).stdout(Stdio::null()).spawn().expect("build the app first: sh app/build.sh");
        let copy = Copy { folder, app };
        copy.until("it answers", |state| state["ok"] == true);
        copy
    }

    fn program(folder: &Path) -> Command {
        let mut program = Command::new(APP);
        program.env("INFOTRANSFER_HOME", folder).env("INFOTRANSFER_UNSEEN", "1").env("INFOTRANSFER_SILENT", "1");
        program
    }

    /// One command through the command line.
    fn run(&self, words: &[&str]) -> Value {
        let answer = Copy::program(&self.folder).args(words).output().unwrap().stdout;
        serde_json::from_slice(&answer).unwrap()
    }

    fn state(&self) -> Value {
        self.run(&["state"])
    }

    fn until(&self, what: &str, is_so: impl Fn(&Value) -> bool) -> Value {
        self.within(5.0, what, is_so)
    }

    fn within(&self, seconds: f64, what: &str, is_so: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let state = self.state();
            if is_so(&state) {
                return state;
            }
            assert!(start.elapsed().as_secs_f64() < seconds, "waited {seconds} seconds until {what}: {state:#}");
            sleep(Duration::from_millis(30));
        }
    }

    fn read_long(&self) -> Value {
        assert_eq!(self.run(&["read", LONG])["ok"], true);
        self.until("a word is spoken and the bar is up", |s| s["status"] == "reading" && !s["word"].is_null() && s["bar"][0].is_string())
    }

    /// The window program, showing the sentence to practise with.
    fn practise(&self) -> String {
        self.run(&["show", "welcome", "3"]);
        self.until("the welcome window is open", |s| s["window"] == "welcome")["window_pid"].to_string()
    }

    fn processor_time(&self) -> String {
        shell(&format!("ps -o cputime= -p {}", self.app.id()))
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = Copy::program(&self.folder).arg("quit").output();
        sleep(Duration::from_millis(300));
        let _ = self.app.kill();
        let _ = self.app.wait();
    }
}

fn shell(line: &str) -> String {
    let done = Command::new("/bin/sh").args(["-c", line]).output().unwrap();
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

fn is_running(pid: &Value) -> bool {
    !shell(&format!("ps -o stat= -p {pid} | grep -v Z")).is_empty()
}

fn welcomed() -> Value {
    json!({ "welcomed": true })
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn it_waits_alone_and_does_nothing() {
    let copy = Copy::start("wait", welcomed());
    sleep(Duration::from_secs(1));
    let state = copy.state();
    assert_eq!(state["window_pid"], 0);
    assert!(state["memory_mb"].as_f64().unwrap() < 8.0, "{state:#}");
    let before = copy.processor_time();
    sleep(Duration::from_secs(5));
    assert_eq!(copy.processor_time(), before);
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn the_window_program_comes_with_a_reading_and_goes_after_it() {
    let copy = Copy::start("comes", welcomed());
    let window = copy.read_long()["window_pid"].clone();
    assert!(is_running(&window));
    copy.run(&["stop"]);
    sleep(Duration::from_secs(15));
    assert_eq!(copy.state()["window_pid"], window, "it is kept for a while, for the next reading");
    copy.within(12.0, "the window program has ended", |s| s["window_pid"] == 0);
    sleep(Duration::from_millis(500));
    assert!(!is_running(&window));
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn the_picture_in_the_menu_bar_can_stay() {
    let copy = Copy::start("menu", json!({ "welcomed": true, "menu_bar": true }));
    copy.until("the menu bar picture is there", |s| s["menu_bar"] == true);
    copy.run(&["set", "menu_bar=false"]);
    copy.until("the menu bar picture is gone", |s| s["menu_bar"] == false);
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_crashed_window_program_comes_back_and_the_voice_goes_on() {
    let copy = Copy::start("crash", welcomed());
    let before = copy.read_long();
    shell(&format!("kill -9 {}", before["window_pid"]));
    let after = copy.until("the bar is back", |s| s["window_pid"] != before["window_pid"] && s["bar"][0].is_string());
    assert_eq!((&after["status"], &after["reading"]), (&json!("reading"), &before["reading"]));
    copy.until("the voice went on", |s| s["word"]["from"].as_u64() > before["word"]["from"].as_u64());
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_hanging_window_program_holds_nothing_up() {
    let copy = Copy::start("hang", welcomed());
    let window = copy.read_long()["window_pid"].clone();
    shell(&format!("kill -STOP {window}"));
    copy.run(&["stop"]);
    copy.run(&["read", LONG]);
    let asked = Instant::now();
    let state = copy.until("the voice speaks", |s| s["status"] == "reading" && !s["first_sound_ms"].is_null());
    assert!(asked.elapsed() < Duration::from_secs(3));
    assert!(state["first_sound_ms"].as_f64().unwrap() < 250.0, "{state:#}");
    drop(copy);
    assert!(!is_running(&window));
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_tap_silences_it_even_when_the_app_in_front_hangs() {
    let copy = Copy::start("tap", welcomed());
    let window = copy.read_long()["window_pid"].clone();
    shell(&format!("kill -STOP {window}"));
    copy.run(&["key", "tap", &format!("pid={window}")]);
    assert_eq!(copy.run(&["wait", "for=paused", "seconds=0.2"])["ok"], true);
    // What that app answers in the end changes nothing.
    assert_eq!(copy.run(&["wait", "for=reading", "seconds=6"])["ok"], false);
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_tap_counts_when_the_release_of_the_one_before_got_lost() {
    let copy = Copy::start("lost", welcomed());
    copy.read_long();
    let me = format!("pid={}", copy.app.id());
    copy.run(&["key", "down", &me]);
    sleep(Duration::from_millis(800));
    copy.run(&["key", "tap", &me]);
    assert_eq!(copy.run(&["wait", "for=paused", "seconds=1"])["ok"], true);
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn it_never_looks_under_the_pointer_when_the_app_is_named() {
    let copy = Copy::start("named", welcomed());
    // This test has no windows, so there is nothing to read in it.
    copy.run(&["key", "tap", &format!("pid={}", std::process::id())]);
    let state = copy.until("it says so", |s| !s["notice"].is_null() || s["looking"] == true);
    assert_eq!((&state["looking"], &state["notice"]), (&json!(false), &json!("There is no text to read here.")));
    for words in [&["key", "tap"][..], &["read-selection"], &["read-point", "10", "10", "page"]] {
        assert_eq!(copy.run(words)["ok"], false, "a hidden copy must not look at the user's own windows");
    }
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn opening_it_again_shows_the_settings_of_the_copy_that_runs() {
    let copy = Copy::start("again", welcomed());
    let start = Instant::now();
    assert!(Copy::program(&copy.folder).status().unwrap().success());
    assert!(start.elapsed() < Duration::from_secs(2));
    let state = copy.until("the settings are open", |s| s["window"] == "settings");
    assert_eq!(state["pid"], copy.app.id());
    copy.run(&["close"]);
    copy.until("the settings are closed", |s| s["window"].is_null());
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn quitting_ends_both_programs() {
    let mut copy = Copy::start("quit", welcomed());
    let window = copy.read_long()["window_pid"].clone();
    assert_eq!(copy.run(&["quit"])["ok"], true);
    assert!(copy.app.wait().unwrap().success());
    sleep(Duration::from_millis(300));
    assert!(!is_running(&window));
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn opening_it_while_it_quits_leaves_a_copy_running() {
    let mut copy = Copy::start("while", welcomed());
    assert_eq!(copy.run(&["quit"])["ok"], true);
    let next = Copy::program(&copy.folder).stdout(Stdio::null()).spawn().unwrap();
    copy.app.wait().unwrap();
    let old = std::mem::replace(&mut copy.app, next).id();
    let state = copy.until("the new copy answers", |s| s["ok"] == true);
    assert_ne!(state["pid"], old);
    assert_eq!(state["pid"], copy.app.id());
}

fn the_keys_work(name: &str, key: &str) {
    let copy = Copy::start(name, json!({ "key": key }));
    let window = format!("pid={}", copy.practise());
    copy.run(&["key", "tap", &window]);
    let state = copy.until("the practice sentence is read and marked", |s| s["status"] == "reading" && s["marked"] == true);
    let size = state["size"].clone();

    copy.run(&["key", "down", &window]);
    assert_eq!(copy.run(&["key", "less"])["taken"], true);
    let less = copy.until("it reads less", |s| s["size"] != size && s["size"].is_string());
    assert_eq!(copy.run(&["key", "more"])["taken"], true);
    copy.until("it reads as much as before", |s| s["size"] == size && s["size"] != less["size"]);
    let speed = less["settings"]["speed"].as_f64().unwrap();
    assert_eq!(copy.run(&["key", "faster"])["taken"], true);
    copy.until("it reads faster", |s| s["settings"]["speed"].as_f64().unwrap() > speed);
    assert_eq!(copy.run(&["key", "slower"])["taken"], true);
    copy.until("it reads as fast as before", |s| s["settings"]["speed"] == speed);
    copy.run(&["key", "up"]);

    assert_eq!(copy.run(&["key", "escape"])["taken"], true);
    copy.until("it is silent", |s| s["status"] == "idle");
    assert_eq!(copy.run(&["key", "less"])["taken"], false, "the arrows belong to the other apps again");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn the_arrows_work_while_right_option_is_held() {
    the_keys_work("option", "option");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn the_arrows_work_while_fn_is_held() {
    the_keys_work("fn", "fn");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_box_can_be_drawn_only_while_the_key_is_held() {
    let copy = Copy::start("box", welcomed());
    // One dot of the screen never holds text, whatever is on it.
    let dot = ["draw", "0", "0", "1", "1"];
    assert_eq!(copy.run(&dot)["ok"], false);
    // The app has no window of its own while it waits, so nothing on the user's screen is looked at.
    copy.run(&["key", "down", &format!("pid={}", copy.app.id())]);
    copy.until("the hint is up", |s| s["holding"] == true);
    assert_eq!(copy.run(&dot)["ok"], true);
    copy.run(&["key", "up"]);
    let state = copy.within(20.0, "the box was looked at", |s| s["looking"] == false);
    assert_eq!(state["status"], "idle");
}
