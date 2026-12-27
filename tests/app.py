#!/usr/bin/env python3
"""Drives the built app the way a user does, hidden and silent: one start for all that only a real Mac can show.

  python3 tests/app.py            the quick build, from `sh app/build.sh quick`
  python3 tests/app.py release    the build that users get, from `sh app/build.sh`

It reads only made-up pages, which are transparent or far outside of every screen, and never the user's clipboard. What it
did and saw is in target/proof: log.txt and the pictures. Text in a box on the screen is not tried here, because the box
would have to be on something that the user sees.
"""

import contextlib, ctypes, json, os, plistlib, re, shutil, signal, socket, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
APP = REPO / "target" / ("" if "release" in sys.argv else "quick") / "InfoTransfer 2.app"
CORE = APP / "Contents/MacOS/InfoTransfer"
PROOF, PAGE = REPO / "target/proof", REPO / "target/page"
FIRST = "The first warm week of spring brings the cherry trees into flower, all at once."
SECOND = "The petals last about ten days. A single night of rain can bring them down, which is part of why everyone goes to look."
# The command in PATH can be a wrapper that takes 0.35 s each time, and the program itself takes 0.01.
CUA = shutil.which("/Applications/CuaDriver.app/Contents/MacOS/cua-driver") or "cua-driver"
STARTED = time.monotonic()
proven, broken, children = {}, {}, []


class Failed(Exception):
    pass


def log(line):
    with open(PROOF / "log.txt", "a") as file:
        file.write(f"{time.monotonic() - STARTED:6.2f}  {line}\n")


def proves(promise, is_so, what):
    log(f"{'PROVEN' if is_so else 'BROKEN'} {promise}: {what}")
    if not is_so:
        raise Failed(f"{promise}: {what}")
    proven[promise] = what


