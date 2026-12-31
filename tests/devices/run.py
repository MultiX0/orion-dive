"""Two devices on one virtual desktop, with the real programs: `orion-dived` as the computer that is controlled, and the app's core
without its window as the device in the hand.

    run.py [--shots FOLDER] [--show] [--yes] ["request" ...]

Without requests it checks everything that needs no model: pairing, the live picture, the user's own hands, modes, a guest that may only
watch, a line that dies, a restart, being removed, also while control is off. With requests it prints when each step was seen on the
controlling side; these need the key in ANTHROPIC_API_KEY.

The programs come from `cargo build -p dive-core --example console -p orion-dived --bin orion-dived`, in the folder PROGRAMS or in the build folder.
"""
import argparse, json, os, queue, re, shutil, signal, socket, subprocess, sys, threading, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tasks"))
from run import Desk, sh  # noqa: E402

BUILD = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug"
DIVED, CONSOLE = (Path(os.environ["PROGRAMS"]) / n if "PROGRAMS" in os.environ else BUILD / d / n for d, n in (("", "orion-dived"), ("examples", "console")))
WORK = Path("/tmp/devices")


class Missing(Exception):
    pass


class Events:
    """Events of one side as dictionaries, in the order they came."""

    def __init__(self, lines):
        self.waiting, self.all = queue.Queue(), []
        threading.Thread(target=self.read, args=(lines,), daemon=True).start()

    def read(self, lines):
        try:
            for line in lines:
                self.waiting.put({"seen": time.time(), **json.loads(line[line.index("{"):])})
        except (OSError, ValueError):
            pass

    def until(self, on, ok=lambda e: True, seconds=20, each=None):
        """The next event of a kind, or of several."""
        kinds, end = (on,) if isinstance(on, str) else on, time.time() + seconds
        while (left := end - time.time()) > 0:
            try:
                e = self.waiting.get(timeout=left)
            except queue.Empty:
                break
            self.all.append(e)
            if each:
                each(e)
            if e["on"] in kinds and ok(e):
                return e
        raise Missing(f"no {on} within {seconds} s, the last events were:\n" + "\n".join("    " + str(e)[:300] for e in self.all[-12:]))

    def during(self, seconds):
        """Everything that comes in that time."""
        got, end = [], time.time() + seconds
        while (left := end - time.time()) > 0:
            try:
                got.append(self.waiting.get(timeout=left))
            except queue.Empty:
                break
        self.all += got
        return got


