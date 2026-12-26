//! The terminal's side: words become commands, and a hidden copy keeps out of the way.

use super::*;
use crate::command::{help, parse};

#[test]
fn terminal_words_become_commands() {
    let typed = |words: &[&str]| parse(&words.iter().map(ToString::to_string).collect::<Vec<_>>());
    for (words, command) in [
        (&["read", "Hello there"][..], json!({ "do": "read", "text": "Hello there" })),
        // A text stays a text, whatever it looks like.
        (&["read", "2.5"], json!({ "do": "read", "text": "2.5" })),
        (&["read", "true=false"], json!({ "do": "read", "text": "true=false" })),
        (&["read", "text=-"], json!({ "do": "read", "text": "-" })),
        (&["set", "speed=1.5", "begin=page"], json!({ "do": "set", "speed": 1.5, "begin": "page" })),
        (&["set", "speed", "1.5"], json!({ "do": "set", "name": "speed", "value": 1.5 })),
        (&["read-point", "10", "20.5", "page"], json!({ "do": "read-point", "x": 10, "y": 20.5, "size": "page" })),
        (&["key"], json!({ "do": "key" })),
        (&["key", "tap", "pid=7"], json!({ "do": "key", "what": "tap", "pid": 7 })),
        (&["say-as", "GIF", "jif"], json!({ "do": "say-as", "word": "GIF", "say": "jif" })),
        (&["screenshot", "a.png", "look=dark"], json!({ "do": "screenshot", "path": "a.png", "look": "dark" })),
        (&["--help"], json!({ "do": "help" })),
        (&["-h"], json!({ "do": "help" })),
    ] {
        assert_eq!(typed(words), Ok(command), "{words:?}");
    }
    for (words, problem) in [
        (&[][..], "which command? try help"),
        (&["sing"], "there is no command called sing; try help"),
        (&["--sing"], "there is no command called --sing; try help"),
        (&["read", "one", "two"], "read takes only text"),
        (&["stop", "now"], "stop takes only "),
    ] {
        assert_eq!(typed(words), Err(problem.into()), "{words:?}");
    }
}

#[test]
fn every_command_in_the_list_is_there_and_no_other_is() {
    on_a_mac(|| {
        open();
        let all = help()["commands"].as_array().unwrap().clone();
        for command in all.iter().map(|c| c["do"].as_str().unwrap()).filter(|name| *name != "quit") {
            let answer = ask(json!({ "do": command, "for": status() }));
            let problem = answer["error"].as_str().unwrap_or_default();
            assert!(answer["ok"].is_boolean() && !problem.contains("no command"), "{command}: {answer}");
        }
        assert_eq!(run("help"), help());
        assert_eq!(run("sing")["error"], "there is no command called sing; try help");
        for request in [json!({}), json!([]), json!("stop"), json!({ "do": 5 })] {
            assert_eq!(ask(request.clone()), json!({ "ok": false, "error": "a command needs a \"do\"" }), "{request}");
        }
        assert_eq!(run("quit")["ok"], true);
        until_ended();
    });
}

/// Tests and pictures use one while the user works.
#[test]
fn a_hidden_copy_leaves_the_user_alone() {
    on_a_mac(|| {
        mac(|m| m.env.insert("INFOTRANSFER_UNSEEN", "1".into()));
        open();
        let app = show_editor(LONG, "One two");
        point_at(&app, "river");
        for command in ["read-selection", "read-point", "key"] {
            let answer = ask(json!({ "do": command, "x": 100, "y": 50 }));
            assert_eq!(answer["error"], "a hidden copy only reads from an app that is named with pid", "{command}");
        }
        // What the user types is none of its business.
        tap();
        assert_silent(1.0);
        assert_eq!(status(), "idle");
        // The app is named, and has nothing selected: the pointer is the user's.
        let app = show_editor(LONG, "");
        ask(json!({ "do": "key", "pid": app.id }));
        until("it says so", || !state()["notice"].is_null());
        assert_eq!((status(), mac(|m| m.sight.asked.len())), ("idle".into(), 0));
    });
}
