# Copyright (c) 2026 Nemanja Marcikic. SPDX-License-Identifier: MIT
"""Runs the code of a Taricha connection inside an app (Blender, FreeCAD, ...).

Taricha sends a script each time the user saves it (`code_run`). It runs on
the app's main thread, after what its last run made is removed. A function
`update(t)` in it is then called up to 60 times a second (t: seconds since the
start), so a robot keeps moving while the user works in the app. A number
written as `control("Speed", 1, 0, 5)` becomes a slider in Taricha. A fifth
number is how high the user may type; without it that is the slider's end, or
TYPED_SPEED for a slider with "speed" in its name.
`t * speed` goes on from where it is when that slider moves (see _Smooth).

Only a connection the user started in Taricha sends these commands. When
Taricha goes quiet, everything stops. License: MIT.
"""

import base64
import binascii
import contextlib
import ctypes
import hashlib
import hmac
import inspect
import io
import json
import os
import struct
import sys
import threading
import time
import traceback
import zlib

TICK_SECONDS = 1 / 60
clock = time.perf_counter  # time.monotonic only counts in steps of 16 ms on Windows
RUN_LIMIT = 30        # seconds a script may keep the app busy at once
FIRST_LIMIT = 55      # ... (Taricha waits 60) the first time, when the app may still load its own parts (FreeCAD: over 30 s from a cold disk)
UPDATE_LIMIT = 3      # the same for one update(t)
QUIET_LIMIT = 15      # stop when Taricha hasn't asked for this long
TYPED_SPEED = 10      # a speed goes up to this, by sliding and typing, when its slider ends sooner
KEEP_OUTPUT = 20000   # characters waiting for Taricha


def new_nonce():
    return binascii.hexlify(os.urandom(16)).decode("ascii")


def is_studio(key_file, nonce, answer):
    """True when the hub knows the key Taricha put beside this add-on.

    Any program could wait on the hub's port while Taricha is closed. It
    must not read what is open here, and even less send code, parts or files.
    """
    try:
        with open(key_file, encoding="ascii") as f:
            key = f.read().strip()
        proof = (answer.get("result") or {}).get("proof") or ""
        good = hmac.new(key.encode("ascii"), nonce.encode("ascii"), hashlib.sha256).hexdigest()
        return len(key) >= 32 and hmac.compare_digest(good, str(proof))
    except (OSError, ValueError, AttributeError, TypeError):
        return False


def own_proof(key_file, tool, answer):
    """The line that shows Taricha that this is its own add-on, not another
    program with the same name. Only for a hub that is_studio said yes to."""
    challenge = (answer.get("result") or {}).get("challenge")
    if not challenge:
        return b""  # an older version
    with open(key_file, encoding="ascii") as f:
        key = f.read().strip()
    proof = hmac.new(key.encode("ascii"), ("addon:%s:%s" % (tool, challenge)).encode("utf-8"), hashlib.sha256).hexdigest()
    return (json.dumps({"id": "proof", "ok": True, "result": {"proof": proof}, "error": None}) + "\n").encode("ascii")


NOT_STUDIO = "%s has no command for this yet"  # Taricha then says: open it from Taricha once


HELLO_BYTES = 65536  # the longest line of a hub that hasn't shown it is Taricha


def messages(lines, trusted):
    """What the hub sends, one by one. Whoever sends anything else, or a line without end, is no Taricha: the link ends."""
    while True:
        known = trusted()
        line = lines.readline(-1 if known else HELLO_BYTES)
        if not line:
            return
        if not known and len(line) == HELLO_BYTES:
            raise ValueError("too long")
        message = json.loads(line)
        if not isinstance(message, dict) or not isinstance(message.get("command", ""), str):
            raise ValueError("not a request")
        yield message


class TooLong(BaseException):
    """Raised in a script that never comes to an end (not an Exception, so its own except can't catch it)."""


