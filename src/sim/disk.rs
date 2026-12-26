//! A pretend disk that remembers what a power cut can still take away.

use super::fibers;
use super::mac;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
struct Content {
    bytes: Vec<u8>,
    is_safe: bool,
}

/// `None` is a folder.
type Names = BTreeMap<PathBuf, Option<Rc<RefCell<Content>>>>;

#[derive(Default)]
pub struct Disk {
    names: Names,
    /// The names as they were at every moment since the last one that is safe.
    before: Vec<Names>,
    /// Nobody may open these.
    pub shut: BTreeSet<PathBuf>,
    /// New files cannot be made any more.
    pub is_full: bool,
    /// How long it takes to write anything, in nanoseconds.
    pub slow: u64,
    /// The power goes after so many more steps.
    pub steps: Option<usize>,
}

impl Disk {
    fn renamed(&mut self, change: impl FnOnce(&mut Names)) {
        self.before.push(self.names.clone());
        change(&mut self.names);
    }

    /// What is there after a power cut: names from some moment, and only parts of what was not safe.
    pub fn cut_power(&mut self) {
        self.before.push(self.names.clone());
        let at = fibers::below(self.before.len() as u64) as usize;
        self.names = self.before.swap_remove(at);
        self.before.clear();
        self.steps = None;
        for content in self.names.values().flatten() {
            let mut content = content.borrow_mut();
            if !content.is_safe {
                let left = fibers::below(content.bytes.len() as u64 + 1) as usize;
                content.bytes.truncate(left);
            }
        }
    }
}

/// One step on the disk, which takes a moment.
fn step<T>(path: &Path, writes: bool, work: impl FnOnce(&mut Disk) -> io::Result<T>) -> io::Result<T> {
    fibers::sleep(if writes { 200_000 + mac(|m| m.disk.slow) } else { 50_000 });
    let is_cut = mac(|m| {
        let left = m.disk.steps.as_mut();
        left.is_some_and(|left| {
            *left = left.saturating_sub(1);
            *left == 0
        })
    });
    if is_cut {
        fibers::leave();
    }
    mac(|m| {
        if m.disk.shut.contains(path) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        if writes && m.disk.is_full {
            return Err(ErrorKind::StorageFull.into());
        }
        work(&mut m.disk)
    })
}

fn content(disk: &Disk, path: &Path) -> io::Result<Rc<RefCell<Content>>> {
    match disk.names.get(path) {
        None => Err(ErrorKind::NotFound.into()),
        Some(None) => Err(ErrorKind::IsADirectory.into()),
        Some(Some(content)) => Ok(content.clone()),
    }
}

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    step(path.as_ref(), false, |disk| Ok(content(disk, path.as_ref())?.borrow().bytes.clone()))
}

pub fn exists(path: impl AsRef<Path>) -> io::Result<bool> {
    mac(|m| Ok(m.disk.names.contains_key(path.as_ref())))
}

/// Safe at once; for what was there before the test began.
pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let path = path.as_ref();
    let content = Content { bytes: bytes.as_ref().to_vec(), is_safe: true };
    create_dir_all(path.parent().unwrap())?;
    mac(|m| m.disk.names.insert(path.into(), Some(Rc::new(RefCell::new(content)))));
    Ok(())
}

pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<u64> {
    let bytes = read(from)?;
    File::create(to.as_ref())?.write_all(&bytes)?;
    Ok(bytes.len() as u64)
}

pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    mac(|m| path.as_ref().ancestors().for_each(|folder| _ = m.disk.names.entry(folder.into()).or_default()));
    Ok(())
}

pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    fibers::sleep(100_000);
    mac(|m| {
        content(&m.disk, from)?;
        m.disk.renamed(|names| {
            let moved = names.remove(from).unwrap();
            names.insert(to.into(), moved);
        });
        if m.disk.shut.remove(from) {
            m.disk.shut.insert(to.into());
        }
        Ok(())
    })
}

pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    step(path.as_ref(), true, |disk| {
        content(disk, path.as_ref())?;
        disk.renamed(|names| _ = names.remove(path.as_ref()));
        Ok(())
    })
}

pub struct File {
    path: PathBuf,
    /// A folder has none.
    content: Option<Rc<RefCell<Content>>>,
}

impl File {
    pub fn create(path: impl AsRef<Path>) -> io::Result<File> {
        let path = path.as_ref();
        step(path, true, |disk| {
            if !matches!(disk.names.get(path.parent().unwrap()), Some(None)) {
                return Err(ErrorKind::NotFound.into());
            }
            if matches!(disk.names.get(path), Some(None)) {
                return Err(ErrorKind::IsADirectory.into());
            }
            let new = Rc::new(RefCell::new(Content::default()));
            disk.renamed(|names| _ = names.insert(path.into(), Some(new.clone())));
            Ok(File { path: path.into(), content: Some(new) })
        })
    }

    pub fn open(path: impl AsRef<Path>) -> io::Result<File> {
        let path = path.as_ref();
        step(path, false, |disk| {
            let content = disk.names.get(path).ok_or(ErrorKind::NotFound)?.clone();
            Ok(File { path: path.into(), content })
        })
    }

    pub fn sync_all(&self) -> io::Result<()> {
        fibers::sleep(fibers::below(20_000_000));
        step(&self.path, false, |disk| {
            match &self.content {
                Some(content) => content.borrow_mut().is_safe = true,
                None => disk.before.clear(),
            }
            Ok(())
        })
    }
}

impl Write for File {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        step(&self.path, true, |_| {
            let mut content = self.content.as_ref().ok_or(ErrorKind::IsADirectory)?.borrow_mut();
            content.bytes.extend(bytes);
            content.is_safe = false;
            Ok(bytes.len())
        })
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
