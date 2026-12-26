//! Users who do anything in any order, while anything goes wrong. The rules
//! hold for all of them. `USERS=100000 cargo test anyone` tries more, and
//! `SEED=17` only one.

use super::*;
use crate::mac::{COMMAND, FLAGS, OPTION, Wish};
use fibers::below;

/// Since when it has to be silent, if the user asked for silence.
#[derive(Default)]
struct Quiet(Option<u64>);

impl Quiet {
    fn begin(&mut self) {
        self.0.get_or_insert_with(fibers::now);
    }
    #[track_caller]
    fn check(&self, did: &[String]) {
        // One round of the speakers can be under way, and stopping fades out for 8 ms.
        const SETTLED: u64 = 30_000_000;
        if let Some(since) = self.0 {
            assert!(mac(|m| m.sound.is_silent_since(since + SETTLED)), "sound after the user asked for silence at {since}, {:?} now {}: {did:?}", heard().last(), fibers::now());
        }
    }
}

fn user() {
    open();
    let texts = [LONG, "One two three.", PAGE, "Cherry trees.\n\n日本語\n\nin flower again."];
    let mut did: Vec<String> = vec![];
    let mut quiet = Quiet::default();
    let mut trouble = false;
    for _ in 0..30 {
        let what = below(26);
        let is_idle = status() == "idle";
        let going = matches!(&*status(), "reading" | "starting");
        let name = match what {
            0..=2 => {
                quiet = Quiet::default();
                read(texts[below(4) as usize]);
                "read"
            }
            3 | 4 => {
                let selected = below(2) == 0;
                let app = show_editor(texts[below(3) as usize], if selected { "One two" } else { "" });
                app.delay.set([100_000, 5_000_000, 100_000_000, 1_000_000_000][below(4) as usize]);
                mac(|m| {
                    m.apps.truncate(1);
                    m.pointer = [60.0 + below(400) as f64, 50.0];
                });
                "another app"
            }
            5..=8 => {
                key_down();
                wait(below(500) as f64 / 1e3);
                key_up();
                if going {
                    quiet.begin();
                    quiet.check(&did);
                    // What is selected elsewhere is read instead.
                    wait(0.05);
                }
                quiet = Quiet::default();
                "tap"
            }
            9..=11 => {
                let taken = escape();
                assert!(taken || is_idle, "Escape went to the app in front: {did:?}");
                quiet.begin();
                "escape"
            }
            12 => {
                run("stop");
                quiet.begin();
                "stop"
            }
            13 => {
                run("pause");
                quiet.begin();
                "pause"
            }
            14 => {
                run("resume");
                quiet = Quiet::default();
                "resume"
            }
            15 | 16 => {
                key_down();
                wait(0.05 + below(500) as f64 / 1e3);
                let arrow = 123 + below(4) as i64;
                if press(arrow, OPTION) {
                    quiet = Quiet::default();
                }
                key_up();
                "arrow"
            }
            17 => {
                run(["less", "more", "again"][below(3) as usize]);
                quiet = Quiet::default();
                "less or more"
            }
            18 => {
                ask(json!({ "do": "set", "speed": 0.75 + below(6) as f64 / 4.0, "silence": below(3) as f64 / 2.0 }));
                "speed"
            }
            19 => {
                input(crate::mac::keystroke(FLAGS, RIGHT_OPTION, OPTION | COMMAND).unwrap());
                "another shortcut"
            }
            20 => {
                trouble = true;
                mac(|m| match below(6) {
                    0 => m.sound.refuses = below(3) as usize,
                    1 => m.sound.is_dead = true,
                    2 => m.sound.hangs = true,
                    3 => m.sound.has_moved = true,
                    4 => m.sound.voice = below(400) * 1_000_000,
                    _ => m.sound.delay = std::time::Duration::from_millis(below(500)),
                });
                "sound trouble"
            }
            21 => {
                mac(|m| (m.sound.is_dead, m.sound.hangs, m.sound.refuses) = (false, false, 0));
                // Speakers that were dead still fade out what they had.
                quiet.0 = quiet.0.map(|_| fibers::now());
                "sound works"
            }
            22 => {
                let window = state()["window_pid"].as_i64().unwrap_or(0) as i32;
                match below(2) {
                    _ if window == 0 => {}
                    0 => fibers::end(window),
                    _ => fibers::stop(window, true),
                }
                "window trouble"
            }
            23 => {
                wish(Wish::Reopen);
                "open again"
            }
            _ => {
                wait(if below(8) == 0 { 25.0 } else { below(1500) as f64 / 1e3 });
                "wait"
            }
        };
        did.push(name.into());
        if below(3) == 0 {
            wait(below(80) as f64 / 1e3);
        }
        quiet.check(&did);
        if !trouble && status() == "reading" {
            let from = fibers::now();
            wait(1.3);
            assert!(status() != "reading" || !mac(|m| m.sound.is_silent_since(from)), "it says reading without sound: {did:?}");
        }
    }
    // Whatever happened: it can be silenced, reads again, and rests in the end.
    mac(|m| (m.sound.is_dead, m.sound.hangs, m.sound.refuses, m.sound.voice) = (false, false, 0, 0));
    run("stop");
    assert_silent(0.5);
    let before = heard().len();
    within(20.0, "it reads again", || {
        if status() == "idle" {
            read("That was all of it.");
        }
        status() == "reading"
    });
    within(20.0, "it is over", || status() == "idle");
    wait(1.0);
    let said: Vec<_> = heard()[before..].iter().map(|h| h.word.clone()).collect();
    assert!(said.join(" ").ends_with("That was all of it."), "{said:?}: {did:?}");
    // A window that hangs is replaced by the next one.
    within(90.0, "the settings are open", || {
        wish(Wish::Reopen);
        wait(1.0);
        shown().window.is_some() && state()["window"] == "settings"
    });
    ask(json!({ "do": "close" }));
    within(60.0, "nothing is left", is_at_rest);
    run("quit");
    until_ended();
    wait(3.0);
    assert!(!mac(|m| m.sound.played_at_exit));
    assert!(mac(|m| m.started.clone()).iter().all(|(id, name)| name != "InfoTransfer" || !is_running(*id)), "a window program is left: {did:?}");
}

/// Otherwise a seed that fails would be of no use.
#[test]
fn the_same_seed_does_the_same_again() {
    let run = |seed| {
        let end = std::cell::RefCell::default();
        once(seed, 8, || {
            user();
            end.replace((fibers::now(), fibers::wakes(), below(u64::MAX), words()));
        });
        end.into_inner()
    };
    // Backwards, so that each has others before it.
    let count = std::env::var("USERS").ok().and_then(|n| n.parse().ok()).unwrap_or(8);
    let (there, mut back): (Vec<_>, Vec<_>) = ((0..count).map(run).collect(), (0..count).rev().map(run).collect());
    back.reverse();
    for (seed, (one, other)) in there.iter().zip(&back).enumerate() {
        assert_eq!(one, other, "seed {seed}");
    }
}

#[test]
fn the_rules_hold_for_anyone() {
    let read = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let (first, count) = read("SEED").map_or((0, read("USERS").unwrap_or(100)), |user| (user, 1));
    let next = std::sync::atomic::AtomicU64::new(first);
    std::thread::scope(|all| {
        for _ in 0..6.min(count) {
            all.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= first + count {
                        break;
                    }
                    once(seed, [0, 200, 40, 8][seed as usize % 4], user);
                }
            });
        }
    });
}