class _Watch:
    """Ends Python code that keeps the app's main thread too long."""

    def __init__(self):
        self._lock = threading.Lock()
        self._deadline = None
        self._thread_id = None
        self._started = False

    def _run(self):
        while True:
            time.sleep(0.2)
            with self._lock:
                if self._deadline is not None and time.monotonic() > self._deadline:
                    self._deadline = None
                    ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(self._thread_id), ctypes.py_object(TooLong))

    @contextlib.contextmanager
    def limit(self, seconds):
        if not self._started:
            self._started = True
            threading.Thread(target=self._run, name="taricha-code-watch", daemon=True).start()
        with self._lock:
            self._thread_id = threading.get_ident()
            self._deadline = time.monotonic() + seconds
        try:
            yield
        finally:
            with self._lock:
                self._deadline = None
                # One that was asked for but not raised yet must not hit the app.
                ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(self._thread_id), None)


class _Output(io.TextIOBase):
    """Keeps what the script prints, and passes it on to the app's own console."""

    def __init__(self, program, console):
        self._program, self._console = program, console

    def writable(self):
        return True

    def write(self, text):
        text = str(text)
        self._program.say(text)
        if self._console is not None:
            try:
                self._console.write(text)
            except Exception:  # noqa: BLE001 - an app without a console
                pass
        return len(text)

    def flush(self):
        pass


class _Smooth:
    """t and the sliders, as numbers that know what they are.

    With plain numbers, t * speed jumps when the speed changes: after 100
    seconds a speed of 2.1 instead of 2 is 10 further, and the robot is thrown
    into another pose. So t times a slider is how far it got with every speed
    it had until now. For a slider that didn't move that is the same number.
    """

    def _with(self, program, name, scale):
        self._program, self._name, self._scale = program, name, scale  # t has no name
        return self

    def _times(self, other):
        me = self._plain(self)
        if isinstance(other, _Smooth):
            if (self._name is None) != (other._name is None):
                return self._program.way(self._name or other._name) * self._scale * other._scale
            return me * other._plain(other)
        return self._scaled(me * other, other)

    def _scaled(self, result, by):
        """2 * speed is still that slider."""
        kind = {float: _Float, int: _Int}.get(type(result))
        if kind is None or type(by) not in (int, float):
            return result
        return kind(result)._with(self._program, self._name, self._scale * by)

    __mul__ = __rmul__ = _times

    def __truediv__(self, other):
        result = self._plain(self) / other
        return self._scaled(result, 1 / other) if type(other) in (int, float) else result

    def __neg__(self):
        return self._times(-1)


class _Float(_Smooth, float):
    _plain = float


class _Int(_Smooth, int):
    _plain = int


def plain(value):
    """For functions that take only Python's own numbers."""
    return value._plain(value) if isinstance(value, _Smooth) else value


class _Program:
    def __init__(self, request):
        self.request = request
        self.key = str(request["key"])
        self.path = request["windows_path"] if os.name == "nt" else request["path"]
        self.update = None
        self.takes = 1
        self.controls = {}
        self.error = None
        self.out = ""
        self.started = clock()
        self.t = 0.0
        self.ways = {}  # slider -> its value times t, added up
        self.last_tick = self.started
        self.restarted = 0.0
        self.building = False
        self.asked = time.monotonic()
        self.space = {}

    def way(self, name):
        if name not in self.ways:
            self.ways[name] = self.controls[name]["value"] * self.t
        return self.ways[name]

    def go_on(self, now):
        """To the next step. Returns t and the seconds since the last one."""
        dt, self.last_tick = now - self.last_tick, now
        self.t = now - self.started
        self.ways = {n: way + self.controls[n]["value"] * dt for n, way in self.ways.items() if n in self.controls}
        return _Float(self.t)._with(self, None, 1), dt

    def say(self, text):
        self.out = (self.out + text)[-KEEP_OUTPUT:]

    def fail(self, error):
        """Remember what went wrong, with the line in the user's own file."""
        self.update = None
        if isinstance(error, TooLong):
            what = "the code kept the app busy too long. Put the part that repeats in a function update(t) instead of a loop"
        else:
            what = "%s: %s" % (type(error).__name__, error) if str(error) else type(error).__name__
        line = getattr(error, "lineno", None) if isinstance(error, SyntaxError) else None
        if line is None:
            lines = [f.lineno for f in traceback.extract_tb(error.__traceback__) if f.filename == self.path]
            line = lines[-1] if lines else None
        self.error = {"line": line, "text": what[:2000]}


