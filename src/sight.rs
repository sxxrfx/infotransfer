//! Reads text from the picture on the screen. A small helper program does the
//! work, so that the large system libraries it needs are never in this one.

use crate::eyes::{Found, NO_SCREEN_PERMISSION, Still};
use crate::mac::{self, Point, Rect};
use std::process::{Command, Stdio};

fn helper() -> Command {
    let mut helper = Command::new(crate::inside("MacOS/Sight"));
    helper.stdin(Stdio::null()).stderr(Stdio::null());
    helper
}

/// Lets macOS get ready for the first picture, which otherwise takes it five seconds.
pub fn prepare() {
    std::thread::spawn(|| helper().stdout(Stdio::null()).status());
}

/// All text in a part of the screen, or in the one window that is there.
/// `hidden` is the program whose windows are left out.
pub fn read(area: Rect, window: Option<i64>, app: i32, hidden: i32) -> Result<Option<Found>, &'static str> {
    if !mac::may_see_screen() {
        return Err(NO_SCREEN_PERMISSION);
    }
    let numbers = [area.x, area.y, area.width, area.height].map(|v| v.round() as i64);
    let words = numbers.into_iter().chain([hidden.into()]).chain(window).map(|n| n.to_string());
    let answer = helper().args(words).output().map(|o| o.stdout).unwrap_or_default();
    let seen: Vec<Still> = serde_json::from_slice(&answer).unwrap_or_default();
    Ok(Found::still(seen, app))
}

/// The text of the window at a place, from the paragraph at that place on.
pub fn page(place: Point, only: Option<i32>, exactly: bool, hidden: i32) -> Result<Option<Found>, &'static str> {
    let at = |w: &mac::Window| w.frame.holds(place) && w.app != hidden && only.is_none_or(|app| app == w.app);
    let Some(window) = mac::windows().into_iter().find(at) else { return Ok(None) };
    let Some(mut found) = read(window.frame, Some(window.number), window.app, hidden)? else { return Ok(None) };
    let Some(block) = found.block_at(place, 8.0) else { return Ok(None) };
    found.at = Some(if exactly { found.letter(place, block) } else { found.blocks[block].letters.start });
    Ok(Some(found))
}