class Controller(Events):
    def __init__(self, env):
        self.p = subprocess.Popen([CONSOLE, WORK / "deck", "Deck"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        super().__init__(self.p.stdout)

    def send(self, **command):
        self.p.stdin.write(json.dumps(command, ensure_ascii=False) + "\n")


class Computer(Events):
    """The background program, spoken to as its own window does it."""

    def __init__(self, env):
        self.env, self.data = env, WORK / "desk"
        self.start()

    def start(self):
        self.p = subprocess.Popen([DIVED, "serve", "--data", self.data], env=self.env, stdout=open(WORK / "computer.log", "a"), stderr=subprocess.STDOUT)
        self.join()

    def join(self):
        self.line, end = socket.socket(socket.AF_UNIX), time.time() + 15
        while True:
            try:
                self.line.connect(str(self.data / "dived.sock"))
                break
            except OSError:
                if time.time() > end:
                    raise Missing("the background program does not listen: " + (WORK / "computer.log").read_text()[-800:])
                time.sleep(0.05)
        super().__init__(self.line.makefile("r", encoding="utf-8"))

    def send(self, **command):
        self.line.sendall((json.dumps(command) + "\n").encode())

    def signal(self, what):
        """To the program itself. What was started here is its guard."""
        for p in sh(f"pgrep -P {self.p.pid}").split():
            os.kill(int(p), what)

    def stop(self):
        self.line.close()
        self.p.terminate()
        self.p.wait(8)


def pair(deck, computer):
    computer.send(do="invite", on=True)
    code = computer.until("invite", lambda e: e.get("code"))["code"]
    for _ in range(20):
        deck.send(do="pair", code=code)
        e = deck.until(("paired", "trouble"), lambda e: e["on"] == "paired" or e.get("where") == "pair")
        if e["on"] == "paired":
            return e["device"]["id"]
        if e["what"] != "network":
            raise Missing(f"pairing: {e}")
        time.sleep(0.3)
    raise Missing("pairing never found a network")


def open_(deck, id):
    start = time.time()
    deck.send(do="open", id=id)
    link = deck.until("link", lambda e: e["state"] in ("direct", "relay"))
    machine = deck.until("machine")
    return link, machine, round((machine["seen"] - start) * 1000)


class Checks:
    def __init__(self, desk, deck, computer, shots):
        self.desk, self.deck, self.computer, self.shots, self.id, self.bad = desk, deck, computer, shots, None, 0

    def say(self, ok, what, detail=""):
        self.bad += not ok
        print(("ok    " if ok else "NOT   ") + what + (f": {detail}" if detail else ""), flush=True)

    def run(self):
        for f in (self.code, self.look, self.hands, self.typing, self.modes, self.watcher, self.break_, self.breakdown, self.restart, self.removed, self.removed_while_off, self.signed_out):
            try:
                f()
            except Missing as e:
                self.say(False, f.__name__.strip("_"), str(e))
        return self.bad

    def mouse(self):
        return tuple(int(n) for n in re.findall(r"[xy]:(\d+)", sh("xdotool getmouselocation", env=self.desk.env)))

    def code(self):
        self.deck.until("ready")
        self.computer.until("host")
        self.deck.send(do="pair", code="XXXX-XXXX")
        e = self.deck.until("trouble", lambda e: e["where"] == "pair")
        self.say(e["what"] in ("not_found", "wrong_code", "network"), "a wrong code is refused", e["what"])
        start = time.time()
        self.id = pair(self.deck, self.computer)
        guest = self.computer.until("guests", lambda e: e["list"])["list"][0]
        self.say(guest["name"] == "Deck", "the right code pairs both sides", f"{round((time.time() - start) * 1000)} ms, the computer knows {guest['name']!r}")

    def look(self):
        link, machine, ms = open_(self.deck, self.id)
        self.say((machine["w"], machine["h"]) == (1280, 800), "connected", f"{link['state']}, {ms} ms, {machine['name']}, {machine['w']} x {machine['h']}")
        self.deck.send(do="view", on=True, w=832, h=468, fps=30)
        start = time.time()
        p = self.deck.until("picture")
        self.say(p["w"] <= 832 and p["h"] <= 468 and max(p["w"] / 832, p["h"] / 468) > 0.98, "the first picture", f"{round((p['seen'] - start) * 1000)} ms, {p['w']} x {p['h']}")
        self.deck.during(2)
        still = [e for e in self.deck.during(2) if e["on"] == "picture"]
        self.say(len(still) <= 1, "a still screen sends nothing", f"{len(still)} pictures in 2 s")
        self.desk.start(["mousepad"])
        p = self.deck.until("picture")
        self.desk.window("mousepad")
        moving = [e for e in self.deck.during(1) if e["on"] == "picture"]
        self.say(True, "a new window is seen", f"{len(moving)} more pictures in the second after it")

    def hands(self):
        start = time.time()
        self.deck.send(do="hand", kind="move", x=0.25, y=0.5)
        e = self.deck.until("pointer", lambda e: abs(e["x"] - 0.25) < 0.01 and abs(e["y"] - 0.5) < 0.01)
        self.say(self.mouse() in ((319, 399), (320, 400), (319, 400), (320, 399)), "the mouse moves and the pointer comes back", f"{round((e['seen'] - start) * 1000)} ms, really at {self.mouse()}")
        # A hundred moves in a second, as a finger makes them. Only the last one counts.
        for i in range(100):
            self.deck.send(do="hand", kind="move", x=0.2 + i * 0.005, y=0.4)
            time.sleep(0.01)
        time.sleep(0.4)
        x, y = self.mouse()
        self.say(abs(x - 0.695 * 1280) < 3 and abs(y - 320) < 3, "many moves end at the last one", f"{x}, {y}")

    def typing(self):
        sh("wmctrl -a mousepad", env=self.desk.env)
        time.sleep(0.4)
        text = "Milk, bread \u0648\u062a\u0645\u0631 \u00e9\u20ac"
        self.deck.send(do="hand", kind="text", text=text)
        time.sleep(1.2)
        self.deck.send(do="hand", kind="key", key="ctrl+a")
        self.deck.send(do="hand", kind="key", key="ctrl+c")
        time.sleep(0.8)
        got = subprocess.run([sys.executable, "-c", "import gi;gi.require_version('Gtk','3.0');from gi.repository import Gtk,Gdk;print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text())"],
                             env=self.desk.env, capture_output=True, text=True, timeout=15).stdout.strip("\n")
        self.say(got == text, "own typing arrives, in every script", repr(got))

    def modes(self):
        self.deck.send(do="mode", id=self.id, mode="full")
        self.deck.until("mode", lambda e: e["mode"] == "full")
        self.deck.send(do="leave")
        self.deck.until("link", lambda e: e["state"] == "closed")
        open_(self.deck, self.id)
        kept = next(d for e in reversed(self.deck.all) if e["on"] == "devices" for d in e["list"] if d["id"] == self.id)
        self.say(kept["mode"] == "ask", "full access ends with the connection", kept["mode"])
        self.deck.send(do="mode", id=self.id, mode="careful")
        self.deck.until("devices", lambda e: any(d["id"] == self.id and d["mode"] == "careful" for d in e["list"]))
        self.say(True, "another mode is remembered")

    def watcher(self):
        guest = next(e for e in reversed(self.computer.all) if e["on"] == "guests" and e["list"])["list"][0]["id"]
        self.computer.send(do="guest", id=guest, view_only=True)
        self.deck.until("machine", lambda e: e["view_only"])
        before = self.mouse()
        self.deck.send(do="hand", kind="move", x=0.9, y=0.9)
        time.sleep(0.6)
        self.say(self.mouse() == before, "a guest that may only watch cannot move anything")
        # It would read the code in the picture.
        self.computer.send(do="invite", on=True)
        code = self.computer.until("invite", lambda e: e.get("code"))["code"]
        self.deck.until("link", lambda e: e["state"] == "lost")
        inside = [e for e in self.deck.during(3) if e.get("state") in ("direct", "relay")]
        self.say(not inside, "and is not there while a pairing code is shown")
        self.deck.send(do="pair", code=code)
        self.deck.until("paired")
        self.deck.send(do="open", id=self.id)
        # Before that comes what was known of the old connection.
        self.deck.until("link", lambda e: e["state"] in ("direct", "relay"))
        self.say(self.deck.until("machine")["view_only"], "pairing again gives it no more rights")
        self.computer.send(do="guest", id=guest, view_only=False)
        self.deck.until("machine", lambda e: not e["view_only"])

    def break_(self):
        """The computer stops answering for a while, as when a network goes away."""
        self.deck.send(do="view", on=True, w=832, h=468, fps=30)
        self.computer.signal(signal.SIGSTOP)
        start = time.time()
        e = self.deck.until("link", lambda e: e["state"] == "lost")
        lost = e["seen"] - start
        self.say(lost < 6, "a dead line is noticed", f"after {lost:.1f} s")
        time.sleep(4)
        self.computer.signal(signal.SIGCONT)
        start = time.time()
        e = self.deck.until("link", lambda e: e["state"] in ("direct", "relay"), 40)
        back = e["seen"] - start
        p = self.deck.until("picture")
        self.say(back < 8, "it comes back by itself, with the picture", f"line after {back:.1f} s, picture after {p['seen'] - start:.1f} s")

    def breakdown(self):
        """The program ends without a word, as when the system runs out of memory. Its guard starts it again."""
        start = time.time()
        self.computer.signal(signal.SIGKILL)
        self.deck.until("link", lambda e: e["state"] == "lost")
        e = self.deck.until("machine", seconds=30)
        self.computer.join()
        self.say(e["seen"] - start < 12, "after a breakdown it is there again by itself", f"after {e['seen'] - start:.1f} s")

    def restart(self):
        self.computer.stop()
        self.deck.until("link", lambda e: e["state"] in ("lost", "off", "closed"))
        time.sleep(1)
        self.computer.start()
        start = time.time()
        try:
            e = self.deck.until("machine", seconds=12)
            self.say(True, "a restart of the computer's side is survived", f"{e['seen'] - start:.1f} s")
        except Missing:
            _, _, ms = open_(self.deck, self.id)
            self.say(True, "after a restart the device can be opened again", f"{ms} ms")

    def removed(self):
        guest = self.computer.until("guests", lambda e: e["list"])["list"][0]["id"]
        self.computer.send(do="forget", id=guest)
        e = self.deck.until("link", lambda e: e["state"] not in ("direct", "relay", "connecting"))
        self.say(e["state"] == "refused", "a removed device is out at once", e["state"])
        self.deck.send(do="open", id=self.id)
        e = self.deck.until(("link", "machine"), lambda e: e["on"] == "machine" or e["state"] in ("refused", "direct", "relay"), 30)
        inside = [e for e in self.deck.during(3) if e["on"] in ("machine", "picture") or e.get("state") in ("direct", "relay")]
        self.say(e.get("state") == "refused" and not inside, "and does not get in again", e.get("state", "it is in"))

    def removed_while_off(self):
        """The background program still runs then, because a window is connected to it."""
        pair(self.deck, self.computer)
        guest = self.computer.until("guests", lambda e: e["list"])["list"][0]["id"]
        self.computer.send(do="host", on=False)
        self.computer.until("host", lambda e: not e["active"])
        self.computer.send(do="forget", id=guest)
        self.computer.until("guests", lambda e: not e["list"])
        # The old line needs a moment to close.
        time.sleep(3)
        self.computer.send(do="host", on=True)
        self.computer.until("host", lambda e: e["active"])
        self.deck.send(do="open", id=self.id)
        e = self.deck.until("link", lambda e: e["state"] in ("refused", "direct", "relay"), 30)
        self.say(e["state"] == "refused", "a device that was removed while control was off stays out", e["state"])

    def signed_out(self):
        if self.shots:
            Path(self.shots).mkdir(parents=True, exist_ok=True)
            self.desk.shot(f"{self.shots}/desk.png")
        self.desk.close()
        start = time.time()
        try:
            code = self.computer.p.wait(10)
            self.say(code == 0, "the background program ends when nobody is signed in any more", f"after {time.time() - start:.1f} s, code {code}")
        except subprocess.TimeoutExpired:
            self.say(False, "the background program ends when nobody is signed in any more", "it still runs after 10 s")


def ask(deck, text, a):
    start, pictures, speech = time.time(), [], []

    def each(e):
        ms = round((e["seen"] - start) * 1000)
        if e["on"] == "picture":
            pictures.append(ms)
            return
        if e["on"] == "say":
            speech.append(e["text"])
        if a.show or e["on"] in ("phase", "did", "mark", "confirm", "trouble", "value", "cost"):
            print(f"{ms:6} ms  {e['on']:8}", {k: v for k, v in e.items() if k not in ("seen", "on")})
        if e["on"] == "confirm":
            deck.send(do="answer", id=e["id"], yes=a.yes)

    print(f"\n> {text}")
    deck.send(do="ask", text=text)
    e = deck.until("phase", lambda e: e["phase"] in ("done", "failed"), 150, each)
    print("  said:", "".join(speech).strip(), f"| {len(pictures)} pictures, {e['phase']} after {e['seen'] - start:.1f} s")
    return e["phase"] == "done"


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--shots", help="a folder for a picture of the desktop at the end")
    a.add_argument("--show", action="store_true", help="print every event")
    a.add_argument("--yes", action="store_true", help="answer questions with yes instead of no")
    a.add_argument("requests", nargs="*")
    a = a.parse_args()
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir()
    desk = Desk(77)
    env = {k: v for k, v in desk.env.items() if k != "ANTHROPIC_API_KEY"} | {"ORION_DIVE_LOCAL": "1", "ORION_DIVE_NO_AUTOSTART": "1"}
    computer = Computer(env)
    # The device in the hand sees nothing of the desktop, and has no background program of its own.
    deck = Controller({k: v for k, v in env.items() if k != "DISPLAY"} | {"ORION_DIVED": "/none"})
    bad = 1
    try:
        if a.requests:
            deck.until("ready")
            id = pair(deck, computer)
            deck.send(do="key", provider="claude", value=os.environ["ANTHROPIC_API_KEY"])
            deck.until("key", lambda e: e["state"] in ("good", "refused", "offline"))
            open_(deck, id)
            deck.send(do="view", on=True, w=832, h=468, fps=30)
            bad = sum(not ask(deck, text, a) for text in a.requests)
        else:
            bad = Checks(desk, deck, computer, a.shots).run()
            print(f"{bad} not as they should be" if bad else "everything as it should be")
    finally:
        deck.p.kill()
        computer.signal(signal.SIGCONT)
        computer.stop()
        desk.close()
        log = (WORK / "computer.log").read_text().strip()
        if log:
            print("\nthe background program said:", log[-1500:])
    sys.exit(bad > 0)


if __name__ == "__main__":
    main()