class Code:
    """`host` knows the app: see BlenderHost and FreeCadHost for the full set."""

    def __init__(self, host):
        self.host = host
        self.programs = {}
        self._watch = _Watch()
        self._due = 0.0
        self._ran = False
        self._folders = set()  # of all scripts so far
        self._ticked = time.monotonic()

    def commands(self):
        out = {"code_run": self.run, "code_state": self.state, "code_set": self.set, "code_stop": self.stop, "model_motion": self.motion}
        for name in ("model_out", "model_step", "model_in", "file_in", "model_formulas_in", "model_formulas_out", "model_formulas_own", "model_formulas_set", "model_example", "model_measure", "model_material",
                     "model_see", "model_act", "model_size_out", "model_size_find", "model_size_set", "model_size_done"):
            if hasattr(self.host, name):
                out[name] = getattr(self.host, name)
        return out

    def moving(self):
        return any(p.update for p in self.programs.values())

    def wait(self):
        """Seconds until the next tick(), for the app's timer while moving()."""
        return max(self._due - clock(), 0.001)

    # Taricha's requests

    def run(self, request):
        key = str(request["key"])
        old = self.programs.get(key)
        new = _Program(request)
        try:
            code = compile(request["source"], new.path, "exec")
        except (SyntaxError, ValueError) as e:
            new.fail(e)
            if old is None:
                self.programs[key] = new
            else:
                # A typo doesn't stop the version that works.
                old.error = dict(new.error, kept=bool(old.update))
                old.asked = time.monotonic()
            return self.state(request)
        self.programs[key] = new
        if old:
            new.controls = old.controls
        self._start(new, code)
        return self.state(request)

    def _start(self, program, code, since=None):
        """Run the script from the top. `since`: keep counting t from then."""
        folder = os.path.dirname(program.path)
        # Two scripts may each have a config.py beside them: this one gets its own.
        self._folders.add(os.path.normcase(os.path.abspath(folder)))
        _forget_modules(self._folders)
        sys.path[:] = [folder] + [p for p in sys.path if p != folder]
        used = set()
        earlier = program.controls
        program.controls = {}

        def number(name):
            value = program.controls[name]["value"]
            kind = {float: _Float, int: _Int}.get(type(value))
            return kind(value)._with(program, name, 1) if kind else value

        def control(name, start=0, low=None, high=None, most=None):
            name = str(name)
            if name in used:
                return number(name)
            used.add(name)
            # A number of another kind, such as numpy's, can't be sent to Taricha.
            start, low, high, most = (n if n is None or isinstance(n, (int, float)) else float(n) for n in (start, low, high, most))
            if isinstance(start, bool):
                low = high = most = None
            elif low is None or high is None:
                size = abs(start) or 1
                low = (-2 * size if start < 0 else 0) if low is None else low
                high = 2 * size if high is None else high
            whole = all(isinstance(n, int) for n in (start, low, high))
            if low is not None:
                if most is None and "speed" in name.lower():
                    most = TYPED_SPEED
                most = (int if whole else float)(high if most is None else max(most, high))
            before = earlier.get(name)
            # What the user set stays, until the number in the code changes.
            keep = before is not None and before["start"] == start and type(before["start"]) is type(start)
            value = before["value"] if keep else start
            if low is not None:
                value = min(max(value, low), most)
            program.controls[name] = {"name": name, "value": value, "start": start, "low": low, "high": high, "most": most,
                                      "whole": whole,
                                      # Read while the parts are made: a change makes them again.
                                      "build": program.building}
            return number(name)

        program.space = {"__name__": "__main__", "__file__": program.path, "__builtins__": __builtins__, "control": control}
        program.error, program.update = None, None
        program.building = True
        try:
            with self.host.working():
                self.host.clean(program.key)
                before = self.host.look()
                try:
                    self._guarded(program, RUN_LIMIT if self._ran else FIRST_LIMIT, lambda: exec(code, program.space))  # noqa: S102 - this is the feature
                finally:
                    self._ran = True
                    self.host.keep(program.key, before)
                    self.host.done(True)
        except Exception as e:  # noqa: BLE001 - the app's own trouble, e.g. no window
            program.fail(e)
        program.building = False
        program.started = program.last_tick = clock()
        if since is not None:
            program.started = since
        update = program.space.get("update")
        if program.error is None and callable(update):
            program.update = update
            try:
                program.takes = len(inspect.signature(update).parameters)
            except (TypeError, ValueError):
                program.takes = 1
            self._step(program)  # at once, so its sliders are there too

    def _guarded(self, program, seconds, work):
        out, err = sys.stdout, sys.stderr
        sys.stdout, sys.stderr = _Output(program, out), _Output(program, err)
        try:
            with self._watch.limit(seconds):
                work()
        except SystemExit:
            pass
        except BaseException as e:  # noqa: BLE001 - whatever the script does, the app goes on
            program.fail(e)
            if not isinstance(e, TooLong):
                program.say(traceback.format_exc(limit=-6))
            return e
        finally:
            sys.stdout, sys.stderr = out, err
        return None

    def tick(self):
        """Call update(t) of the running scripts. From the app's timer."""
        begun, now = clock(), time.monotonic()
        away, self._ticked = now - self._ticked, now
        for program in list(self.programs.values()):
            if away > 10:  # the app was busy, e.g. with a big file: Taricha couldn't ask
                program.asked = min(program.asked + away, now)
            if program.update is None:
                continue
            if now - program.asked > QUIET_LIMIT:
                program.update = None
                continue
            problem = self._step(program)
            # Undo, or deleting a part, leaves the script with parts that are
            # gone: start it afresh, but not over and over.
            if (isinstance(problem, ReferenceError) or "has been deleted" in str(problem)) and time.monotonic() - program.restarted > 3:
                program.restarted = time.monotonic()
                self._again(program)
        # A slow update(t) leaves the app some time for its own work.
        now = clock()
        self._due = max(begun + TICK_SECONDS, now + (now - begun) * 0.3)

    def _again(self, program):
        since = program.started if program.space.get("update") else None
        typo = program.error if (program.error or {}).get("kept") else None
        self._start(program, compile(program.request["source"], program.path, "exec"), since)
        program.error = program.error or typo  # still in the file

    def _step(self, program):
        args = program.go_on(clock())[:max(0, min(program.takes, 2))]
        try:
            with self.host.working():
                before = self.host.look()
                problem = self._guarded(program, UPDATE_LIMIT, lambda: program.update(*args))
                self.host.keep(program.key, before)
                self.host.done(False)
            return problem
        except Exception as e:  # noqa: BLE001
            program.fail(e)
            return e

    def state(self, request):
        program = self.programs.get(str(request["key"]))
        if program is None:
            return {"loaded": False}
        program.asked = time.monotonic()
        out, program.out = program.out, ""
        return {"loaded": True, "running": program.update is not None, "seconds": round(clock() - program.started, 1),
                "error": program.error, "out": out, "controls": list(program.controls.values())}

    def set(self, request):
        program = self.programs.get(str(request["key"]))
        if program is None or request["name"] not in program.controls:
            raise ValueError("this control isn't there any more")
        c = program.controls[request["name"]]
        value = request["value"]
        if isinstance(c["start"], bool):
            c["value"] = bool(value)
        else:
            value = min(max(float(value), c["low"]), c["most"])
            c["value"] = int(round(value)) if c["whole"] else value
        if c["build"] or program.update is None:
            self._again(program)
        return self.state(request)

    def motion(self, request):
        """Play some seconds of a script step by step and save what moved."""
        program = self.programs.get(str(request["key"]))
        if program is None or program.update is None:
            raise ValueError("nothing is moving in this connection")
        if not hasattr(self.host, "motion_frame"):
            raise ValueError("only Blender can save a motion")
        fps, begun = int(request["fps"]), clock()
        kept = program.t, program.ways
        try:
            with self.host.working():
                self.host.motion_start(program.key)
                for i in range(int(round(request["seconds"] * fps)) + 1):
                    program.t, program.ways = i / fps, {}  # t * slider from the start, too
                    args = (_Float(program.t)._with(program, None, 1), 1 / fps)[:max(0, min(program.takes, 2))]
                    problem = self._guarded(program, UPDATE_LIMIT, lambda args=args: program.update(*args))
                    if problem is not None:
                        raise ValueError("the script stopped at %.2f s: %s" % (program.t, program.error["text"]))
                    self.host.motion_frame()
                return self.host.motion_save(fps, request)
        finally:
            # It goes on from where it was.
            program.t, program.ways = kept
            now = clock()
            program.started += now - begun
            program.last_tick = now
            program.asked = time.monotonic()

    def stop(self, request):
        """End it. What it made stays in the app."""
        self.programs.pop(str(request["key"]), None)
        return {}


