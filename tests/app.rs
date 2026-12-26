//! Drives the built app the way a user would, unseen and silent:
//! `sh app/build.sh && cargo test --test app -- --ignored --test-threads 2`

use serde_json::{Value, json};
use std::fs;
use std::io::Write;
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
    program: PathBuf,
}

impl Copy {
    /// `name` is short, because the path of a socket has at most 104 letters.
    fn start(name: &str, settings: Value) -> Copy {
        Copy::start_with(name, settings, None)
    }

    /// `other` is a part of the app, and the script that stands in for it.
    fn start_with(name: &str, settings: Value, other: Option<(&str, &str)>) -> Copy {
        let folder = PathBuf::from("target/t").join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("settings.json"), settings.to_string()).unwrap();
        let mut program = PathBuf::from(APP);
        if let Some((part, script)) = other {
            shell(&format!("cp -Rc 'target/InfoTransfer 2.app' {0}/It.app && mkfifo {0}/says", folder.display()));
            let part = folder.join("It.app/Contents").join(part);
            fs::remove_file(&part).unwrap();
            fs::write(&part, format!("#!/bin/sh\n{script}\n")).unwrap();
            shell(&format!("chmod +x {}", part.display()));
            program = folder.join("It.app/Contents/MacOS/InfoTransfer");
        }
        let app = Copy::command(&program, &folder).stdout(Stdio::null()).spawn().expect("build the app first: sh app/build.sh");
        let copy = Copy { folder, app, program };
        copy.until("it answers", |state| state["ok"] == true);
        copy
    }

    fn command(program: &Path, folder: &Path) -> Command {
        let mut command = Command::new(program);
        command.env("INFOTRANSFER_HOME", folder).env("INFOTRANSFER_UNSEEN", "1").env("INFOTRANSFER_SILENT", "1");
        command
    }

    /// The command line, for this copy.
    fn program(&self) -> Command {
        Copy::command(&self.program, &self.folder)
    }

    /// One command through the command line.
    fn run(&self, words: &[&str]) -> Value {
        let answer = self.program().args(words).output().unwrap().stdout;
        serde_json::from_slice(&answer).unwrap()
    }

    /// One command that takes its text from standard input.
    fn pipe(&self, words: &[&str], text: &str) -> Value {
        let mut asked = self.program().args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        // The rest of a text that is far too long is not waited for.
        let _ = asked.stdin.take().unwrap().write_all(text.as_bytes());
        serde_json::from_slice(&asked.wait_with_output().unwrap().stdout).unwrap()
    }

    /// What the stand-in for the window program says next.
    fn window_says(&self, line: &Value) {
        fs::OpenOptions::new().write(true).open(self.folder.join("says")).unwrap().write_all(format!("{line}\n").as_bytes()).unwrap();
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

    /// In hundredths of a second.
    fn processor_time(&self) -> u32 {
        let time = shell(&format!("ps -o cputime= -p {}", self.app.id()));
        time.replace([':', '.'], "").parse().unwrap()
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.program().arg("quit").output();
        // Killed before it has closed its sound, it would leave that running in macOS.
        for _ in 0..200 {
            if self.app.try_wait().is_ok_and(|ended| ended.is_some()) {
                break;
            }
            sleep(Duration::from_millis(10));
        }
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
    // macOS tells every program about sound outputs that come and go, such as
    // those of the other tests. That takes 0.3 ms each time.
    let used = copy.processor_time() - before;
    assert!(used <= 2, "{used}0 ms");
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
    assert!(copy.program().status().unwrap().success());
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
    let next = copy.program().stdout(Stdio::null()).spawn().unwrap();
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

/// Stands in for the window program: hears nothing, and says what a test writes into a pipe.
const WINDOW: (&str, &str) = ("Helpers/InfoTransfer", "exec cat <> \"$INFOTRANSFER_HOME/says\"");

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_box_that_escape_ended_is_not_read() {
    let copy = Copy::start_with("given-up", welcomed(), Some(WINDOW));
    copy.run(&["key", "down", &format!("pid={}", copy.app.id())]);
    copy.until("the hint is up", |s| s["holding"] == true && s["window_pid"] != 0);
    copy.window_says(&json!({ "do": "drawing" }));
    sleep(Duration::from_millis(200));
    assert_eq!(copy.run(&["key", "escape"])["taken"], true);
    copy.run(&["key", "up"]);
    copy.window_says(&json!({ "do": "drew", "box": [[0, 0], [1, 1]] }));
    // Looking at a box ends with a notice when there is nothing in it.
    for _ in 0..40 {
        let state = copy.state();
        assert_eq!((&state["looking"], &state["notice"], &state["status"]), (&json!(false), &Value::Null, &json!("idle")));
        sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_wish_that_took_long_does_not_come_after_escape_or_a_newer_one() {
    let copy = Copy::start_with("late", welcomed(), Some(WINDOW));
    let copied = |number: u32| copy.window_says(&json!({ "answer": number, "text": "This was copied a while ago." }));
    for newer in [&["key", "escape"][..], &["read", LONG]] {
        std::thread::scope(|all| {
            let wish = all.spawn(|| copy.run(&["read-clipboard"]));
            sleep(Duration::from_millis(500));
            let answer = copy.run(newer);
            assert!(answer["taken"] == true || newer[0] == "read", "Escape was given to the app in front");
            copied(if newer[0] == "read" { 2 } else { 1 });
            assert_eq!(wish.join().unwrap()["late"], true);
        });
        let read = copy.run(&["wait", "for=reading", "seconds=1"])["text"].clone();
        assert_eq!(read, if newer[0] == "read" { json!(LONG) } else { Value::Null });
    }
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_pause_also_ends_a_wish_that_takes_long() {
    let copy = Copy::start_with("late-pause", welcomed(), Some(WINDOW));
    copy.run(&["read", LONG]);
    copy.until("it reads", |s| s["status"] == "reading" && s["window_pid"] != 0);
    std::thread::scope(|all| {
        let wish = all.spawn(|| copy.run(&["read-clipboard"]));
        sleep(Duration::from_millis(300));
        copy.run(&["pause"]);
        copy.window_says(&json!({ "answer": 1, "text": "This was copied a while ago." }));
        assert_eq!(wish.join().unwrap()["late"], true);
    });
    sleep(Duration::from_millis(300));
    let state = copy.state();
    assert_eq!((&state["status"], &state["text"]), (&json!("paused"), &json!(LONG)));
    copy.run(&["stop"]);
    assert_eq!(copy.run(&["key", "escape"])["taken"], false, "nothing is left to stop");

    copy.run(&["read", LONG]);
    std::thread::scope(|all| {
        let wish = all.spawn(|| copy.run(&["read-clipboard"]));
        sleep(Duration::from_millis(300));
        copy.run(&["again"]);
        copy.window_says(&json!({ "answer": 2, "text": "This was copied a while ago." }));
        assert_eq!(wish.join().unwrap()["late"], true);
    });
    copy.until("it is over", |s| s["status"] == "idle" || s["word"]["from"].as_u64() > Some(20));
    copy.run(&["set", "speed=2"]);
    copy.within(20.0, "it is over", |s| s["status"] == "idle");
    // After a reading there is a moment in which Escape puts away the bar.
    sleep(Duration::from_millis(4500));
    assert_eq!(copy.run(&["key", "escape"])["taken"], false, "nothing is left to stop");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_late_picture_says_nothing_over_a_newer_reading() {
    let copy = Copy::start_with("cover", welcomed(), Some(("MacOS/Sight", "sleep 1; echo '[]'")));
    copy.run(&["key", "down", &format!("pid={}", copy.app.id())]);
    copy.until("the hint is up", |s| s["holding"] == true);
    copy.run(&["draw", "100", "100", "200", "100"]);
    copy.run(&["key", "up"]);
    copy.until("the box is looked at", |s| s["looking"] == true);
    copy.run(&["read", LONG]);
    let since = Instant::now();
    while since.elapsed() < Duration::from_millis(2500) {
        let state = copy.state();
        assert_eq!((&state["looking"], &state["notice"]), (&json!(false), &Value::Null));
        sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_picture_that_could_not_be_read_is_not_called_empty() {
    let copy = Copy::start_with("blind", welcomed(), Some(("MacOS/Sight", "exit 1")));
    copy.run(&["key", "down", &format!("pid={}", copy.app.id())]);
    copy.until("the hint is up", |s| s["holding"] == true);
    copy.run(&["draw", "100", "100", "200", "100"]);
    copy.run(&["key", "up"]);
    let state = copy.until("it says so", |s| !s["notice"].is_null());
    assert_eq!(state["notice"], "The picture could not be read. Try again.");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn the_answer_to_a_picture_does_not_wait_for_what_the_helper_does_next() {
    let copy = Copy::start_with("next", welcomed(), Some(("MacOS/Sight", "echo '[]'; exec >&-; sleep 3; touch \"$INFOTRANSFER_HOME/ready\"")));
    copy.run(&["key", "down", &format!("pid={}", copy.app.id())]);
    copy.until("the hint is up", |s| s["holding"] == true);
    copy.run(&["draw", "100", "100", "200", "100"]);
    copy.run(&["key", "up"]);
    let state = copy.within(2.5, "it says so", |s| !s["notice"].is_null());
    assert_eq!(state["notice"], "There is no text in that box.");
    let ready = copy.folder.join("ready");
    assert!(!ready.exists());
    copy.within(6.0, "the helper has finished", |_| ready.exists());
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_picture_that_was_scrolled_meanwhile_is_read_without_marks() {
    let stand_in = r#"exec 3<&0; cat <&3 > "$INFOTRANSFER_HOME/told" & exec cat <> "$INFOTRANSFER_HOME/says""#;
    let copy = Copy::start_with("scrolled", welcomed(), Some(("Helpers/InfoTransfer", stand_in)));
    let text = "Cherry trees are in flower again.";
    let words = json!([{ "from": 0, "length": 6, "place": [[100, 100], [40, 20]] }, { "from": 7, "length": 5, "place": [[145, 100], [40, 20]] }]);
    let seen = json!([{ "text": text, "frame": [[100, 100], [200, 20]], "last": [[100, 100], [200, 20]], "words": words, "isHead": false }]);
    let sight = copy.folder.join("It.app/Contents/MacOS/Sight");
    fs::remove_file(&sight).unwrap();
    fs::write(&sight, format!("#!/bin/sh\nsleep 3; echo '{seen}'\n")).unwrap();
    shell(&format!("chmod +x {}", sight.display()));
    let marks = |has_scrolled| {
        let told = || fs::read_to_string(copy.folder.join("told")).unwrap_or_default().matches("\"mark\":{").count();
        let before = told();
        copy.run(&["key", "down", &format!("pid={}", copy.app.id())]);
        copy.until("the hint is up", |s| s["holding"] == true);
        copy.window_says(&json!({ "do": "drawing" }));
        copy.window_says(&json!({ "do": "drew", "box": [[100, 100], [200, 20]] }));
        copy.run(&["key", "up"]);
        copy.until("the box is looked at", |s| s["looking"] == true);
        copy.within(2.0, "the window program knows where the picture is", |_| fs::read_to_string(copy.folder.join("told")).unwrap_or_default().contains("\"picture\":[200.0,110.0]"));
        if has_scrolled {
            copy.window_says(&json!({ "do": "lose" }));
        }
        assert_eq!(copy.run(&["wait", "for=reading", "seconds=5"])["text"], text);
        copy.run(&["wait", "for=idle", "seconds=10"]);
        told() - before
    };
    let (still, scrolled) = (marks(false), marks(true));
    assert!(still > 0 && scrolled == 0, "{still} marks, and {scrolled} after scrolling");
}

/// On a full disk macOS throws away what it prepared, and preparing it again can take a minute.
#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_picture_is_read_while_macos_prepares_for_the_one_before() {
    let folder = PathBuf::from("target/t/unready");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let home = fs::canonicalize(&folder).unwrap();
    let look = || Command::new("target/InfoTransfer 2.app/Contents/MacOS/Sight").env("CFFIXED_USER_HOME", &home).stdout(Stdio::piped()).spawn().unwrap();
    let mut first = look();
    sleep(Duration::from_millis(400));
    let seen: Value = serde_json::from_slice(&look().wait_with_output().unwrap().stdout).unwrap();
    assert!(first.try_wait().unwrap().is_none(), "the second waited for the first");
    assert_eq!(seen[0]["text"], "A warm week");
    assert_eq!(seen[0]["words"].as_array().unwrap().len(), 3);
    first.kill().unwrap();
    first.wait().unwrap();
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn words_light_up_only_in_the_text_that_is_read() {
    let copy = Copy::start("other", welcomed());
    copy.run(&["key", "tap", &format!("pid={}", copy.practise())]);
    copy.until("the practice sentence is read and marked", |s| s["status"] == "reading" && s["marked"] == true);
    copy.run(&["read", LONG]);
    copy.until("the new text is heard", |s| s["text"] == LONG && s["word"]["from"].as_u64() > Some(3));
    for _ in 0..20 {
        let state = copy.state();
        assert!(state["marked"] == false && LONG.contains(state["bar_text"].as_str().unwrap_or("nothing")), "{state:#}");
        sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn the_practice_ends_with_its_words_and_their_length() {
    let copy = Copy::start("practised", json!({ "speed": 2.0 }));
    copy.run(&["key", "tap", &format!("pid={}", copy.practise())]);
    let during = copy.until("the practice sentence is read", |s| s["status"] == "reading");
    assert!(during["practised"].is_null(), "{during:#}");
    let after = copy.within(9.0, "it is over", |s| s["practised"].is_object());
    assert_eq!(after["status"], "idle");
    let words = after["practised"]["words"].as_array().unwrap();
    let text: Vec<_> = words.iter().map(|w| w["text"].as_str().unwrap()).collect();
    assert!(text.join(" ").starts_with("The first warm week of spring brings"), "{text:?}");
    assert!(words.iter().all(|w| (0.01..2.0).contains(&w["seconds"].as_f64().unwrap())), "{words:?}");
    assert_eq!(after["practised"]["first_sound_ms"], after["first_sound_ms"]);

    copy.run(&["read", LONG]);
    let later = copy.until("another text is read", |s| s["text"] == LONG && s["status"] == "reading");
    assert_eq!(later["practised"], after["practised"], "the window still shows how the practice went");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_hanging_window_program_is_replaced_when_a_window_is_wanted() {
    let copy = Copy::start("replace", welcomed());
    let old = copy.read_long()["window_pid"].clone();
    shell(&format!("kill -STOP {old}"));
    // More than fits in the pipe to it.
    for _ in 0..200 {
        copy.run(&["read", LONG]);
    }
    let asked = Instant::now();
    // This opens the app again, as a second click in the Finder does.
    assert!(copy.program().status().unwrap().success());
    assert!(asked.elapsed() < Duration::from_secs(6), "it took {:?}", asked.elapsed());
    let state = copy.until("the settings are open", |s| s["window"] == "settings");
    assert_ne!(state["window_pid"], old);
    assert_eq!(state["status"], "reading");
    copy.within(4.0, "the old one is gone", |_| !is_running(&old));
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn settings_that_open_by_themselves_know_what_is_allowed() {
    let stand_in = r#"cat "$INFOTRANSFER_HOME/says" & cat > "$INFOTRANSFER_HOME/told""#;
    let copy = Copy::start_with("allowed", welcomed(), Some(("Helpers/InfoTransfer", stand_in)));
    copy.run(&["read", LONG]);
    // A click on the picture in the menu bar opens them without asking the core.
    copy.window_says(&json!({ "do": "window", "name": "settings" }));
    sleep(Duration::from_millis(500));
    let told = fs::read_to_string(copy.folder.join("told")).unwrap();
    let told: Vec<Value> = told.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let last = told.iter().rev().find_map(|line| line.get("state")).unwrap();
    assert_eq!(last["may_see_screen"], copy.state()["may_see_screen"]);
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn quitting_also_ends_a_window_program_that_was_let_go() {
    let copy = Copy::start("let-go", welcomed());
    let old = copy.read_long()["window_pid"].clone();
    shell(&format!("kill -STOP {old}"));
    copy.run(&["show", "settings"]);
    copy.run(&["quit"]);
    sleep(Duration::from_millis(700));
    assert!(!is_running(&old));
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_text_that_is_too_long_is_called_too_long() {
    let copy = Copy::start("too-long", welcomed());
    for size in [500_000, 1_000_000, 8_000_000] {
        let answer = copy.pipe(&["read", "-"], &"word ".repeat(size));
        assert_eq!((&answer["ok"], &answer["error"]), (&json!(false), &json!("This text is too long to read in one go. Select a part of it.")));
    }
    drop(copy);
    let closed = Copy::command(Path::new(APP), Path::new("target/t/too-long")).args(["read", "hello"]).output().unwrap().stdout;
    assert_eq!(serde_json::from_slice::<Value>(&closed).unwrap()["error"], "InfoTransfer is not open");
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_word_with_a_dash_never_opens_the_app() {
    let folder = PathBuf::from("target/t/dash");
    let _ = fs::remove_dir_all(&folder);
    for (word, is_known) in [("--help", true), ("-h", true), ("--version", false), ("-x", false)] {
        let mut asked = Copy::command(Path::new(APP), &folder).arg(word).stdout(Stdio::piped()).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while asked.try_wait().unwrap().is_none() {
            if Instant::now() > end {
                let _ = asked.kill();
                panic!("{word} opened the app");
            }
            sleep(Duration::from_millis(10));
        }
        let answer: Value = serde_json::from_slice(&asked.wait_with_output().unwrap().stdout).unwrap();
        assert_eq!((answer["ok"] == true, answer["commands"].is_array()), (is_known, is_known), "{word}: {answer}");
    }
    assert!(!folder.exists());
}

#[test]
#[ignore = "needs the built app: sh app/build.sh"]
fn a_permission_that_macos_denies_for_a_moment_comes_back() {
    let folder = PathBuf::from("target/t/denied");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("settings.json"), welcomed().to_string()).unwrap();
    // Answers in the place of macOS: no, as long as there is a file called `no`.
    let answers = r#"
        #include <unistd.h>
        unsigned char AXIsProcessTrusted(void);
        static unsigned char answer(void) { return access("target/t/denied/no", F_OK) != 0; }
        __attribute__((used, section("__DATA,__interpose"))) static void *both[] = { answer, AXIsProcessTrusted };
    "#;
    fs::write(folder.join("macos.c"), answers).unwrap();
    fs::write(folder.join("no"), "").unwrap();
    shell("cc -dynamiclib -framework ApplicationServices -o target/t/denied/macos.dylib target/t/denied/macos.c");
    let library = fs::canonicalize(folder.join("macos.dylib")).unwrap();
    let app = Copy::command(Path::new(APP), &folder).env("DYLD_INSERT_LIBRARIES", library).stdout(Stdio::null()).spawn().unwrap();
    let copy = Copy { folder, app, program: APP.into() };
    copy.until("macOS says no", |state| state["may_see_text"] == false);
    fs::remove_file(copy.folder.join("no")).unwrap();
    copy.until("it asked again", |state| state["may_see_text"] == true);
}
