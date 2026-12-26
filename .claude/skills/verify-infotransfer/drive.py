#!/usr/bin/env python3
"""Drives the built InfoTransfer the way a user does, hidden and silent, and keeps what it saw.

  drive.py doctor                 is there an app worth driving?
  drive.py prove [feature]...     drives every feature in features/, or the ones named
  drive.py start [settings]       one step at a time: opens a copy, with settings such as '{"key": "fn"}'
  drive.py page <kind> [...]        opens a made-up page and prints its process number (see tests/page.swift)
  drive.py it <command> [...]       one command of the app
  drive.py controls               what cua-driver sees in its windows
  drive.py click <control>        presses a control, by the start of its name
  drive.py stop                   ends the copy and its pages

Everything is kept in target/proof/<feature>: log.txt has every step with its answer, and the pictures lie beside it.
"""

import ctypes, fcntl, json, os, plistlib, re, shutil, signal, socket, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
APP = REPO / "target/InfoTransfer 2.app"
CORE = APP / "Contents/MacOS/InfoTransfer"
PROOF = REPO / "target/proof"
PAGE = PROOF / "page"
FIRST = "The first warm week of spring brings the cherry trees into flower, all at once."
SECOND = "The petals last about ten days. A single night of rain can bring them down, which is part of why everyone goes to look."
# The command in PATH can be a wrapper that takes 0.35 s each time, and the program itself takes 0.01.
CUA = shutil.which("/Applications/CuaDriver.app/Contents/MacOS/cua-driver") or "cua-driver"


class Failed(Exception):
    pass