def _forget_modules(folders):
    """The user's own modules beside the scripts are read again at each run."""
    for name, module in list(sys.modules.items()):
        try:
            path = getattr(module, "__file__", None)
        except Exception:  # noqa: BLE001 - some modules load others when asked for anything
            continue
        if isinstance(path, str) and not name.startswith("taricha_") and os.path.normcase(os.path.dirname(os.path.abspath(path))) in folders:
            del sys.modules[name]


class Host:
    """What every app has. Apps add what they can."""

    @contextlib.contextmanager
    def working(self):
        yield

    def look(self):
        return None

    def keep(self, key, before):
        pass

    def clean(self, key):
        pass

    def done(self, first):
        pass


def packed(objects):
    """Parts (name, points as 32-bit decimals, triangles as 32-bit whole numbers) as Taricha passes them on."""
    return [{"name": name, "vertices": base64.b64encode(points).decode("ascii"), "triangles": base64.b64encode(triangles).decode("ascii")}
            for name, points, triangles in objects]


def unpack(text, kind, scale=1):
    """Triples of numbers, scaled."""
    triples = struct.iter_unpack("<3" + kind, base64.b64decode(text))
    return list(triples) if scale == 1 else [(x * scale, y * scale, z * scale) for x, y, z in triples]


def signature(objects):
    """Changes when one of the parts does. Before packed(), which is ten times the work."""
    crc = 0
    for name, points, triangles in objects:
        for part in (name.encode("utf-8"), points, triangles):
            crc = zlib.crc32(part, crc)
    return "%d-%08x" % (len(objects), crc)


