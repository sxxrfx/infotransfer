//! The control line: a socket in the app's own folder that only this user can open.

use crate::command::{folder, help, parse};
use serde_json::{Value, json};
use std::fs::{self, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

const NAME: &str = "control.sock";

fn ask(folder: &Path, request: &Value) -> io::Result<Value> {
    let mut stream = UnixStream::connect(folder.join(NAME))?;
    writeln!(stream, "{request}")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    serde_json::from_str(&answer).map_err(io::Error::other)
}

/// Opens the socket, unless another copy of the app already answers there.
pub fn open(folder: &Path) -> io::Result<UnixListener> {
    if ask(folder, &json!({ "do": "show", "window": "settings" })).is_ok() {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    fs::create_dir_all(folder)?;
    fs::set_permissions(folder, Permissions::from_mode(0o700))?;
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
            let read = BufReader::new((&stream).take(4_000_000)).read_line(&mut line);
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
            let mut text = String::new();
            io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
            request["text"] = json!(text);
        }
        // The app has another current folder.
        if let Some(path) = request["path"].as_str() {
            request["path"] = json!(std::path::absolute(path).map_err(|e| e.to_string())?);
        }
        match ask(&folder(), &request) {
            Err(_) if request["do"] == "help" => Ok(help()),
            answer => answer.map_err(|_| "InfoTransfer is not open".to_string()),
        }
    });
    let answer = answer.unwrap_or_else(|problem| json!({ "ok": false, "error": problem }));
    let _ = writeln!(io::stdout(), "{answer:#}");
    i32::from(answer["ok"] != true)
}