class Copy:
    """One running copy with a folder of its own. The path of a socket has at most 103 letters, so it is a relative one."""

    def __init__(self, name, settings={"welcomed": True}, fresh=True, **more):
        self.folder = PROOF / name
        self.home = self.folder / "home"
        self.proven, self.pages, self.core, self.driving = [], [], None, False
        self.env = {**os.environ, "INFOTRANSFER_HOME": "home", "INFOTRANSFER_UNSEEN": "1", "INFOTRANSFER_SILENT": "1", **more}
        if fresh:
            shutil.rmtree(self.folder, ignore_errors=True)
            self.home.mkdir(parents=True)
            if settings is not None:
                (self.home / "settings.json").write_text(json.dumps(settings))

    def log(self, line):
        with open(self.folder / "log.txt", "a") as file:
            file.write(line + "\n")

    def open(self, core=CORE):
        self.core = subprocess.Popen([core], cwd=self.folder, env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.log(f"$ open the app, process {self.core.pid}")
        self.until("it answers", lambda s: s["ok"])
        return self

    def it(self, *words, ok=True, stdin=None, quiet=False):
        """One command, the way a terminal gives it. `ok` is what is expected; None expects nothing."""
        words = [str(word) for word in words]
        done = subprocess.run([CORE, *words], cwd=self.folder, env=self.env, capture_output=True, text=True, input=stdin)
        answer = json.loads(done.stdout)
        if not quiet:
            shown = {k: answer[k] for k in ("ok", "status", "text", "word", "size", "notice") if k in answer} if words[0] in ("state", "wait") else answer
            self.log(f"$ it {' '.join(w if len(w) < 200 else w[:60] + '...' for w in words)}\n{json.dumps(shown, ensure_ascii=False)[:1500]}")
        if ok is not None and answer["ok"] is not ok:
            raise Failed(f"it {' '.join(words)[:80]}: {answer}")
        return answer

    def tap(self, pid):
        """A finger stays on a key for about 90 ms."""
        self.it("key", "down", f"pid={pid}")
        time.sleep(0.09)
        self.it("key", "up")

    def state(self):
        """What `it state` prints, without starting a program each time. On a busy Mac that takes longer than a word."""
        with tempfile.TemporaryDirectory() as short, socket.socket(socket.AF_UNIX) as line:
            home = Path(short) / "home"
            home.symlink_to(self.home)
            try:
                line.connect(str(home / "control.sock"))
                line.sendall(b'{"do":"state"}\n')
                return json.loads(line.makefile().read())
            except (OSError, ValueError):
                return self.it("state", ok=None, quiet=True)

    def until(self, what, is_so, seconds=8):
        start = time.monotonic()
        while True:
            state = self.state()
            if state["ok"] and is_so(state):
                self.log(f"= {what}: " + json.dumps({k: state.get(k) for k in ("status", "text", "word", "size", "notice", "window", "bar", "bar_text", "marked", "menu_bar")}, ensure_ascii=False)[:900])
                return state
            if time.monotonic() - start > seconds:
                raise Failed(f"waited {seconds} s until {what}: {json.dumps(state, ensure_ascii=False)[:1200]}")
            time.sleep(0.02)

    def proves(self, feature, is_so, what):
        self.log(f"{'PROVEN' if is_so else 'BROKEN'} {feature}: {what}")
        if not is_so:
            raise Failed(f"{feature}: {what}")
        self.proven.append((feature, what))

    def picture(self, name, window=None, look="light"):
        self.it("screenshot", f"path={self.folder / name}.png", *([f"window={window}"] if window else []), f"look={look}")

    def page(self, *what):
        page = subprocess.Popen([PAGE, *map(str, what)], stdout=subprocess.PIPE, text=True)
        self.pages.append(page)
        page.stdout.readline()
        self.log(f"$ page {' '.join(map(str, what))}, process {page.pid}")
        return page.pid

    def cua(self, tool, **what):
        """The user's own cua-driver, started by the app as its child."""
        if not self.driving:
            self.it("drive", "on")
            self.driving = True
        # What was read in one session can only be pressed in the same one.
        what = json.dumps({"session": "verify", **what})
        for _ in range(60):
            done = subprocess.run([CUA, "call", tool, what, "--socket", "home/drive.sock"], cwd=self.folder, capture_output=True, text=True)
            if done.stdout.strip().startswith("{"):
                answer = json.loads(done.stdout)
                if "refusal" in answer:
                    raise Failed(f"cua-driver {tool}: {answer['refusal']}")
                return answer
            if self.core.poll() is not None:
                break
            time.sleep(0.1)
        raise Failed(f"cua-driver {tool}: {done.stdout[:300]}{done.stderr[:300]}")

    def windows(self, pid=None):
        """The controls of one window after the other. Only those read last can be pressed."""
        pid = pid or self.state()["window_pid"]
        for window in self.cua("list_windows", pid=pid)["windows"]:
            seen = self.cua("get_window_state", pid=pid, window_id=window["window_id"], include_screenshot=False, tree_format="elements")
            yield [{**e, "at": {"pid": pid, "window_id": window["window_id"], "element_token": e["element_token"]}} for e in seen.get("elements", []) if e.get("label")]

    def controls(self, pid=None):
        return [control for window in self.windows(pid) for control in window]

    def find(self, what, is_it):
        for _ in range(40):
            for window in self.windows():
                for control in window:
                    if is_it(control):
                        return control
            time.sleep(0.05)
        raise Failed(f"there is no {what}: {[c['label'] for c in self.controls()]}")

    def click(self, name):
        """Presses a control through macOS accessibility, as VoiceOver would. No pointer moves."""
        look = lambda: self.find(f"control called {name}", lambda c: c["label"].startswith(name) and "AXPress" in c.get("actions", []))
        control = look()
        for _ in range(5):
            try:
                done = self.cua("click", **control["at"])
            except Failed as refusal:
                if "stale_element_token" not in str(refusal):
                    raise
                done = {"effect": "refused", "why": str(refusal)}
            self.log(f"$ cua-driver click \"{control['label']}\"\n{json.dumps(done)[:300]}")
            if done.get("effect") != "refused":
                return
            # The bar moves along with the words, and cua-driver refuses what has moved since it looked. Sometimes it says
            # so after the press. Then the control may be gone, and the next check tells whether the press worked.
            try:
                control = look()
            except Failed:
                return

    def display(self):
        """A screen of its own, so that nothing on the user's is looked at. Gives the place of its corner."""
        self.log("$ cua-driver agent_display create")
        made = self.cua("agent_display", action="create", width=1280, height=800)
        time.sleep(1)
        return int(made["x"]), int(made["y"])

    def close(self):
        for page in self.pages:
            page.kill()
            page.wait()
        if self.core and self.core.poll() is None:
            self.it("quit", ok=None)
            try:
                self.core.wait(3)
            except subprocess.TimeoutExpired:
                self.core.kill()
        self.pages = []


def running(pid):
    return subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()[:1] not in ("", "Z")


def processor_ms(pid):
    """What `ps` rounds to hundredths of a second."""
    library, usage, base = ctypes.CDLL("/usr/lib/libproc.dylib"), (ctypes.c_uint64 * 12)(), (ctypes.c_uint32 * 2)()
    ctypes.CDLL(None).mach_timebase_info(base)
    if library.proc_pid_rusage(pid, 0, usage):
        raise Failed(f"process {pid} is gone")
    # After the 16 bytes of the program's own number come its time and that of the system for it.
    return (usage[2] + usage[3]) * base[0] / base[1] / 1e6


def processor_each_second(copy, seconds):
    """Not always nothing: macOS tells every program with a sound output when another one starts or stops its sound."""
    used = [processor_ms(copy.core.pid)]
    for _ in range(seconds):
        time.sleep(1)
        used.append(processor_ms(copy.core.pid))
    return [round(b - a, 2) for a, b in zip(used, used[1:])]


class Tap(ctypes.Structure):
    """What macOS tells about one program that hears keys, as in CGEventTypes.h."""

    _fields_ = [(name, ctypes.c_uint32) for name in ("number", "place", "listens")] + [("events", ctypes.c_uint64), ("owner", ctypes.c_int32), ("app", ctypes.c_int32), ("on", ctypes.c_bool), ("delays", ctypes.c_float * 3)]


def heard_keys(pid):
    """The kinds of events that macOS passes to a program now."""
    count, taps = ctypes.c_uint32(), (Tap * 256)()
    ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics").CGGetEventTapList(256, taps, ctypes.byref(count))
    names = {10: "keys", 1: "clicks", 12: "reading key"}
    return [name for tap in taps[: count.value] if tap.owner == pid and tap.on for kind, name in names.items() if tap.events >> kind & 1]


def where(copy, pid):
    """The corner of a page's window."""
    box = copy.cua("list_windows", pid=pid)["windows"][0]["bounds"]
    return box["x"], box["y"]


# One function for each file in features/. What it proves has the names given there.


def read_a_selection(copy):
    copy.open()
    soon = []
    for kind, focus in (("text", "yes"), ("web", "yes"), ("web", "no")):
        page = copy.page(kind, "select=1", f"focus={focus}")
        # The first tap also opens the voice, and the other app gets ready to be asked.
        copy.tap(page)
        copy.until("it reads", lambda s: s["status"] == "reading")
        copy.it("stop")
        time.sleep(0.5)
        copy.tap(page)
        state = copy.until("it reads", lambda s: s["status"] == "reading" and s["first_sound_ms"])
        copy.proves(f"selection-{kind}", state["text"] == FIRST, f"one tap reads the selected paragraph: {state['text']}")
        soon.append(f"{state['first_sound_ms']} ms ({state['first_sound_own_ms']} ms ours) in {kind}{', which does not say where its focus is' if focus == 'no' else ''}")
        copy.proves("selection-soon", state["first_sound_ms"] < 40, f"from the key coming up to the first sound: {'; '.join(soon)}")
        copy.it("stop")
    page = copy.page("text")
    said = copy.it("read-selection", f"pid={page}", ok=False)["error"]
    copy.proves("selection-none", copy.state()["notice"] == said, f"with nothing selected it says: {said}")
    copy.it("set", "key=fn")
    copy.it("key", "tap", f"pid={copy.page('text', 'select=2')}")
    copy.proves("selection-fn", copy.until("Fn reads", lambda s: s["status"] == "reading")["text"] == SECOND, "after the change of key a tap of Fn reads")


def point_at_a_paragraph(copy):
    copy.open()
    x, y = copy.display()
    for kind, down in (("text", 92), ("web", 140)):
        # A web page answers what is at a place only where it can be seen.
        page = copy.page(kind, *([f"at={x + 80},{y + 80}"] if kind == "web" else []))
        left, top = where(copy, page) if kind == "text" else (x + 80, y + 80)
        for _ in range(20):
            # A web page has no text yet when it has only just been opened.
            answer = copy.it("read-point", left + 200, top + down, "paragraph", f"pid={page}", ok=None)
            if answer["ok"]:
                break
            time.sleep(0.5)
        text = answer.get("text")
        copy.proves(f"point-{kind}", text == FIRST, f"the paragraph at a place in a {kind} page: {text}")
        copy.it("read-point", left + 200, top + down, "page", f"pid={page}")
        # The paragraph starts at once; the rest joins it as soon as it is known.
        copy.until("the whole page is read", lambda s: FIRST in s["text"] and "Older trees" in s["text"])
        copy.pages.pop().kill()
    copy.it("stop")
    page = copy.page("picture", f"at={x + 80},{y + 80}")
    text = copy.it("read-point", x + 280, y + 80 + 132, "paragraph", f"pid={page}")["text"]
    copy.proves("point-picture", text == FIRST, f"a paragraph that only a picture has: {text}")


def words_light_up(copy):
    copy.open()
    # At 1.5 times the speed "at" lasts 60 ms, and a busy Mac can take longer to say which word it is.
    copy.it("set", "speed=0.75")
    page = copy.page("web", "select=1")
    copy.it("key", "tap", f"pid={page}")
    copy.until("it reads", lambda s: s["status"] == "reading")
    copy.until("it is over", lambda s: s["status"] == "idle", 20)
    # Now the window program is up, so the first words are not over before it answers.
    copy.it("again")
    seen, state = [], copy.until("it reads again", lambda s: s["status"] == "reading")
    while state["status"] != "idle":
        if state["word"] and (not seen or seen[-1] != state["word"]["text"]):
            seen.append(state["word"]["text"])
        state = copy.state()
    copy.log("words, one after the other: " + " | ".join(seen))
    words = FIRST.replace(",", "").replace(".", "").split()
    said = [w.strip(",.") for w in seen]
    copy.proves("marks-move", [w for w in said if w in words] == said and len(said) >= len(words) - 1 and said[-1] == "once", f"{len(said)} of {len(words)} words lit up, in their order")
    copy.it("again")
    copy.until("the words are marked", lambda s: s["marked"] and s["word"])
    copy.picture("marks", "marks")
    copy.proves("marks-show", (copy.folder / "marks.png").stat().st_size > 500, "the word and its line are marked on the page: marks.png")
    copy.until("the marks are gone", lambda s: not s["marked"], 20)
    copy.proves("marks-leave", True, "the marks are gone after the last word")


def reading_bar(copy):
    copy.open()
    # cua-driver takes seconds to start on a busy Mac, and the bar does not stay that long.
    copy.cua("list_windows", pid=copy.core.pid)
    copy.it("read", SECOND)
    state = copy.until("the bar is up", lambda s: s["bar_text"] and s["word"])
    copy.picture("bar", "bar")
    copy.picture("bar-dark", "bar", "dark")
    copy.proves("bar-caption", state["word"]["text"].strip(",.") in state["bar_text"], f"the bar shows the words being read: {state['bar_text']}")
    before = state
    os.kill(before["window_pid"], signal.SIGKILL)
    copy.log(f"$ kill -9 {before['window_pid']} (the window program)")
    after = copy.until("the bar is back", lambda s: s["window_pid"] not in (0, before["window_pid"]) and s["bar_text"] and s["word"])
    copy.proves("bar-crash", after["status"] == "reading" and after["reading"] == before["reading"] and after["word"]["from"] >= before["word"]["from"], "after a crash of the window program the voice goes on and the bar comes back")
    copy.it("stop")
    # Only a text that was found somewhere has something around it, and so other sizes.
    copy.it("key", "tap", f"pid={copy.page('text', 'select=2')}")
    copy.until("the other sizes are known", lambda s: len(s["sizes"]) > 1 and s["word"])
    copy.it("size", "word")
    copy.until("one word can be corrected", lambda s: "Say it differently" in s["bar"])
    copy.picture("bar-word", "bar")
    copy.click("Say it differently")
    state = copy.until("the settings are open on the word", lambda s: s["window"] == "settings")
    names = [c["label"] for c in copy.controls()]
    copy.proves("bar-correct", any(n.startswith("Said as") for n in names), "Say it differently opens the settings on that word")
    copy.picture("bar-correct", "settings")
    copy.it("close")
    copy.until("the bar is gone", lambda s: not s["bar"] and s["status"] == "idle")
    copy.proves("bar-leaves", True, "the bar is gone when nothing is read")


def less_and_more(copy):
    copy.open()
    copy.it("set", "speed=0.75")
    copy.cua("list_windows", pid=copy.core.pid)
    page = f"pid={copy.page('web', 'select=2')}"
    copy.it("key", "tap", page)
    whole = copy.until("the page around it is known", lambda s: len(s["sizes"]) > 2 and s["word"])
    copy.log(f"sizes on offer: {whole['sizes']}")
    copy.it("key", "down", page)
    word = copy.state()["word"]
    copy.it("key", "more")
    more = copy.until("it reads more", lambda s: len(s["text"] or "") > len(whole["text"]) and s["word"])
    copy.proves("more-goes-on", more["word"]["from"] >= word["from"] and more["reading"] == whole["reading"], f"more goes on from the same word: {word['text']}, then {more['word']['text']}")
    copy.it("key", "less")
    copy.proves("less-more-keys", copy.until("it reads less", lambda s: s["text"] == whole["text"])["text"] == whole["text"], "less goes back to the paragraph")
    copy.it("key", "up")
    copy.picture("sizes", "bar")
    copy.click("Word")
    state = copy.until("one word", lambda s: s["size"] == "word")
    copy.proves("size-in-the-bar", " " not in state["text"], f"Word in the bar reads one word: {state['text']}")
    copy.until("the word is over", lambda s: s["status"] == "idle")
    copy.it("again")
    copy.proves("read-again", copy.until("again", lambda s: s["status"] == "reading")["text"] == state["text"], "again reads the same word once more")


def speed(copy):
    copy.open()
    page = f"pid={copy.page('text', 'select=2')}"
    copy.it("key", "tap", page)
    before = copy.until("it reads", lambda s: s["word"])
    copy.it("key", "down", page)
    copy.it("key", "faster")
    after = copy.until("it is faster and goes on", lambda s: s["settings"]["speed"] > before["settings"]["speed"] and s["word"])
    copy.proves("speed-keys", abs(after["settings"]["speed"] - before["settings"]["speed"] - 0.05) < 0.001 and after["word"]["from"] >= before["word"]["from"], f"{before['settings']['speed']} became {after['settings']['speed']}, from the same word on")
    copy.it("key", "slower")
    copy.until("it is as slow as before", lambda s: s["settings"]["speed"] == before["settings"]["speed"])
    copy.it("key", "up")
    took = {}
    for speed in (0.75, 1.5):
        copy.it("set", f"speed={speed}", "silence=0")
        copy.it("read", FIRST)
        copy.until("a word", lambda s: s["word"])
        start = time.monotonic()
        copy.until("the end", lambda s: s["status"] == "idle", 20)
        took[speed] = time.monotonic() - start
    copy.proves("speed-heard", 1.6 < took[0.75] / took[1.5] < 2.4, f"the same sentence took {took[0.75]:.2f} s at 0.75 and {took[1.5]:.2f} s at 1.5")
    copy.it("show", "settings")
    copy.click("Reading speed")
    slider = copy.find("slider", lambda c: c["role"] == "AXSlider")
    copy.log(f"$ cua-driver set_value of the slider, now {slider.get('value')}, to 1.8")
    copy.cua("set_value", **slider["at"], value="1.8")
    copy.picture("speed", "settings")
    copy.proves("speed-slider", copy.until("the slider moved", lambda s: s["settings"]["speed"] > 1.5)["settings"]["speed"] > 1.5, "the slider in the settings changes it")
    copy.it("set", "speed=9", ok=None)
    copy.proves("speed-range", copy.state()["settings"]["speed"] <= 2, f"it stays between 0.75 and 2: {copy.state()['settings']['speed']}")


def pause_and_go_on(copy):
    copy.open()
    page = f"pid={copy.page('text', 'select=2')}"
    copy.it("key", "tap", page)
    copy.until("some words", lambda s: s["word"] and s["word"]["from"] > 10)
    copy.it("key", "tap", page)
    stopped = copy.until("it is paused", lambda s: s["status"] == "paused")
    copy.picture("paused", "bar")
    time.sleep(1.5)
    copy.proves("pause-tap", copy.state()["word"] == stopped["word"], f"after 1.5 s it is still at {stopped['word']['text']}")
    copy.it("key", "tap", page)
    on = copy.until("it goes on", lambda s: s["status"] == "reading" and s["word"]["from"] > stopped["word"]["from"])
    copy.proves("go-on-tap", on["reading"] == stopped["reading"], f"it goes on with {on['word']['text']}")
    copy.it("pause")
    copy.it("wait", "for=paused", "seconds=1")
    copy.it("resume")
    copy.it("wait", "for=reading", "seconds=1")
    copy.proves("pause-command", True, "pause and resume do the same from the command line")
    copy.it("pause")
    copy.until("the voice is let go", lambda s: not s["voice_in_memory"], 30)
    time.sleep(0.5)
    long, used = copy.state(), processor_each_second(copy, 5)
    copy.it("key", "tap", page)
    on = copy.until("it goes on", lambda s: s["status"] == "reading" and s["word"] and s["word"]["from"] > long["word"]["from"])
    copy.proves("pause-long", long["memory_mb"] < 12 and sorted(used)[2] < 0.5 and on["reading"] == long["reading"], f"after twenty seconds of pause it takes {long['memory_mb']} MB and {used} ms of processor time in each of five seconds, and a tap goes on with {on['word']['text']}")
    os.kill(copy.pages[0].pid, signal.SIGSTOP)
    copy.log("$ kill -STOP the page, so that it does not answer")
    copy.it("key", "tap", page)
    copy.it("wait", "for=paused", "seconds=0.3")
    copy.proves("pause-hanging-app", True, "a tap pauses within 0.3 s although the app in front hangs")


def stop(copy):
    copy.open()
    page = f"pid={copy.page('text', 'select=2')}"
    copy.proves("escape-others", copy.it("key", "escape")["taken"] is False, "while nothing is read, Escape belongs to the other apps")
    copy.it("key", "tap", page)
    copy.until("it reads", lambda s: s["word"])
    taken = copy.it("key", "escape")["taken"]
    state = copy.state()
    copy.proves("escape-stops", taken and state["status"] == "idle", "Escape stops it at once")
    time.sleep(1)
    copy.proves("escape-stays", copy.state()["status"] == "idle", "a second later it is still silent")
    copy.it("key", "down", page)
    copy.it("key", "escape")
    copy.it("key", "up")
    time.sleep(0.5)
    copy.proves("escape-before", copy.state()["status"] == "idle", "Escape while the key is held keeps it from starting")
    copy.it("read", SECOND)
    copy.it("wait", "for=reading")
    copy.it("stop")
    copy.proves("stop-command", copy.state()["status"] == "idle", "stop does the same from the command line")
    copy.close()
    # This copy takes the keys of the Mac for a moment. Without a window program there is nothing to see.
    alone = copy.folder / "alone/Contents"
    (alone / "MacOS").mkdir(parents=True)
    (alone / "Resources").symlink_to(APP / "Contents/Resources")
    shutil.copy(CORE, alone / "MacOS")
    del copy.env["INFOTRANSFER_UNSEEN"]
    copy.open(alone / "MacOS/InfoTransfer")
    before = heard_keys(copy.core.pid)
    copy.it("read", SECOND)
    copy.it("wait", "for=reading")
    during = heard_keys(copy.core.pid)
    copy.it("stop")
    time.sleep(0.2)
    after = heard_keys(copy.core.pid)
    copy.proves("escape-real", before == after == ["reading key"] and sorted(during) == ["clicks", "keys", "reading key"], f"macOS passes it {before} while waiting, {during} while reading and {after} afterwards")


def silence_between_paragraphs(copy):
    copy.open()
    # The first reading starts the window program, and on a busy Mac that takes longer than two words.
    copy.it("read", FIRST)
    copy.until("the window program is up", lambda s: s["word"] and s["bar"])
    copy.it("stop")
    pauses = {}
    for silence in (0, 1.5):
        copy.it("set", f"silence={silence}", "speed=1.5")
        for _ in range(5):
            copy.it("read", "Warm afternoons.\n\nUnfortunately cold nights.")
            looks, starts = [time.monotonic()], []
            for word in ("afternoons", "Unfortunately"):
                while (copy.state()["word"] or {"text": ""})["text"] != word:
                    time.sleep(0.01)
                    looks.append(time.monotonic())
                    if looks[-1] - looks[0] > 15:
                        raise Failed(f"{word} never came")
                looks.append(time.monotonic())
                starts.append(looks[-1])
            copy.it("stop")
            pauses[silence] = starts[1] - starts[0]
            late = max(b - a for a, b in zip(looks, looks[1:]))
            copy.log(f"= {pauses[silence]:.2f} s with {silence} s of silence; the longest time between two looks was {late:.2f} s")
            # A busy Mac can hold up the look itself. Then the time says nothing about the app.
            if late < 0.1:
                break
    more = pauses[1.5] - pauses[0]
    copy.proves("silence-length", 1.3 < more < 1.7, f"from \"afternoons\" to \"Unfortunately\" took {pauses[0]:.2f} s without silence and {pauses[1.5]:.2f} s with 1.5 s of it")
    copy.it("show", "settings")
    copy.click("Wait:")
    copy.picture("silence", "settings")
    copy.proves("silence-setting", any(c["role"] == "AXSlider" for c in copy.controls()), "its slider is under the underlined word in the settings")


def draw_a_box(copy):
    copy.open()
    x, y = copy.display()
    page = f"pid={copy.page('picture', f'at={x + 80},{y + 80}')}"
    copy.it("key", "down", page)
    copy.until("the hint is up", lambda s: s["holding"])
    time.sleep(0.4)
    copy.picture("hint", "bar")
    copy.proves("box-hint", True, "holding the key shows what else it can do: hint.png")
    copy.it("draw", x + 110, y + 180, 860, 60)
    state = copy.until("the text in the box is read", lambda s: s["status"] == "reading" and s["marked"], 20)
    copy.it("key", "up")
    copy.picture("box", "bar")
    copy.picture("box-marks", "marks")
    copy.proves("box-picture", state["text"] == FIRST, f"the letters in a picture are read and marked: {state['text']}")
    copy.it("stop")
    copy.it("key", "down", page)
    copy.until("the hint is up", lambda s: s["holding"])
    copy.it("draw", x + 100, y + 560, 200, 60)
    said = copy.until("it says that the box is empty", lambda s: s["notice"], 20)
    copy.it("key", "up")
    copy.proves("box-empty", said["status"] == "idle", f"an empty box: {said['notice']}")
    copy.it("key", "down", page)
    copy.until("the hint is up", lambda s: s["holding"])
    copy.it("draw", x + 110, y + 180, 860, 60)
    copy.until("it looks at the picture", lambda s: s["looking"])
    copy.it("key", "escape")
    copy.it("key", "up")
    time.sleep(3)
    copy.proves("box-escape", copy.state()["status"] == "idle", "Escape while it looks at the picture: three seconds later nothing has started")
    copy.it("key", "down", page)
    copy.until("the hint is up", lambda s: s["holding"])
    copy.it("draw", x + 110, y + 180, 860, 60)
    copy.it("key", "up")
    copy.it("read", SECOND)
    time.sleep(3)
    copy.proves("box-late", copy.state()["text"] == SECOND, "a picture that is ready late does not interrupt a newer reading")
    copy.proves("area-command", copy.it("read-area", x + 110, y + 180, 860, 60)["text"] == FIRST, "read-area does the same from the command line")
    # For programs with a new home folder, macOS has not prepared text recognition yet.
    new = copy.folder / "new"
    new.mkdir()
    first = Copy(f"{copy.folder.name}/first", CFFIXED_USER_HOME=str(new)).open()
    try:
        start = time.monotonic()
        text = first.it("read-area", x + 110, y + 180, 860, 60)["text"]
        took = time.monotonic() - start
    finally:
        first.close()
    copy.proves("box-unprepared", text == FIRST and took < 12, f"when macOS has nothing prepared for text recognition, the box is read after {took:.1f} s")


def passwords(copy):
    copy.open()
    copy.it("key", "tap", f"pid={copy.page('password')}")
    state = copy.until("it refuses", lambda s: s["notice"])
    copy.until("the bar says so", lambda s: s["bar_text"] or s["bar"] is not None)
    time.sleep(0.4)
    copy.picture("password", "bar")
    copy.proves("password-refused", state["notice"] == "Passwords are never read aloud." and state["status"] == "idle" and not state["text"], state["notice"])


def read_what_was_copied(copy):
    copy.open()
    copy.it("show", "settings")
    subprocess.run([PAGE, "copy", FIRST])
    copy.click("Read what I copied")
    copy.proves("copied-read", copy.until("it reads", lambda s: s["status"] == "reading")["text"] == FIRST, "the button in the settings reads what was copied")
    copy.it("stop")
    copy.it("read-clipboard")
    copy.proves("copied-command", copy.until("it reads", lambda s: s["status"] == "reading")["text"] == FIRST, "read-clipboard does the same")
    copy.it("stop")
    subprocess.run([PAGE, "copy", "hidden by a password manager", "secret"])
    copy.it("read-clipboard")
    state = copy.until("it refuses", lambda s: s["notice"])
    copy.proves("copied-secret", state["status"] == "idle" and "Passwords" in state["notice"], f"what a password manager copied: {state['notice']}")
    subprocess.run([PAGE, "copy", " "])
    copy.it("read-clipboard")
    said = copy.until("it says so", lambda s: "copied" in (s["notice"] or ""))["notice"]
    copy.proves("copied-nothing", True, f"with nothing copied: {said}")


def settings(copy):
    copy.open()
    copy.it("show", "settings")
    copy.until("the window is open", lambda s: s["window"] == "settings")
    for look in ("light", "dark"):
        copy.picture(f"settings-{look}", "settings", look)
    for word, choice, name, value in (("Reading key", "Fn", "key", "fn"), ("How much to read", "Section", "begin", "section"), ("Sound", "Softer sound", "softer", False)):
        copy.click(word)
        copy.click(choice)
        copy.until(f"{name} is {value}", lambda s: s["settings"][name] == value)
        copy.picture(f"settings-{name}", "settings")
        copy.proves(f"settings-{name}", True, f"{word}, then {choice}: {name} is {value}")
    # A slow sample is still being read when a busy Mac has found the button again.
    copy.it("set", "speed=0.75")
    copy.click("Hear a sample")
    copy.until("the sample is read", lambda s: s["status"] == "reading")
    copy.click("Stop the sample")
    copy.until("it is silent", lambda s: s["status"] == "idle")
    copy.proves("settings-sample", True, "Hear a sample reads, Stop the sample stops")
    before = copy.state()["settings"]
    copy.it("close")
    copy.it("quit")
    copy.core.wait(3)
    copy.driving = False
    copy.open()
    copy.proves("settings-stay", copy.state()["settings"] == before, f"after quitting and opening they are the same: {before}")


def own_words(copy):
    copy.open()
    copy.it("show", "settings")
    copy.click("My words")
    copy.click("Add a word")
    names = [c["label"] for c in copy.controls() if c["role"] == "AXTextField"][-2:]
    for name, text in zip(names, ("Nguyen", "win")):
        field = copy.find(name, lambda c: c["role"] == "AXTextField" and c["label"] == name)
        copy.cua("set_value", **field["at"], value=text)
        copy.log(f"$ cua-driver set_value \"{name}\" {text}")
    copy.picture("words-typed", "settings")
    copy.until("the word is known", lambda s: s["settings"]["own_words"] == [{"word": "Nguyen", "say": "win"}])
    copy.proves("words-add", True, "Nguyen is said as win")
    copy.picture("words", "settings")
    lengths = {}
    for say in ("win", "a very much longer way to say it"):
        copy.it("say-as", "Nguyen", say)
        copy.it("read", "Nguyen.")
        copy.until("it speaks", lambda s: s["word"])
        start = time.monotonic()
        copy.until("the end", lambda s: s["status"] == "idle")
        lengths[say] = time.monotonic() - start
    short, long = lengths.values()
    copy.proves("words-said", long > short + 0.5, f"\"Nguyen\" took {short:.2f} s as \"win\" and {long:.2f} s as \"a very much longer way to say it\"")
    copy.click("Remove")
    copy.until("it is forgotten", lambda s: not s["settings"]["own_words"])
    copy.picture("words-removed", "settings")
    copy.click("Put Nguyen back")
    copy.until("it is back", lambda s: len(s["settings"]["own_words"]) == 1)
    copy.proves("words-back", True, "Remove forgets it and Put Nguyen back brings it back")


def open_at_login(copy):
    copy.open()
    copy.it("show", "settings")
    copy.click("At login")
    copy.picture("login", "settings")
    copy.proves("login-says", copy.it("login")["on"] is False, "macOS says that this copy is not opened at login, and the settings show it")


def menu_bar(copy):
    copy.open()
    copy.proves("menu-not-waiting", copy.state()["menu_bar"] is False, "while it waits there is no picture in the menu bar")
    copy.it("read", SECOND)
    copy.until("the picture is there", lambda s: s["menu_bar"])
    copy.it("stop")
    copy.until("the picture is gone", lambda s: not s["menu_bar"])
    copy.proves("menu-while-reading", True, "it is there while something is read, and gone afterwards")
    copy.it("show", "settings")
    copy.click("Menu bar")
    copy.click("Always show in the menu bar")
    copy.picture("menu", "settings")
    copy.until("it is set", lambda s: s["settings"]["menu_bar"] and s["menu_bar"])
    copy.it("close")
    time.sleep(1)
    copy.proves("menu-always", copy.state()["menu_bar"], "with the setting on it stays: menu.png says what that costs")


def first_launch(copy):
    copy.open()
    state = copy.until("the welcome window opens by itself", lambda s: s["window"] == "welcome")
    copy.proves("welcome-opens", state["step"] == 1, "on the first launch its window opens by itself")
    copy.picture("welcome-1", "welcome")
    copy.click("Continue")
    copy.until("step 2", lambda s: s["step"] == 2)
    copy.click("Reading speed")
    copy.picture("welcome-2", "welcome")
    copy.click("How much to read")
    copy.click("Sentence")
    copy.until("the sentence changed", lambda s: s["settings"]["begin"] == "sentence")
    copy.proves("welcome-sentence", True, "an underlined word in step 2 changes the setting")
    copy.click("Continue")
    window = copy.until("step 3", lambda s: s["step"] == 3)["window_pid"]
    copy.it("key", "tap", f"pid={window}")
    state = copy.until("the practice sentence is read", lambda s: s["status"] == "reading" and s["marked"])
    copy.picture("welcome-3", "welcome", "dark")
    copy.proves("welcome-practice", state["text"] == FIRST, "one tap reads the sentence to practise with, and marks its words")
    told = copy.until("the result of the practice", lambda s: s["practised"], 20)["practised"]
    time.sleep(2)
    copy.picture("welcome-result", "welcome")
    copy.proves("welcome-result", told["first_sound_ms"] > 0 and [word["text"] for word in told["words"]] == [word.strip(",.") for word in FIRST.split()], "after the practice its tile shows the wait for the first sound and how long each word was")
    copy.click("Done")
    copy.until("the window is closed", lambda s: s["window"] is None and s["settings"]["welcomed"])
    copy.it("quit")
    copy.core.wait(3)
    copy.driving = False
    copy.open()
    time.sleep(1)
    copy.proves("welcome-once", copy.state()["window"] is None, "the next time it stays closed")


def open_again(copy):
    copy.open()
    start = time.monotonic()
    done = subprocess.run([CORE], cwd=copy.folder, env=copy.env, timeout=10)
    copy.log(f"$ open the app again: it ended after {time.monotonic() - start:.2f} s with {done.returncode}")
    state = copy.until("the settings are open", lambda s: s["window"] == "settings")
    copy.picture("again", "settings")
    copy.proves("again-settings", state["pid"] == copy.core.pid, "opening it again opens the settings of the copy that runs")
    copy.it("quit")
    more = [subprocess.Popen([CORE], cwd=copy.folder, env=copy.env) for _ in range(3)]
    copy.core.wait(3)
    copy.log("$ quit, and open the app three times at once")
    copy.until("one of them answers", lambda s: s["ok"])
    time.sleep(3)
    alive = [p for p in more if p.poll() is None]
    copy.proves("again-at-once", len(alive) == 1 and copy.state()["pid"] == alive[0].pid, "of three copies opened at once, while the old one was still closing, one runs")
    copy.core = alive[0]


def command_line(copy):
    folder = copy.folder
    copy.proves("cli-closed", "not open" in copy.it("state", ok=False)["error"], "while the app is closed it says so")
    commands = copy.it("help")["commands"]
    dashed = subprocess.run([CORE, "--help"], cwd=folder, env=copy.env, capture_output=True, timeout=5).stdout
    copy.proves("cli-help", len(commands) >= 25 and json.loads(dashed)["commands"] == commands, f"help and --help list {len(commands)} commands, also while the app is closed")
    copy.open()
    copy.proves("cli-wrong", "raed" in copy.it("raed", "Hello", ok=False)["error"], "a wrong command is named in the answer")
    copy.it("read", "-", stdin=FIRST)
    copy.proves("cli-stdin", copy.it("wait", "for=reading", "seconds=5")["text"] == FIRST, "read - takes the text from standard input")
    done = subprocess.run([CORE, "stop"], cwd=folder, env=copy.env, capture_output=True)
    wrong = subprocess.run([CORE, "less", "less"], cwd=folder, env=copy.env, capture_output=True)
    copy.proves("cli-exit", (done.returncode, wrong.returncode) == (0, 1), "it ends with 0, or with 1 after a problem")
    mode = oct((copy.home / "control.sock").stat().st_mode & 0o777), oct(copy.home.stat().st_mode & 0o777)
    copy.proves("cli-private", mode == ("0o600", "0o700"), "only this user can open its control line")


def drive_other_apps(copy):
    copy.open()
    page = copy.page("text", "select=1")
    names = [c.get("value") or c["label"] for c in copy.controls(page)]
    copy.proves("drive-on", copy.state()["drive"] and any("cherry trees" in (n or "") for n in names), f"cua-driver sees the text of another app: {names[:4]}")
    child = subprocess.run(["pgrep", "-P", str(copy.core.pid), "-f", "serve"], capture_output=True, text=True).stdout.split()
    copy.it("drive", "off")
    time.sleep(0.3)
    copy.proves("drive-off", child and not any(running(c) for c in child) and not copy.state()["drive"], "drive off ends it")


def safe_settings(copy):
    copy.open()
    copy.it("set", "speed=1.4")
    copy.it("set", "silence=1.2")
    copy.it("quit")
    copy.core.wait(3)
    (copy.home / "settings.json").write_text('{"speed": 1.')
    copy.log("$ damage settings.json")
    copy.open()
    state = copy.state()
    kept = state["settings"]["speed"], state["settings"]["silence"]
    copy.proves("safe-damaged", "damaged" in state["notice"] and kept == (1.4, 1.2), f"{state['notice']} It has the last change too: speed {kept[0]}, silence {kept[1]}")
    copy.proves("safe-kept", (copy.home / "settings.damaged.json").exists(), "the damaged file is kept")
    copy.it("quit")
    copy.core.wait(3)
    shutil.rmtree(copy.home)
    copy.home.mkdir()
    old = copy.folder / "first-version.json"
    old.write_text(json.dumps({"activation_key": "fn", "speech": {"speed": 1.6, "sound": {"paragraph_pause_ms": 800, "tone": "Soft"}, "dictionary": [{"word": "PR", "replacement": "pull request"}]}}))
    copy.env["INFOTRANSFER_FIRST"] = str(old)
    copy.open()
    now = copy.state()["settings"]
    copy.proves("safe-import", (now["key"], now["speed"], now["silence"], now["own_words"]) == ("fn", 1.6, 0.8, [{"word": "PR", "say": "pull request"}]), f"the settings of the first version are taken over: {now}")


def waiting(copy):
    copy.open()
    time.sleep(1)
    fresh = copy.state()
    copy.proves("waiting-small", fresh["window_pid"] == 0 and fresh["memory_mb"] < 8, f"{fresh['memory_mb']} MB, and no window program")

    each = processor_each_second(copy, 9)
    copy.proves("waiting-idle", sorted(each)[4] < 0.5, f"milliseconds of processor time in each of nine seconds of waiting: {each}")
    copy.it("read", FIRST)
    busy = copy.until("it reads", lambda s: s["word"])
    copy.it("stop")
    copy.until("the voice and the window program are gone", lambda s: not s["voice_in_memory"] and s["window_pid"] == 0, 30)
    time.sleep(0.5)
    rested = copy.state()
    copy.proves("waiting-after", rested["memory_mb"] < 10, f"{busy['memory_mb']} MB while reading, {rested['memory_mb']} MB twenty seconds later")
    copy.it("read", FIRST)
    copy.proves("waiting-wakes", copy.it("wait", "for=reading", "seconds=3")["ok"], "the next reading brings the voice back")


def permission(copy):
    if (copy.folder / "opened").exists():
        return
    # Opened like from the Finder, the app has only the permissions that macOS gave to itself.
    env = [f"--env={k}={v}" for k, v in {"INFOTRANSFER_HOME": str(copy.home), "INFOTRANSFER_UNSEEN": "1", "INFOTRANSFER_SILENT": "1"}.items()]
    subprocess.run(["open", "-g", "-n", *env, APP], check=True)
    copy.log("$ open -g -n \"InfoTransfer 2.app\"")
    copy.until("it answers", lambda s: s["ok"])
    try:
        state = copy.state()
        if state["may_see_text"]:
            copy.log("this copy has the permission, so its absence cannot be shown")
            return
        copy.it("key", "tap", f"pid={copy.page('text', 'select=1')}")
        said = copy.until("the bar says so", lambda s: s["notice"] and s["bar"])["notice"]
        copy.picture("permission", "bar")
        copy.proves("permission-missing", "Open the list" in copy.state()["bar"], f"without the permission it says what to do: {said}")
        copy.it("read", FIRST)
        copy.proves("permission-voice", copy.it("wait", "for=reading", "seconds=5")["ok"], "copied and typed text is read all the same")
        copy.it("show", "settings")
        time.sleep(0.5)
        copy.it("press", "Permission")
        copy.picture("permission-settings", "settings")
    finally:
        copy.it("quit", ok=None)


def when_it_cannot_read(copy):
    copy.open()
    copy.it("read", "", ok=False)
    copy.proves("cannot-empty", True, f"no text: {copy.state()['notice']}")
    copy.it("read", "こんにちは。")
    said = copy.until("it explains", lambda s: s["notice"] and "English" in s["notice"])
    time.sleep(0.4)
    copy.picture("cannot", "bar")
    copy.proves("cannot-language", said["status"] == "idle", f"another language: {said['notice']}")
    copy.it("read", "-", stdin="word " * 420_000, ok=False)
    copy.proves("cannot-long", "too long" in copy.state()["notice"], f"two million letters: {copy.state()['notice']}")
    copy.it("read", FIRST)
    copy.proves("cannot-goes-away", copy.it("wait", "for=reading", "seconds=5")["notice"] is None, "the next reading takes the notice away")


def quit(copy):
    copy.open()
    copy.it("read", SECOND)
    window = copy.until("it reads", lambda s: s["word"] and s["window_pid"])["window_pid"]
    copy.it("quit")
    code = copy.core.wait(3)
    time.sleep(0.3)
    copy.proves("quit-command", code == 0 and not running(window), "quit in the middle of a sentence ends both programs")
    copy.driving = False
    copy.open()
    copy.it("show", "settings")
    try:
        copy.click("Quit")
    except Failed as lost:
        # cua-driver runs as a child of the app and ends with it, maybe before it has answered.
        copy.log(f"no answer: {lost}")
    copy.proves("quit-button", copy.core.wait(3) == 0, "Quit in the settings does the same")


#: What this cannot show, and why. Everything else that features/ names has to be proven above.
OPEN = {
    "key-real": "A real press of the key. The copies driven here take no keys from the Mac, or the user would lose theirs.",
    "sound-ear": "That it sounds right to a person. The sound is made and counted, and played nowhere.",
    "pause-lock": "Pausing when the Mac sleeps or its screen locks. macOS tells all apps at once, and this must not lock the user's screen.",
    "login-change": "Turning it on. That would change the user's login items.",
    "menu-click": "Clicking the picture in the menu bar. The hidden copies keep it out of the user's menu bar.",
    "permission-list": "Open the list. It would open System Settings over the user's work.",
    "cannot-no-sound": "A sound output that is dead or never starts. The Mac's own cannot be broken from here; src/tests/reading.rs does it with a pretend one.",
}

JOURNEYS = [
    read_a_selection, point_at_a_paragraph, words_light_up, reading_bar, less_and_more, speed, pause_and_go_on, stop, silence_between_paragraphs,
    draw_a_box, passwords, read_what_was_copied, settings, own_words, open_at_login, menu_bar, first_launch, open_again, command_line,
    drive_other_apps, safe_settings, waiting, permission, when_it_cannot_read, quit,
]


def file_name(journey):
    return journey.__name__.replace("_", "-")


def named_in(feature):
    text = (HERE / "features" / f"{feature}.md").read_text()
    part = text.split("## Sub-features")[1].split("\n## ")[0]
    return re.findall(r"^- `([a-z-]+)`", part, re.M)


def drive(journey):
    feature, start = file_name(journey), time.monotonic()
    copy = Copy(feature, None if journey is first_launch else {"welcomed": True})
    problem = None
    # Two displays that come and go at once would move each other.
    lock = open(PROOF / "display.lock", "w")
    try:
        if journey in (draw_a_box, point_at_a_paragraph):
            fcntl.flock(lock, fcntl.LOCK_EX)
        journey(copy)
    except (Failed, OSError, KeyError, TypeError, StopIteration, subprocess.SubprocessError) as error:
        problem = f"{type(error).__name__}: {error}"
        copy.log(f"FAILED {problem}")
    finally:
        try:
            copy.close()
        except (Failed, OSError, subprocess.SubprocessError, ValueError) as error:
            problem = problem or f"it did not close: {error}"
        lock.close()
    proven = dict(copy.proven)
    parts = []
    for name in named_in(feature):
        result = "proven" if name in proven else "not driven" if name in OPEN else "FAILED"
        parts.append({"name": name, "result": result, "what": proven.get(name) or OPEN.get(name) or problem or "drive.py has no step for this"})
    files = sorted(p.name for p in copy.folder.glob("*.png")) + ["log.txt"]
    return {"feature": feature, "parts": parts, "problem": problem, "files": files, "seconds": round(time.monotonic() - start, 1)}


def build():
    commit = subprocess.run(["git", "describe", "--always", "--dirty", "--exclude=*"], cwd=REPO, capture_output=True, text=True).stdout.strip()
    made = time.strftime("%Y-%m-%d %H:%M", time.localtime(CORE.stat().st_mtime))
    return commit, made


def locked():
    """While the screen is locked, macOS shows nobody the text and the controls of any app."""
    users = plistlib.loads(subprocess.run(["ioreg", "-a", "-n", "Root", "-d1"], capture_output=True).stdout).get("IOConsoleUsers", [])
    return any(user.get("CGSSessionScreenIsLocked") for user in users)


def prepare():
    PROOF.mkdir(parents=True, exist_ok=True)
    if not PAGE.exists() or PAGE.stat().st_mtime < (REPO / "tests/page.swift").stat().st_mtime:
        subprocess.run(["swiftc", "-O", "-swift-version", "5", REPO / "tests/page.swift", "-o", PAGE], check=True)
    # macOS takes its time over the first picture that a newly built program reads.
    subprocess.run([APP / "Contents/MacOS/Sight"], stdout=subprocess.DEVNULL, timeout=300)


def doctor():
    good = True

    def look(what, is_so, help):
        nonlocal good
        good &= bool(is_so)
        print(f"{'ok ' if is_so else 'NO '} {what}{'' if is_so else ': ' + help}")

    look("the app is built", CORE.exists(), "sh app/build.sh")
    if CORE.exists():
        newest = max(p.stat().st_mtime for folder in ("src", "app") for p in (REPO / folder).rglob("*") if p.suffix in (".rs", ".swift", ".plist"))
        look(f"it is newer than its source (built {build()[1]}, commit {build()[0]})", CORE.stat().st_mtime > newest, "sh app/build.sh")
        look("its signature is whole", subprocess.run(["codesign", "--verify", "--deep", APP], capture_output=True).returncode == 0, "sh app/build.sh")
    look("the screen is not locked", not locked(), "wait until the user is back; do not unlock it")
    look("cua-driver is installed", shutil.which(CUA), "clicks need it; see docs/TRY-IT.md")
    if good:
        prepare()
        copy = Copy("doctor").open()
        state = copy.state()
        look("this terminal may see text in other apps", state["may_see_text"], "System Settings, Privacy & Security, Accessibility: turn on the app this runs in")
        look("this terminal may see the screen", state["may_see_screen"], "the same place, Screen Recording; only pictures need it")
        copy.close()
        look("nothing is left running", not running(copy.core.pid), f"kill {copy.core.pid}")
    return 0 if good else 1


def prove(names):
    prepare()
    known = {file_name(j): j for j in JOURNEYS}
    files = {p.stem for p in (HERE / "features").glob("*.md")} - {"README"}
    if files != set(known):
        print(f"features/ and drive.py differ: {sorted(files ^ set(known))}")
        return 2
    chosen = [known[name] for name in names] if names else JOURNEYS
    if locked():
        print("The screen is locked, and macOS then shows no app's text or controls. Wait until the user is back.")
        return 2
    # At most three copies at a time, so that the Mac stays free for its user. One feature opens three itself. The other
    # measures quiet, and macOS tells every program when another one asks for a permission.
    alone = open_again, waiting
    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(drive, [j for j in chosen if j not in alone]))
    results += [drive(j) for j in chosen if j in alone]
    if locked():
        print("The screen was locked meanwhile, so what failed may be fine. Run it again.")
    commit, made = build()
    path = PROOF / "results.json"
    old = json.loads(path.read_text())["features"] if names and path.exists() else []
    fresh = {r["feature"] for r in results}
    features = sorted([r for r in old if r["feature"] not in fresh] + results, key=lambda r: list(known).index(r["feature"]))
    path.write_text(json.dumps({"commit": commit, "built": made, "features": features}, indent=1, ensure_ascii=False))
    for r in results:
        print(f"\n{r['feature']}  ({r['seconds']} s)  target/proof/{r['feature']}: {', '.join(r['files'])}")
        for part in r["parts"]:
            print(f"  {part['result']:<10} {part['name']}: {part['what'][:230]}")
    count = lambda result: sum(p["result"] == result for r in results for p in r["parts"])
    print(f"\n{count('proven')} proven, {count('not driven')} not driven, {count('FAILED')} failed; commit {commit}, built {made}")
    return 1 if count("FAILED") or any(r["problem"] for r in results) else 0