def local_path(request):
    return request["windows_path"] if os.name == "nt" else request["path"]


# What the AI assistant may do with the parts, after the user allowed it
# (`model_see`, `model_act`). Metres and radians; the host turns them into its
# own unit. Its text only ever is a name or picks something from these lists.

SHOWN = 30          # parts in one answer of model_see
MOST_STEPS = 100
FARTHEST = 1e6      # metres
SMALLEST = 1e-6
KINDS = {"box": (), "ball": ("r",), "cylinder": ("r", "h"), "cone": ("r", "h"), "ring": ("r", "thick")}
WORDS = {"add": {"kind", "size", "r", "h", "thick", "at", "turn", "color"},
         "change": {"size", "scale", "at", "move", "turn", "color", "rename"}, "delete": set()}
PLACING = {"size", "scale", "at", "move", "turn"}


def _number(value, low, high, what):
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not low <= value <= high:
        raise ValueError("%s must be a number from %s to %d" % (what, "0.000001" if low == SMALLEST else "%d" % low, high))
    return float(value)


def _three(value, low, high, what):
    if not isinstance(value, (list, tuple)) or len(value) != 3:
        raise ValueError("%s must be three numbers" % what)
    return [_number(n, low, high, what) for n in value]


def _word(value, what):
    if not isinstance(value, str) or not value.strip() or len(value) > 200:
        raise ValueError("%s must be a text of 1 to 200 characters" % what)
    return value