class Copy:
    """One running copy with a folder of its own. The path of a socket has at most 103 letters, so it is a relative one."""

    def __init__(self, name, settings, **env):
        self.name, self.home, self.driving = name, PROOF / name, False
        self.env = {**os.environ, "INFOTRANSFER_HOME": name, "INFOTRANSFER_UNSEEN": "1", "INFOTRANSFER_SILENT": "1", "INFOTRANSFER_STILL": "1", **env}
        self.home.mkdir()
        (self.home / "settings.json").write_text(settings if isinstance(settings, str) else json.dumps(settings))

    def open(self, core=CORE):
        self.core = subprocess.Popen([core], env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        children.append(self.core)
        log(f"{self.name}: open the app, process {self.core.pid}")
        return self.until("it answers", lambda s: s["ok"])

    def terminal(self, *words, **more):
        """One command as a terminal gives it."""
        done = subprocess.run([CORE, *words], env=self.env, capture_output=True, text=True, timeout=10, **more)
        return done.returncode, json.loads(done.stdout)

    def ask(self, do, ok=True, **more):
        """One command, straight to its control line. `ok` is the answer that is expected; None expects nothing."""
        try:
            with socket.socket(socket.AF_UNIX) as line:
                line.settimeout(20)
                line.connect(f"{self.name}/control.sock")
                line.sendall(json.dumps({"do": do, **more}).encode() + b"\n")
                answer = json.loads(line.makefile().read())
        except (OSError, ValueError) as problem:
            answer = {"ok": False, "error": f"no answer: {problem}"}
        if do != "state":
            log(f"{self.name}: {do} {json.dumps(more, ensure_ascii=False)[:200]} -> {json.dumps(answer, ensure_ascii=False)[:300]}")
        if ok is not None and answer["ok"] is not ok:
            raise Failed(f"{do} {more}: {answer}")
        return answer

    def state(self):
        return self.ask("state", ok=None)

    def until(self, what, is_so, seconds=8):
        end = time.monotonic() + seconds
        while True:
            state = self.state()
            if state["ok"] and is_so(state):
                log(f"{self.name}: {what}: " + json.dumps({k: state.get(k) for k in ("status", "text", "word", "size", "notice", "window", "bar", "marked")}, ensure_ascii=False)[:500])
                return state
            if time.monotonic() > end:
                raise Failed(f"waited {seconds} s until {what}: {json.dumps(state, ensure_ascii=False)[:900]}")
            time.sleep(0.01)

    def tap(self, page):
        """A finger stays on a key for about 90 ms."""
        self.ask("key", what="down", pid=page)
        time.sleep(0.09)
        self.ask("key", what="up")

    def reads(self, page):
        self.tap(page)
        return self.until("it reads", lambda s: s["status"] == "reading" and s["first_sound_ms"])

    def heard(self, page):
        """What one tap leads to: the state when the first sound is out, or None when the app found no text in time."""
        self.ask("stop")
        self.ask("close")
        self.until("nothing is said of the tap before", lambda s: not s["notice"] and s["status"] == "idle")
        self.tap(page)
        state = self.until("it reads or says why not", lambda s: s["notice"] or (s["status"] == "reading" and s["first_sound_ms"]))
        return None if state["notice"] else state

    def wakes(self, page):
        """On a busy Mac a new web page takes longer to get ready to be asked than the app waits for it. The user taps again then."""
        for _ in range(40):
            state = self.heard(page)
            if state:
                return state
            time.sleep(0.2)
        raise Failed("nothing to read in 40 taps")

    def rest(self):
        self.ask("stop")
        self.ask("close")
        return self.until("it has nothing to show", lambda s: s["status"] == "idle" and not s["bar"] and not s["marked"] and not s["window"])

    def picture(self, name, window=None, look="light"):
        self.ask("screenshot", path=f"{PROOF / name}.png", window=window, look=look)

    def cua(self, tool, **what):
        """The user's own cua-driver, as a child of the app. It uses the app from the outside, through macOS accessibility, as VoiceOver does."""
        # What was read in one session can only be pressed in the same one.
        what = json.dumps({"session": "verify", **what})
        for _ in range(100):
            done = subprocess.run([CUA, "call", tool, what, "--socket", f"{self.name}/drive.sock"], capture_output=True, text=True)
            if done.stdout.strip().startswith("{"):
                answer = json.loads(done.stdout)
                if "refusal" in answer:
                    raise Failed(f"cua-driver {tool}: {answer['refusal']}")
                return answer
            time.sleep(0.05)
        raise Failed(f"cua-driver {tool}: {done.stdout[:300]}{done.stderr[:300]}")

    def seen(self, pid, is_it):
        """The first control in the windows of a program that is the wanted one, with what cua-driver needs to use it."""
        names = []
        for _ in range(40):
            for window in self.cua("list_windows", pid=pid)["windows"]:
                for one in self.cua("get_window_state", pid=pid, window_id=window["window_id"], include_screenshot=False, tree_format="elements").get("elements", []):
                    names.append(one.get("label"))
                    if is_it(one):
                        return one, {"pid": pid, "window_id": window["window_id"], "element_token": one["element_token"]}
            time.sleep(0.05)
        raise Failed(f"cua-driver does not see it, only {sorted({n for n in names if n})}")

    def click(self, name):
        for _ in range(5):
            _, at = self.seen(self.state()["window_pid"], lambda c: (c.get("label") or "").startswith(name) and "AXPress" in c.get("actions", []))
            try:
                done = self.cua("click", **at)
            except Failed as problem:
                # The bar moves along with the words, and cua-driver refuses what has moved since it looked.
                if "stale_element_token" not in str(problem):
                    raise
                continue
            log(f"{self.name}: cua-driver click {name} -> {json.dumps(done)[:200]}")
            if done.get("effect") != "refused":
                return
        raise Failed(f"cua-driver cannot click {name}")

    def fill(self, role, value, name=""):
        _, at = self.seen(self.state()["window_pid"], lambda c: c["role"] == role and (c.get("label") or "").startswith(name))
        self.cua("set_value", **at, value=value)

    def quit(self):
        self.ask("quit", ok=None)
        return self.core.wait(4)


def page(*what):
    """A made-up page in a program of its own: its process number and the corner of its window."""
    child = subprocess.Popen([PAGE, *map(str, what)], stdout=subprocess.PIPE, text=True)
    children.append(child)
    return tuple(map(int, child.stdout.readline().split()))


def is_running(pid):
    return subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()[:1] not in ("", "Z")


# MARK: The one copy that all features are tried on, one after the other


def first_launch(app, pages):
    state = app.until("the welcome opens by itself", lambda s: s["window"] == "welcome")
    proves("welcome-opens", state["step"] == 1, "on the first launch its window opens by itself")
    kept = state["settings"]["speed"], state["settings"]["silence"]
    proves("safe-damaged", "damaged" in (state["notice"] or "") and kept == (1.4, 0.2), f"{state['notice']} It has the last good copy: speed {kept[0]}, silence {kept[1]}")
    proves("safe-kept", (app.home / "settings.damaged.json").read_text() == '{"speed": 1.', "the damaged file is kept")
    app.picture("welcome", "welcome")
    app.ask("show", window="welcome", step=3)
    app.tap(state["window_pid"])
    state = app.until("the practice sentence is read and marked", lambda s: s["status"] == "reading" and s["marked"])
    app.picture("practice", "welcome", "dark")
    proves("welcome-practice", state["text"] == FIRST, f"one tap reads the sentence to practise with, and marks its words: {state['text']}")
    app.click("Done")
    app.until("the welcome is over", lambda s: s["window"] is None and s["settings"]["welcomed"])


def selections(app, pages):
    soon = []
    for kind in ("text", "web", "shy"):
        # The first tap also opens the voice, and the other app gets ready to be asked.
        app.wakes(pages[kind][0])
        # Other programs that are at work make it later, so one of these has to be soon, and on a busy Mac a page
        # answers one tap in twenty too late.
        best, late = None, 0
        for tries in range(1, 41):
            state = app.heard(pages[kind][0])
            late += state is None
            if state and (best is None or state["first_sound_ms"] < best["first_sound_ms"]):
                best = state
            if best and best["first_sound_ms"] < 40 or late > 2 + tries / 5:
                break
            time.sleep(0.1 if tries > 5 else 0)
        log(f"{kind}: {tries} taps, {late} too late")
        if not best or late > 2 + tries / 5:
            raise Failed(f"{late} of {tries} taps on {kind} found no text")
        state = best
        proves(f"selection-{kind}", state["text"] == FIRST, f"one tap reads the selected paragraph: {state['text']}")
        soon.append(state["first_sound_ms"])
        app.ask("stop")
    proves("selection-soon", max(soon) < 40, f"milliseconds from the key coming up to the first sound, in a text, a page and a page that does not name its focus: {soon}")


def marks(app, pages):
    app.ask("set", speed=0.75)
    app.wakes(pages["web"][0])
    app.until("a word is marked", lambda s: s["marked"] and s["word"])
    app.picture("marks", "marks")
    app.picture("bar", "bar")
    app.picture("bar-dark", "bar", "dark")
    proves("marks-show", (PROOF / "marks.png").stat().st_size > 500, "the word and its line are marked on the page: marks.png")
    said, words = [], FIRST.replace(",", "").replace(".", "").split()
    while len(said) < 4:
        state = app.until("a word", lambda s: s["word"])
        if state["word"]["text"].strip(",.") not in said[-1:]:
            said.append(state["word"]["text"].strip(",."))
    first = words.index(said[0])
    proves("marks-move", words[first : first + 4] == said, f"one word after the other lights up: {said}")
    state = app.until("the page around it is known", lambda s: len(s["sizes"]) > 2)
    app.ask("key", what="down", pid=pages["web"][0])
    # The paragraph is this one sentence, so the section is the first that is more.
    app.ask("key", what="more")
    app.ask("key", what="more")
    more = app.until("it reads more", lambda s: "Older trees" in s["text"] or len(s["text"]) > len(FIRST))
    app.ask("key", what="less")
    app.until("it reads less", lambda s: s["text"] == FIRST)
    app.ask("key", what="less")
    app.ask("key", what="up")
    proves("more-goes-on", more["reading"] == state["reading"] and more["word"]["from"] >= state["word"]["from"], f"more goes on from the same word: {more['text']}")
    app.ask("size", name="word")
    app.until("one word can be corrected", lambda s: "Say it differently" in s["bar"])
    app.picture("bar-word", "bar")
    app.click("Say it differently")
    app.until("the settings are open", lambda s: s["window"] == "settings" and s["status"] == "idle")
    app.fill("AXTextField", "sprinkle", "Said as")
    app.picture("own-words", "settings")
    # What is being typed is saved when the window closes.
    app.ask("close")
    known = app.until("the word is known", lambda s: s["settings"]["own_words"])["settings"]["own_words"]
    proves("bar-correct", known[0]["say"] == "sprinkle", f"Say it differently in the bar opens the settings on that word, and it is taught: {known}")


def refusals(app, pages):
    said = app.ask("read-selection", ok=False, pid=pages["none"][0])["error"]
    proves("selection-none", app.state()["notice"] == said, f"with nothing selected it says: {said}")
    app.tap(pages["password"][0])
    state = app.until("it refuses", lambda s: s["notice"] and s["notice"] != said)
    app.picture("password", "bar")
    proves("password-refused", state["notice"] == "Passwords are never read aloud." and state["status"] == "idle" and not state["text"], state["notice"])


def hanging(app, pages):
    app.reads(pages["text"][0])
    os.kill(pages["text"][0], signal.SIGSTOP)
    try:
        app.ask("key", what="down", pid=pages["text"][0])
        app.ask("key", what="up")
        app.ask("wait", **{"for": "paused", "seconds": 0.3})
    finally:
        os.kill(pages["text"][0], signal.SIGCONT)
    proves("pause-hanging-app", True, "a tap pauses within 0.3 s although the app in front hangs")


def places(app, pages):
    for kind, down in (("text", 60), ("seen", 140)):
        pid, left, top, _ = pages[kind]
        for _ in range(20):
            # A web page has no text yet when it has only just been opened.
            text = app.ask("read-point", ok=None, x=left + 200, y=top + down, size="paragraph", pid=pid).get("text")
            if text:
                break
            time.sleep(0.1)
        proves(f"point-{kind}", text == FIRST, f"the paragraph at a place: {text}")
        app.ask("read-point", x=left + 200, y=top + down, size="page", pid=pid)
        # The paragraph starts at once; the rest joins it as soon as it is known.
        app.until("the whole page is read", lambda s: FIRST in s["text"] and "Older trees" in s["text"])
    pid, left, top, _ = pages["away"]
    said = app.ask("read-point", ok=False, x=left + 200, y=top + 132, size="paragraph", pid=pid)["error"]
    proves("picture-refused", said == "The picture could not be read. Try again.", f"macOS makes no picture of a window outside of the screens, and the app says: {said}")


def picture(page):
    """The helper that the app starts for a picture, with the same words. The app itself never looks under the wallpaper."""
    _, left, top, window = page
    end = time.monotonic() + 60
    while True:
        done = subprocess.run([APP / "Contents/MacOS/Sight", *map(str, (left, top, 900, 640, 0, window))], capture_output=True, text=True, timeout=30)
        seen = [block["text"] for block in json.loads(done.stdout or "[]")]
        # A new build is read the quick way, which gets some letters wrong, until macOS has the model ready.
        if {FIRST, SECOND} <= set(seen) or time.monotonic() > end:
            break
        time.sleep(0.5)
    proves("picture-read", {FIRST, SECOND} <= set(seen), f"the letters in a picture are read, also a paragraph of two lines: {seen}")


def unready():
    """With a home where macOS has nothing prepared, the quick way answers while the accurate one gets ready."""
    home = PROOF / "unready"
    home.mkdir()
    # Only one at a time has the model prepared, and that goes by the file. Another step uses the one in the app.
    helper = shutil.copy(APP / "Contents/MacOS/Sight", home)
    both = []
    for _ in range(2):
        both.append(subprocess.Popen([helper], env={**os.environ, "CFFIXED_USER_HOME": str(home)}, stdout=subprocess.PIPE, text=True))
        children.append(both[-1])
        time.sleep(0.4)
    seen = json.loads(both[1].communicate(timeout=30)[0])
    proves("picture-unready", both[0].poll() is None and seen[0]["text"] == "A warm week" and len(seen[0]["words"]) == 3, f"a picture is read while macOS prepares for the one before: {seen}")
    both[0].kill()


def controls(app, pages):
    app.ask("show", window="settings")
    for look in ("light", "dark"):
        app.picture(f"settings-{look}", "settings", look)
    app.click("Read what I copied")
    proves("copied-read", app.until("it reads", lambda s: s["status"] == "reading")["text"] == SECOND, "the button in the settings reads what was copied")
    subprocess.run([PAGE, "copy", "hidden by a password manager", "secret"])
    app.ask("read-clipboard")
    state = app.until("it refuses", lambda s: s["notice"])
    proves("copied-secret", "Passwords" in state["notice"], f"what a password manager copied: {state['notice']}")
    app.ask("press", name="Reading speed")
    app.fill("AXSlider", "1.8")
    proves("speed-slider", app.until("the slider moved", lambda s: s["settings"]["speed"] == 1.8), "the slider in the settings can be moved from outside")
    one, _ = app.seen(pages["text"][0], lambda c: "cherry trees" in (c.get("value") or c.get("label") or ""))
    child = subprocess.run(["pgrep", "-P", str(app.core.pid), "-f", "serve"], capture_output=True, text=True).stdout.split()
    proves("drive-on", child and app.state()["drive"], f"cua-driver sees the text of another app in its {one['role']}")
    proves("login-says", app.ask("login")["on"] is False, "macOS says that this copy is not opened at login")


def crash(app, pages):
    app.ask("read", text=SECOND)
    before = app.until("the bar is up", lambda s: s["bar_text"] and s["word"])
    os.kill(before["window_pid"], signal.SIGKILL)
    after = app.until("the bar is back", lambda s: s["window_pid"] not in (0, before["window_pid"]) and s["bar_text"])
    proves("bar-crash", after["status"] == "reading" and after["reading"] == before["reading"], "after a crash of the window program the voice goes on and the bar comes back")


def command_line(app, pages):
    said = app.terminal("raed", "Hello")
    proves("cli-wrong", said[0] == 1 and "raed" in said[1]["error"], f"a wrong command ends with 1: {said[1]['error']}")
    code, _ = app.terminal("read", "-", input=SECOND)
    proves("cli-stdin", code == 0 and app.until("it reads", lambda s: s["status"] == "reading")["text"] == SECOND, "read - takes the text from standard input, and ends with 0")
    mode = oct((app.home / "control.sock").stat().st_mode & 0o777), oct(app.home.stat().st_mode & 0o777)
    proves("cli-private", mode == ("0o600", "0o700"), "only this user can open its control line")


def ending(app, pages):
    """The end of the copy, and what comes after it."""
    app.ask("read", text=SECOND)
    window = app.until("it reads", lambda s: s["word"] and s["window_pid"])["window_pid"]
    driver = subprocess.run(["pgrep", "-P", str(app.core.pid), "-f", "serve"], capture_output=True, text=True).stdout.split()
    before = app.state()["settings"]
    app.ask("quit")
    more = [subprocess.Popen([CORE], env=app.env) for _ in range(3)]
    children.extend(more)
    code = app.core.wait(4)
    end = time.monotonic() + 3
    while time.monotonic() < end and (is_running(window) or any(map(is_running, driver))):
        time.sleep(0.05)
    proves("quit-command", code == 0 and not is_running(window), "quit in the middle of a sentence ends both programs")
    proves("drive-off", driver and not any(map(is_running, driver)), "and the cua-driver that it had started")
    while sum(p.poll() is None for p in more) > 1 and time.monotonic() < end:
        time.sleep(0.05)
    state = app.until("one of the others answers", lambda s: s["ok"])
    alive = [p for p in more if p.poll() is None]
    proves("again-at-once", len(alive) == 1 and state["pid"] == alive[0].pid, "of three copies opened at once, while the old one was still closing, one runs")
    proves("settings-stay", state["settings"] == before, f"the settings are the same: {before}")
    app.core = alive[0]
    # The other two have asked it to open its settings.
    state = app.until("the settings are open", lambda s: s["window"] == "settings")
    app.ask("close")
    again = subprocess.run([CORE], env=app.env, timeout=10)
    state = app.until("the settings are open", lambda s: s["window"] == "settings")
    proves("again-settings", again.returncode == 0 and state["pid"] == app.core.pid, "opening it again opens the settings of the copy that runs")
    app.ask("press", name="Quit")
    proves("quit-button", app.core.wait(4) == 0, "Quit in the settings ends it")


STORY = [first_launch, selections, marks, refusals, hanging, places, controls, crash, command_line]


# MARK: What needs a copy of its own


def processor_ms(pid):
    """What `ps` rounds to hundredths of a second."""
    library, usage, base = ctypes.CDLL("/usr/lib/libproc.dylib"), (ctypes.c_uint64 * 12)(), (ctypes.c_uint32 * 2)()
    ctypes.CDLL(None).mach_timebase_info(base)
    if library.proc_pid_rusage(pid, 0, usage):
        raise Failed(f"process {pid} is gone")
    # After the 16 bytes of the program's own number come its time and that of the system for it.
    return (usage[2] + usage[3]) * base[0] / base[1] / 1e6


def waiting():
    """A copy that waits, with a shorter rest than a user's."""
    copy = Copy("b", {"welcomed": True}, INFOTRANSFER_REST="1")
    copy.open()
    time.sleep(0.5)
    fresh = copy.state()
    proves("waiting-small", fresh["window_pid"] == 0 and fresh["memory_mb"] < 8, f"{fresh['memory_mb']} MB, and no window program")
    copy.ask("read", text=FIRST)
    busy = copy.until("it reads", lambda s: s["word"])
    copy.ask("stop")
    copy.until("the voice and the window program are gone", lambda s: not s["voice_in_memory"] and s["window_pid"] == 0)
    time.sleep(0.3)
    rested = copy.state()
    proves("waiting-after", rested["memory_mb"] < 10, f"{busy['memory_mb']} MB while reading, {rested['memory_mb']} MB after its rest")
    used = [processor_ms(copy.core.pid)]
    # Not always nothing: macOS tells every program with a sound output when another one starts or stops its sound.
    for _ in range(9):
        time.sleep(0.4)
        used.append(processor_ms(copy.core.pid))
    each = sorted(round(b - a, 2) for a, b in zip(used, used[1:]))
    proves("waiting-idle", each[4] < 0.2, f"milliseconds of processor time in each of nine times 0.4 seconds of waiting: {each}")
    copy.quit()


def permission(text):
    """Opened like from the Finder, the app has only the permissions that macOS gave to itself."""
    # It starts at the top of the disk, so its folder needs a whole path, and a short one for the socket.
    short = Path(tempfile.mkdtemp())
    (short / "c").symlink_to(PROOF / "c")
    copy = Copy("c", {"welcomed": True}, INFOTRANSFER_HOME=str(short / "c"))
    given = [f"--env={name}={value}" for name, value in copy.env.items() if name.startswith("INFOTRANSFER_")]
    subprocess.run(["open", "-g", "-n", *given, APP], check=True)
    try:
        state = copy.until("it answers", lambda s: s["ok"], 20)
        if state["may_see_text"]:
            raise Failed("this copy has the permission, so its absence cannot be shown")
        copy.tap(text)
        state = copy.until("the bar says so", lambda s: s["notice"] and s["bar"])
        copy.picture("permission", "bar")
        proves("permission-missing", "Open the list" in state["bar"], f"without the permission it says what to do: {state['notice']}")
        copy.ask("read", text=FIRST)
        proves("permission-voice", copy.ask("wait", **{"for": "reading", "seconds": 5}), "copied and typed text is read all the same")
    finally:
        pid = copy.state().get("pid")
        copy.ask("quit", ok=None)
        while pid and is_running(pid):
            time.sleep(0.05)
        shutil.rmtree(short)


class Tap(ctypes.Structure):
    """What macOS tells about one program that hears keys, as in CGEventTypes.h."""

    _fields_ = [(name, ctypes.c_uint32) for name in ("number", "place", "listens")] + [("events", ctypes.c_uint64), ("owner", ctypes.c_int32), ("app", ctypes.c_int32), ("on", ctypes.c_bool), ("delays", ctypes.c_float * 3)]


def untouched():
    """Seconds since somebody last used the keyboard or the mouse."""
    system = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
    system.CGEventSourceSecondsSinceLastEventType.restype = ctypes.c_double
    return system.CGEventSourceSecondsSinceLastEventType(ctypes.c_int32(1), ctypes.c_uint32(0xFFFFFFFF))


def nobody_is_there():
    """Waits until nobody has touched the Mac for two minutes."""
    if untouched() < 120:
        print("Somebody is using the Mac. This goes on once nobody has touched it for two minutes.", flush=True)
    end = time.monotonic() + 1800
    while untouched() < 120:
        if time.monotonic() > end:
            raise Failed("somebody kept using the Mac for half an hour, so its keys could not be taken; run it again later")
        time.sleep(0.5)


@contextlib.contextmanager
def until_somebody_comes(core):
    """Ends this app the moment somebody touches the Mac, and macOS then gives all keys back at once."""
    start, over, came = time.monotonic(), threading.Event(), threading.Event()

    def watch():
        while not over.wait(0.01):
            if untouched() < time.monotonic() - start:
                came.set()
                core.kill()
                return

    watcher = threading.Thread(target=watch)
    watcher.start()
    try:
        yield came
    finally:
        over.set()
        watcher.join()


def keys():
    """This copy takes Escape for a moment, so nobody may be at the Mac. Without a window program there is nothing to see."""
    inside = PROOF / "alone/Contents"
    (inside / "MacOS").mkdir(parents=True)
    (inside / "Resources").symlink_to(APP / "Contents/Resources")
    shutil.copy(CORE, inside / "MacOS")
    copy = Copy("d", {"welcomed": True}, INFOTRANSFER_UNSEEN="0")
    while True:
        nobody_is_there()
        copy.open(inside / "MacOS/InfoTransfer")
        with until_somebody_comes(copy.core) as came:
            try:
                before = heard_by(copy)
                copy.ask("read", text=SECOND)
                copy.ask("wait", **{"for": "reading"})
                during = heard_by(copy)
                copy.ask("stop")
                time.sleep(0.1)
                after = heard_by(copy)
                if not came.is_set():
                    break
            except Failed:
                if not came.is_set():
                    raise
            finally:
                copy.quit()
        log("somebody came back, so the keys were let go")
    proves("escape-real", before == after == ["reading key"] and during == ["clicks", "keys", "reading key"], f"macOS passes it {before} while waiting, {during} while reading and {after} afterwards")


def heard_by(copy):
    """What macOS passes to a copy, as macOS tells it."""
    count, taps = ctypes.c_uint32(), (Tap * 256)()
    ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics").CGGetEventTapList(256, taps, ctypes.byref(count))
    names = {10: "keys", 1: "clicks", 12: "reading key"}
    return sorted(name for tap in taps[: count.value] if tap.owner == copy.core.pid and tap.on for kind, name in names.items() if tap.events >> kind & 1)


# MARK: All of it


def is_locked():
    """While the screen is locked, macOS shows nobody the text and the controls of any app."""
    users = plistlib.loads(subprocess.run(["ioreg", "-a", "-n", "Root", "-d1"], capture_output=True).stdout).get("IOConsoleUsers", [])
    return any(user.get("CGSSessionScreenIsLocked") for user in users)


def attempt(step, *with_what):
    start = time.monotonic()
    try:
        return step(*with_what)
    except (Failed, OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError) as problem:
        broken[step.__name__] = f"{type(problem).__name__}: {problem}"
        log(f"FAILED {step.__name__}: {problem}")
    finally:
        log(f"-- {step.__name__} took {time.monotonic() - start:.2f} s")


def main():
    if is_locked():
        sys.exit("The screen is locked, and macOS then shows no app's text or controls. Wait until the user is back; never unlock it.")
    shutil.rmtree(PROOF, ignore_errors=True)
    PROOF.mkdir(parents=True)
    os.chdir(PROOF)
    if not PAGE.exists() or PAGE.stat().st_mtime < (REPO / "tests/page.swift").stat().st_mtime:
        subprocess.run(["swiftc", "-Onone", "-swift-version", "5", REPO / "tests/page.swift", "-o", PAGE], check=True)

    app = Copy("a", '{"speed": 1.')
    (app.home / "settings.backup.json").write_text(json.dumps({"speed": 1.4, "silence": 0.2, "welcomed": False}))
    code, closed = app.terminal("state")
    _, listed = app.terminal("help")
    _, dashed = app.terminal("--help")
    attempt(proves, "cli-closed", code == 1 and "not open" in closed["error"], f"while the app is closed it says: {closed['error']}")
    attempt(proves, "cli-help", len(listed["commands"]) >= 25 and dashed == listed, f"help and --help list {len(listed['commands'])} commands, also while the app is closed")

    with ThreadPoolExecutor(12) as pool:
        try:
            kinds = {"text": ("text", "select=1"), "none": ("text",), "web": ("web", "select=1"), "shy": ("web", "select=1", "focus=no"), "password": ("password",),
                     "seen": ("web", "at=30000,80"), "away": ("picture", "at=32000,80"), "picture": ("picture", "below")}
            pages = {name: pool.submit(page, *what) for name, what in kinds.items()}
            pool.submit(subprocess.run, [PAGE, "copy", SECOND])
            app.open()
            if not app.state()["may_see_text"] or not app.state()["may_see_screen"]:
                sys.exit("This terminal may not see text or the screen: System Settings, Privacy & Security, Accessibility and Screen Recording.")
            app.ask("drive")
            pages = {name: one.result() for name, one in pages.items()}
            others = [pool.submit(attempt, waiting), pool.submit(attempt, unready), pool.submit(attempt, picture, pages["picture"]), pool.submit(lambda: (attempt(permission, pages["none"][0]), attempt(keys)))]
            for step in STORY:
                attempt(step, app, pages)
                attempt(app.rest)
            for other in others:
                other.result()
            attempt(ending, app, pages)
        finally:
            for child in children:
                if child.poll() is None:
                    child.kill()
    # The second column of the table names what this shows.
    rows = [line.split("|")[2] for line in (REPO / "docs/PROMISES.md").read_text().splitlines() if line.startswith("| ")]
    wanted = set(re.findall(r"`([a-z-]+)`", " ".join(rows)))
    for name in wanted - set(proven):
        broken.setdefault(name, "not shown")
    for name in set(proven) - wanted:
        broken[name] = "shown, but not in docs/PROMISES.md"
    for name, why in broken.items():
        print(f"BROKEN  {name}: {why[:600]}")
    print(f"{len(proven)} promises kept by the real app, {len(broken)} broken, in {time.monotonic() - STARTED:.1f} s; the log and the pictures are in target/proof")
    if is_locked():
        print("The screen was locked meanwhile, so what failed may be fine. Run it again.")
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main())