def by_hand(what, words):
    """The steps one at a time, with the copy kept between them."""
    keep = PROOF / "by-hand" / "running.json"
    if what == "start":
        prepare()
        copy = Copy("by-hand", json.loads(words[0]) if words else {"welcomed": True}).open()
        keep.write_text(json.dumps({"core": copy.core.pid, "pages": [], "driving": False}))
        print(json.dumps(copy.state(), indent=1, ensure_ascii=False))
        return 0
    if not keep.exists():
        print("first: drive.py start")
        return 2
    now = json.loads(keep.read_text())
    copy = Copy("by-hand", fresh=False)
    copy.driving = now["driving"]
    if what == "it":
        answer = copy.it(*words, ok=None)
        print(json.dumps(answer, indent=1, ensure_ascii=False))
        return 0 if answer["ok"] else 1
    if what == "page":
        page = subprocess.Popen([PAGE, *words], stdout=subprocess.PIPE, text=True, start_new_session=True)
        print(page.stdout.readline().strip())
        now["pages"].append(page.pid)
    elif what == "controls":
        for control in copy.controls():
            print(control["role"], control["label"], control.get("value") or "")
    elif what == "click":
        print(copy.click(" ".join(words))["label"])
    elif what == "stop":
        copy.it("quit", ok=None)
        for page in now["pages"]:
            if running(page):
                os.kill(page, signal.SIGKILL)
        keep.unlink()
        return 0
    keep.write_text(json.dumps({**now, "driving": copy.driving}))
    return 0


if __name__ == "__main__":
    what, *words = sys.argv[1:] or ["help"]
    try:
        if what == "doctor":
            sys.exit(doctor())
        if what == "prove":
            sys.exit(prove(words))
        if what in ("start", "page", "it", "controls", "click", "stop"):
            sys.exit(by_hand(what, words))
    except Failed as problem:
        sys.exit(str(problem))
    sys.exit(__doc__)
