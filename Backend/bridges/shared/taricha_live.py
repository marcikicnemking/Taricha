"""The live link shared by the Python add-ons (FreeCAD, KiCad, QGIS, Krita).

A background thread keeps one connection to Taricha's bridge hub on
127.0.0.1:8765, retrying while Taricha is closed. Taricha's requests are
queued; the add-on calls `pump()` from a timer on the app's main thread, which
is the only place these apps allow their API to be used.
License: MIT.
"""

import base64
import json
import queue
import socket
import os
import threading
import time

try:
    from . import taricha_code
except ImportError:  # FreeCAD puts the folder itself on the path
    import taricha_code

HUB = ("127.0.0.1", 8765)
BRIDGE_VERSION = "1"
RETRY_SECONDS = 3
PUMP_MS = 100  # how often the add-on's timer should call pump()
ASKED_MS = 30  # ... when Taricha just asked something
BUSY_SECONDS = 2.0  # how long after a request that lasts


class LiveLink:
    def __init__(self, tool, name, version, commands, host=None):
        self.tool, self.name, self.version, self.commands = tool, name, str(version), commands
        self.code = taricha_code.Code(host or taricha_code.Host())
        self._actions = self.code.commands()  # these take the request's payload
        self._stop = threading.Event()
        self._nonce = ""
        self._trusted = False  # the hub proved it is Taricha
        self._sock = None
        self._jobs = queue.Queue()
        self._busy_until = 0.0

    def start(self):
        threading.Thread(target=self._run, name="taricha-link", daemon=True).start()
        return self

    def stop(self):
        self._stop.set()
        sock = self._sock
        if sock is not None:
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def pump(self):
        """Run the waiting requests. Call on the app's main thread."""
        while True:
            try:
                request, trusted, reply = self._jobs.get_nowait()
            except queue.Empty:
                break
            reply.put(self._answer(request, trusted))
            self._busy_until = time.monotonic() + BUSY_SECONDS
        self.code.tick()

    def wait_ms(self):
        """When to call pump() again."""
        if self.code.moving():
            return max(1, round(self.code.wait() * 1000))
        return ASKED_MS if time.monotonic() < self._busy_until else PUMP_MS

    def _answer(self, request, trusted):
        ok, result, error = True, None, None
        name = request.get("command")
        command = self.commands.get(name)
        try:
            if not trusted:
                raise ValueError(taricha_code.NOT_STUDIO % self.name)
            if name in self._actions:
                result = self._actions[name](request.get("payload") or {})
                return {"id": request.get("id", ""), "ok": True, "result": result, "error": None}
            if command is None:
                raise ValueError("%s has no command %r" % (self.name, name))
            result = command()
            if isinstance(result, dict) and "error" in result:
                raise ValueError(result["error"])
        except Exception as e:  # noqa: BLE001 - report it, never disturb the app
            ok, result, error = False, None, str(e)
        return {"id": request.get("id", ""), "ok": ok, "result": result, "error": error}

    def _run(self):
        while not self._stop.is_set():
            try:
                self._serve()
            except (OSError, ValueError, TypeError):
                pass  # Taricha isn't open yet, it closed, or another program has the port
            self._stop.wait(RETRY_SECONDS)

    def _serve(self):
        with socket.create_connection(HUB, timeout=10) as s:
            self._sock = s
            self._trusted, self._nonce = False, taricha_code.new_nonce()
            hello = {"tool": self.tool, "tool_version": self.version, "bridge_version": BRIDGE_VERSION,
                     "session_token": None, "listen": True, "nonce": self._nonce}
            s.sendall((json.dumps(hello) + "\n").encode("utf-8"))
            s.settimeout(None)
            with s.makefile("rb") as lines:
                for message in taricha_code.messages(lines, lambda: self._trusted):
                    if self._stop.is_set():
                        return
                    self._handle(s, message)

    def _handle(self, s, message):
        if "command" not in message:
            # The hub's answer to the handshake.
            key_file = os.path.join(os.path.dirname(os.path.abspath(__file__)), "link.key")
            self._trusted = taricha_code.is_studio(key_file, self._nonce, message)
            if self._trusted:
                s.sendall(taricha_code.own_proof(key_file, self.tool, message))
            return
        reply = queue.Queue(maxsize=1)
        self._jobs.put((message, self._trusted, reply))  # trusted as it is now: the app may answer after another hub linked
        try:
            answer = reply.get(timeout=60)
        except queue.Empty:
            answer = {"id": message.get("id", ""), "ok": False, "result": None, "error": "%s is busy; try again" % self.name}
        try:
            text = json.dumps(answer, allow_nan=False)
        except (TypeError, ValueError) as e:  # the app gave something JSON has no word for
            text = json.dumps({"id": answer["id"], "ok": False, "result": None, "error": str(e)})
        s.sendall((text + "\n").encode("utf-8"))


def qt_picture(picture, QBuffer, QByteArray, title):
    """A QPixmap or QImage as Taricha's Viewer wants it."""
    data = QByteArray()
    buffer = QBuffer(data)
    # The enum moved between Qt 5 and Qt 6.
    buffer.open(getattr(QBuffer, "OpenModeFlag", QBuffer).WriteOnly)
    picture.save(buffer, "PNG")
    buffer.close()
    return {"image": base64.b64encode(bytes(data)).decode("ascii"), "type": "image/png", "title": title}


def qt_timer(QTimer, Qt, link):
    """A main-thread timer for apps built with Qt. Keep the returned object."""
    timer = QTimer()
    # Exact: by default Qt may be 5% off, and Windows then waits up to 16 ms more. Named differently in Qt 5 and 6.
    timer.setTimerType(getattr(Qt, "TimerType", Qt).PreciseTimer)

    def pump():
        link.pump()
        # Always from now: a timer left running counts from its last start, and a slow update(t) would leave the app no time.
        timer.start(link.wait_ms())

    timer.timeout.connect(pump)
    timer.start(PUMP_MS)
    return timer
