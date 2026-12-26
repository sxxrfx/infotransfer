//! Pretend programs: what the core starts, and how it talks to them.

use super::fibers::{self, Shared, key, shared, wait, wake};
use super::{APP, Mac, mac};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;

pub use std::process::{ExitStatus, Output, Stdio};

/// As many bytes as macOS keeps in a pipe that nobody reads.
const ROOM: usize = 65_536;

struct Bytes {
    waiting: VecDeque<u8>,
    is_open: bool,
    is_read: bool,
}
pub struct ChildStdin(Shared<Bytes>);
pub struct ChildStdout(Shared<Bytes>);

fn pipe() -> (ChildStdin, ChildStdout) {
    let bytes = shared(Bytes { waiting: VecDeque::new(), is_open: true, is_read: true });
    (ChildStdin(bytes.clone()), ChildStdout(bytes))
}

impl Write for ChildStdin {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = wait(key(&*self.0), None, || {
            let mut pipe = self.0.0.borrow_mut();
            if !pipe.is_read {
                return Some(Err(ErrorKind::BrokenPipe.into()));
            }
            let count = bytes.len().min(ROOM - pipe.waiting.len());
            pipe.waiting.extend(&bytes[..count]);
            (count > 0).then_some(Ok(count))
        });
        wake(key(&*self.0));
        written.unwrap_or(Err(ErrorKind::BrokenPipe.into()))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Drop for ChildStdin {
    fn drop(&mut self) {
        self.0.0.borrow_mut().is_open = false;
        wake(key(&*self.0));
    }
}
impl Read for ChildStdout {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = wait(key(&*self.0), None, || {
            let mut pipe = self.0.0.borrow_mut();
            let count = out.len().min(pipe.waiting.len());
            out.iter_mut().zip(pipe.waiting.drain(..count)).for_each(|(to, from)| *to = from);
            (count > 0 || !pipe.is_open).then_some(count)
        });
        wake(key(&*self.0));
        Ok(count.unwrap_or(0))
    }
}
impl Drop for ChildStdout {
    fn drop(&mut self) {
        self.0.0.borrow_mut().is_read = false;
        wake(key(&*self.0));
    }
}

/// A program that runs.
pub struct Run {
    pub id: i32,
    pub args: Vec<String>,
    pub input: ChildStdout,
    pub out: ChildStdin,
}

pub struct Command {
    program: PathBuf,
    args: Vec<String>,
}

impl Command {
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        Command { program: program.as_ref().into(), args: vec![] }
    }
    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.args.push(arg.as_ref().to_string_lossy().into());
        self
    }
    pub fn args(&mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> &mut Self {
        args.into_iter().for_each(|arg| _ = self.arg(arg));
        self
    }
    pub fn env(&mut self, _: &str, _: &str) -> &mut Self {
        self
    }
    pub fn stdin(&mut self, _: Stdio) -> &mut Self {
        self
    }
    pub fn stdout(&mut self, _: Stdio) -> &mut Self {
        self
    }
    pub fn stderr(&mut self, _: Stdio) -> &mut Self {
        self
    }

    pub fn spawn(&mut self) -> io::Result<Child> {
        /// Says that a program has ended, however it did.
        struct End(i32, i32);
        impl Drop for End {
            fn drop(&mut self) {
                mac(|m| m.ended.insert(self.0, self.1));
                wake(self.0 as usize);
            }
        }
        fibers::sleep(1_000_000 + fibers::below(2_000_000));
        let id = mac(Mac::number);
        let ((stdin, input), (out, stdout)) = (pipe(), pipe());
        let run = Run { id, args: self.args.clone(), input, out };
        let work = super::behaviour(&self.program, &self.args).ok_or(ErrorKind::NotFound)?;
        mac(|m| m.started.push((id, self.program.file_name().unwrap().to_string_lossy().into())));
        fibers::spawn(id, move || {
            let mut end = End(id, 9);
            end.1 = work(run);
        });
        Ok(Child { id, stdin: Some(stdin), stdout: Some(stdout) })
    }
    pub fn status(&mut self) -> io::Result<ExitStatus> {
        let mut child = self.spawn()?;
        (child.stdin, child.stdout) = (None, None);
        child.wait()
    }
    pub fn output(&mut self) -> io::Result<Output> {
        let (mut child, mut stdout) = (self.spawn()?, vec![]);
        child.stdin = None;
        child.stdout.take().unwrap().read_to_end(&mut stdout)?;
        Ok(Output { status: child.wait()?, stdout, stderr: vec![] })
    }
}

pub struct Child {
    id: i32,
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
}

impl Child {
    pub fn id(&self) -> u32 {
        self.id as u32
    }
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        fibers::pass();
        Ok(mac(|m| m.ended.get(&self.id).map(|code| ExitStatus::from_raw(code << 8))))
    }
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        wait(self.id as usize, None, || self.try_wait().ok().flatten()).ok_or(ErrorKind::Interrupted.into())
    }
    pub fn kill(&mut self) -> io::Result<()> {
        fibers::end(self.id);
        Ok(())
    }
}

pub fn id() -> u32 {
    APP as u32
}

pub fn exit(code: i32) -> ! {
    mac(|m| {
        m.sound.played_at_exit = m.sound.is_playing;
        m.exited = Some(code);
    });
    fibers::leave()
}
