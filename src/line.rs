//! The control line: a socket in the app's own folder that only this user can open.

use crate::command::{folder, help, parse};
use crate::reader::TOO_LONG;
use serde_json::{Value, json};
use std::fs::{self, File, Permissions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

const NAME: &str = "control.sock";

/// Longer requests are not read to the end. A text may be shorter still.
const LONGEST: u64 = 16_000_000;

fn ask(folder: &Path, request: &Value, patience: Option<Duration>) -> io::Result<Value> {
    ask_through(UnixStream::connect(folder.join(NAME))?, request, patience)
}

fn ask_through(mut stream: UnixStream, request: &Value, patience: Option<Duration>) -> io::Result<Value> {
    stream.set_read_timeout(patience)?;
    writeln!(stream, "{request}")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    serde_json::from_str(&answer).map_err(io::Error::other)
}

/// Opens the socket, unless another copy of the app runs. That one opens its
/// settings instead. macOS frees the lock file when a copy ends, however it ends.
pub fn open(folder: &Path) -> io::Result<UnixListener> {
    fs::create_dir_all(folder)?;
    fs::set_permissions(folder, Permissions::from_mode(0o700))?;
    let lock = File::create(folder.join("running.lock"))?;
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        match lock.try_lock() {
            Ok(()) => return listener(folder, lock),
            Err(TryLockError::Error(problem)) => return Err(problem),
            Err(TryLockError::WouldBlock) => {}
        }
        // A copy that is just starting or closing does not answer yet or any more.
        if ask(folder, &json!({ "do": "show", "window": "settings" }), Some(Duration::from_secs(5))).is_ok_and(|answer| answer["ok"] == true) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(io::ErrorKind::AddrInUse.into())
}

fn listener(folder: &Path, lock: File) -> io::Result<UnixListener> {
    // Kept until the app ends.
    std::mem::forget(lock);
    let path = folder.join(NAME);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Answers one line of JSON per connection for as long as the app runs.
pub fn listen(listener: UnixListener, run: fn(&Value) -> Value) {
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let mut line = String::new();
            let read = BufReader::new((&stream).take(LONGEST)).read_line(&mut line);
            let answer = match read.map(|_| serde_json::from_str::<Value>(&line)) {
                Ok(Ok(request)) => run(&request),
                _ => json!({ "ok": false, "error": "send one line of JSON" }),
            };
            let _ = writeln!(&stream, "{answer}");
        });
    }
}

/// The command line: sends one command to the running app and prints the answer.
pub fn command_line(words: &[String]) -> i32 {
    let answer = parse(words).and_then(|mut request| {
        if request["text"] == "-" {
            let mut text = Vec::new();
            // What is cut off here is far beyond the length that can be read.
            io::stdin().take(TOO_LONG as u64 + 4).read_to_end(&mut text).map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&text);
            request["text"] = json!(text);
        }
        // The app has another current folder.
        if let Some(path) = request["path"].as_str() {
            request["path"] = json!(std::path::absolute(path).map_err(|e| e.to_string())?);
        }
        match UnixStream::connect(folder().join(NAME)) {
            Err(_) if request["do"] == "help" => Ok(help()),
            Err(_) => Err("InfoTransfer is not open".into()),
            Ok(stream) => ask_through(stream, &request, None).map_err(|_| "InfoTransfer closed before it answered".into()),
        }
    });
    let answer = answer.unwrap_or_else(|problem| json!({ "ok": false, "error": problem }));
    let _ = writeln!(io::stdout(), "{answer:#}");
    i32::from(answer["ok"] != true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn of_copies_that_are_opened_at_once_only_one_runs() {
        for round in 0..20 {
            let folder = std::env::temp_dir().join(format!("infotransfer-line-{round}-{}", std::process::id()));
            let together = Barrier::new(4);
            let open = || {
                together.wait();
                let line = open(&folder)?;
                std::thread::spawn(move || listen(line, |_| json!({ "ok": true })));
                io::Result::Ok(())
            };
            let running = std::thread::scope(|all| {
                let copies = [(); 4].map(|()| all.spawn(open));
                copies.into_iter().map(|copy| copy.join().unwrap()).filter(Result::is_ok).count()
            });
            assert_eq!(running, 1);
            assert!(ask(&folder, &json!({ "do": "state" }), None).is_ok(), "the one that runs is the one that answers");
            fs::remove_dir_all(&folder).unwrap();
        }
    }
}
