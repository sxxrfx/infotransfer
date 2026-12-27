//! Reads text from the picture on the screen. A small helper program does the
//! work, so that the large system libraries it needs are never in this one.

use crate::eyes::{Found, NO_PICTURE, NO_SCREEN_PERMISSION, Still};
use crate::mac::{self, Point, Rect};
use crate::world::process::{Command, Stdio};
use crate::world::thread;
use std::io::BufReader;

fn helper() -> Command {
    let mut helper = Command::new(crate::inside("MacOS/Sight"));
    helper.stdin(Stdio::null()).stderr(Stdio::null());
    helper
}

/// Lets macOS get ready for the first picture. Until then text is read the quick way, which sees less.
pub fn prepare() {
    thread::spawn(|| helper().stdout(Stdio::null()).status());
}

/// All text in a part of the screen, or in the one window that is there.
/// `hidden` is the program whose windows are left out.
fn read(area: Rect, window: Option<i64>, app: i32, hidden: i32) -> Result<Option<Found>, &'static str> {
    if !mac::may_see_screen() {
        return Err(NO_SCREEN_PERMISSION);
    }
    let numbers = [area.x, area.y, area.width, area.height].map(|v| v.round() as i64);
    let words = numbers.into_iter().chain([hidden.into()]).chain(window).map(|n| n.to_string());
    let mut look = helper().args(words).stdout(Stdio::piped()).spawn().map_err(|_| NO_PICTURE)?;
    // It says nothing when macOS gives no picture, or takes too long over it.
    let seen = look.stdout.take().and_then(|said| serde_json::from_reader(BufReader::new(said)).ok());
    // After its answer it may still get macOS ready for the next picture.
    thread::spawn(move || look.wait());
    let seen: Vec<Still> = seen.ok_or(NO_PICTURE)?;
    Ok(Found::still(seen, app))
}

/// All text in a box, which lies over some app: its words light up as long as that app is what the user sees there.
pub fn boxed(area: Rect, hidden: i32) -> Result<Option<Found>, &'static str> {
    let below = mac::windows().into_iter().find(|w| w.frame.holds(area.middle()) && w.app != hidden);
    read(area, None, below.map_or(0, |window| window.app), hidden)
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