def _step(step, usual):
    """One step of model_act with every number checked and what is missing filled in."""
    if not isinstance(step, dict):
        raise ValueError("a step must be an object with do and name")
    step = {k: v for k, v in step.items() if v is not None}
    do = step.get("do")
    if not isinstance(do, str) or do not in WORDS:
        raise ValueError("do must be add, change or delete")
    odd = sorted(str(k) for k in set(step) - WORDS[do] - {"do", "name"})
    if odd:
        raise ValueError("%s doesn't take %s, only %s" % (do, odd[0][:40], ", ".join(["name", *sorted(WORDS[do])])))
    out = {"do": do, "name": _word(step.get("name"), "name")}
    if do == "add":
        kind = step.get("kind")
        if not isinstance(kind, str) or kind not in KINDS:
            raise ValueError("kind must be one of " + ", ".join(KINDS))
        out["kind"] = kind
        if kind == "box":
            step.setdefault("size", [usual] * 3)
        else:
            step.pop("size", None)
        for name in KINDS[kind]:
            out[name] = _number(step.get(name, out["r"] / 4 if name == "thick" else usual), SMALLEST, FARTHEST, name)
        if kind == "ring" and out["thick"] >= out["r"]:
            raise ValueError("thick must be smaller than r")
        step.setdefault("at", [0, 0, 0])
    elif do == "change" and len(step) == 2:
        raise ValueError("change needs something to change")
    if "size" in step:
        out["size"] = _three(step["size"], SMALLEST, FARTHEST, "size")
    if "scale" in step:
        out["scale"] = _number(step["scale"], SMALLEST, FARTHEST, "scale")
    for name in ("at", "move", "turn"):
        if name in step:
            out[name] = _three(step[name], -FARTHEST, FARTHEST, name)
    if "color" in step:
        out["color"] = _three(step["color"], 0, 1, "color")
    if "rename" in step:
        out["rename"] = _word(step["rename"], "rename")
    return out


def checked(steps, parts, usual, may):
    """All steps, ready to carry out; or a ValueError, and nothing has changed.

    `parts`: name -> part, as the app has them. `usual`: a size nobody gave.
    `may(part, step)` raises when the app can't do that with this part.
    """
    if not isinstance(steps, list) or not 1 <= len(steps) <= MOST_STEPS:
        raise ValueError("steps must be a list of 1 to %d steps" % MOST_STEPS)
    there, out = dict(parts), []
    for i, step in enumerate(steps, 1):
        try:
            step = _step(step, usual)
            name = step["name"]
            if step["do"] == "add":
                there[name] = None  # made by this call
            elif name not in there:
                alike = sorted((n for n in parts if n in there), key=lambda n: name.lower() not in n.lower())[:10]
                raise ValueError("there is no part called %s. %s" % (name, "There are: " + ", ".join(alike) if alike else "There are no parts"))
            else:
                part = there.pop(name)
                if part is not None:
                    may(part, step)
                if step["do"] == "change":
                    there[step.get("rename", name)] = part
        except ValueError as e:
            raise ValueError("Step %d: %s" % (i, e)) from None
        out.append(step)
    return out


def carry_out(steps, parts, host):
    """Do the checked steps with the host's `step_add`, `step_change` and `step_delete`.

    Gives the name each step's part has now. A name means the part an earlier
    step gave it, then the one the app has.
    """
    there, done = dict(parts), []
    for step in steps:
        name = step["name"]
        if step["do"] == "add":
            part = there[name] = host.step_add(step)
        else:
            part = there.pop(name)
            if step["do"] == "delete":
                was = host.called(part)
                host.step_delete(part)
                done = [was if p is part else p for p in done]
                part = was
            else:
                host.step_change(part, step)
                there[step.get("rename", name)] = part
        done.append(part)
    return [p if isinstance(p, str) else host.called(p) for p in done]


def seen(parts, picked, measure):
    """The answer of model_see: the picked parts first, and only what is shown is measured."""
    parts = sorted(parts, key=lambda p: not picked(p))
    return {"parts": [dict(measure(p), selected=bool(picked(p))) for p in parts[:SHOWN]], "more": max(0, len(parts) - SHOWN)}
