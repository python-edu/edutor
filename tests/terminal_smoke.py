"""Linux/macOS PTY integration tests for the actual release executable.

Run after cargo build --release:
    python3 tests/terminal_smoke.py [target/release/edutor]

Uses only the Python standard library. No interactive user's terminal,
external editor, or real user files are changed.
"""
import errno
import fcntl
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
from typing import NamedTuple

# Strip CSI and OS control operations, but not visible document text.
ESCAPE = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]|\x1b[()][A-Za-z0-9]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)")
QUIT_ALL = b"\x1b[58;5uqa\r"  # Classic Ctrl+:, quit all documents


class Cursor(NamedTuple):
    """Expected visual caret column (1-based), optionally document line/count.

    The real terminal position replaces the removed technical byte status.
    These fixtures are ASCII except the explicitly converted Greek example.
    """
    column: int
    line: int | None = None
    total: int | None = None


class Terminal:
    def __init__(self, binary, args, size=(24, 80), env=None, cwd=None):
        self.master, self.slave = pty.openpty()
        self.original_modes = termios.tcgetattr(self.slave)
        self.resize(*size, notify=False)

        def controlling_terminal():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.process = subprocess.Popen(
            [str(binary), *map(str, args)],
            stdin=self.slave, stdout=self.slave, stderr=self.slave,
            preexec_fn=controlling_terminal, cwd=cwd,
            env={**os.environ, "TERM": "xterm-256color", **(env or {})},
        )
        self.output = bytearray()

    def resize(self, rows, columns, notify=True):
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))
        if notify:
            self.process.send_signal(signal.SIGWINCH)

    def send(self, data):
        remaining = memoryview(data)
        while remaining:
            remaining = remaining[os.write(self.master, remaining):]

    def drain(self, duration=0.03):
        end = time.monotonic() + duration
        while time.monotonic() < end:
            readable, _, _ = select.select([self.master], [], [], max(0, end-time.monotonic()))
            if not readable:
                break
            try:
                data = os.read(self.master, 65536)
            except OSError as error:
                if error.errno == errno.EIO:
                    break
                raise
            if not data:
                break
            self.output.extend(data)

    def expect(self, value, timeout=10):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if isinstance(value, Cursor):
                # Inspect the latest completed drawing, including actual ANSI
                # caret placement; do not infer position from selected text.
                frame = bytes(self.output).rsplit(b"\x1b[?25l", 1)[-1]
                pos = re.search(rb"\x1b\[(\d+);(\d+)H\x1b\[\?25h", frame)
                status = re.search(rb"Ln (\d+)/(\d+)", ESCAPE.sub(b"", frame))
                if pos and status:
                    line, total = map(int, status.groups())
                    gutter = max(4, len(str(total))) + 3
                    if (int(pos[2]) == gutter + value.column
                            and (value.line is None or line == value.line)
                            and (value.total is None or total == value.total)):
                        return
            elif isinstance(value, tuple):
                frame = bytes(self.output).rsplit(b"\x1b[?25l", 1)[-1]
                if all(item in ESCAPE.sub(b"", frame) for item in value):
                    return
            elif value in ESCAPE.sub(b"", self.output):
                return
            self.drain(0.01)
            if self.process.poll() is not None:
                break
        carets = re.findall(rb"\x1b\[(\d+);(\d+)H\x1b\[\?25h", self.output)
        raise AssertionError(f"missing {value!r} in {ESCAPE.sub(b'', self.output)[-900:]!r}; caret {carets[-3:]}")
    def fresh(self):
        self.drain()
        self.output.clear()

    def action(self, data, expected):
        self.fresh()
        self.send(data)
        self.expect(expected)

    def close(self):
        try:
            self.process.wait(timeout=10)
        finally:
            self.drain()
        assert self.process.returncode == 0, ESCAPE.sub(b"", self.output)[-500:]
        assert termios.tcgetattr(self.slave) == self.original_modes, "TTY modes not restored"
        assert b"\x1b[?1049l" in self.output, "alternate screen not restored"
        assert b"\x1b[<1u" in self.output, "keyboard mode not popped"
        assert b"\x1b[0 q" in self.output, "cursor style not reset"
        self.dispose()

    def dispose(self):
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()
        os.close(self.master)
        os.close(self.slave)


def normal_edit(binary, directory):
    source = directory / "source.txt"
    original = "alpha βeta\r\nsecond line\r\nthird line\r\n".encode()
    source.write_bytes(original)
    target = directory / "edited.txt"
    companion = directory / "companion.txt"
    companion.write_text("secondary buffer text\n")
    terminal = Terminal(binary, [source, companion])
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.expect("alpha βeta".encode())
        terminal.expect(b"companion.txt")
        assert b"\x1b[48;2;32;36;43m" in terminal.output, "Edu Dark background missing"
        terminal.action(b"\x1b[F", Cursor(11, 1, 4))
        terminal.action(b"XYZ", "alpha βetaXYZ".encode())
        terminal.action(b"\x7f", "alpha βetaXY".encode())
        terminal.action(b"\x1a", "alpha βetaXYZ".encode())
        terminal.action(b"\x19", "alpha βetaXY".encode())
        # Shift+Left selects the last Y, replace it by !.
        terminal.action(b"\x1b[1;2D!", "alpha βetaX!".encode())
        # Click in the second row, at first letter; then type prefix.
        # 1-based x=8 after gutter (seven cells), 1-based y=3.
        terminal.action(b"\x1b[<0;8;3M\x1b[<0;8;3m+", b"+second line")
        terminal.action(b"\r", b"second line")
        terminal.action(b"\x1bOP", b"Classic | Help")
        # Background document must still be rendered while help is visible.
        assert "alpha βetaX!".encode() in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"redo", b"Search: redo")
        terminal.expect(b"Ctrl+y")
        terminal.action(b"\x1b", (b"Classic", b"Ln"))
        # Click the visible status-bar help label (1-based terminal row 24).
        terminal.action(b"\x1b[<0;74;24M\x1b[<0;74;24m", b"Classic | Help")
        terminal.action(b"\x1b", (b"Classic", b"Ln"))
        terminal.fresh()
        terminal.resize(12, 42)
        terminal.expect(b"F1 Help")
        # Save As rebinds the document without changing the source.
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.send(os.fsencode(target) + b"\r")
        terminal.expect(b"Saved")
        expected = "alpha βetaX!\r\n+\r\nsecond line\r\nthird line\r\n".encode()
        assert target.read_bytes() == expected, (target.read_bytes(), expected)
        assert source.read_bytes() == original
        # The original is now a distinct existing target, requiring confirmation.
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.send(os.fsencode(source) + b"\r")
        terminal.expect(b"Replace existing file?")
        terminal.action(b"\x1b", b"F1 Help")
        assert source.read_bytes() == original
        # Ordinary save updates only the rebound path.
        terminal.action(b"X", b"Xsecond line")
        terminal.action(b"\x13", b"Saved")
        assert target.read_bytes() == expected.replace(b"second line", b"Xsecond line")
        assert source.read_bytes() == original
        # Undo from the saved revision is dirty; cancel and then discard.
        terminal.action(b"\x1a", b"second line")
        terminal.action(QUIT_ALL, b"Unsaved edits")
        terminal.action(b"\x1b", b"F1 Help")
        terminal.action(QUIT_ALL, b"Unsaved edits")
        terminal.fresh()
        terminal.send(b"d")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("normal_edit: keyboard, selection, Undo/Redo, mouse, CRLF, F1, resize, overlay/filter, Save As, ordinary save, quit, TTY restore OK")


def start_screen_tutorial(binary, directory):
    for profile, switch, shortcut in [
        (b"Classic", b"", b"Ctrl+: tutorial Enter"),
        (b"EduSel", b"\x1bOS", b":tutorial Enter"),
        (b"Vim", b"\x1bOS\x1bOS", b":tutorial Enter"),
    ]:
        terminal = Terminal(binary, [], (28, 100), cwd=directory)
        try:
            terminal.expect((b"Open file", b"New file", b"Tutorial", b"Change profile"))
            if switch:
                terminal.action(switch, (profile + b"    NORMAL", shortcut))
            else:
                terminal.expect(shortcut)
            terminal.action(b"\t\t\r", (b"[Tutorial]", profile))
            terminal.expect(Cursor(1, 1))
            terminal.action(b"j" if switch else b"\x1b[B", Cursor(1, 2))
            terminal.send(QUIT_ALL if not switch else b":qa\r")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
    print("start_screen_tutorial: all profiles, effective shortcuts, keyboard focus, clean editable tutorial OK")


def empty_window(binary, directory):
    path = directory / "empty-start-open.txt"
    path.write_text("existing document\n")
    for profile, switch, palette in (
        (b"Classic", b"", b"\x1b[58;5u"),
        (b"EduSel    NORMAL", b"\x1bOS", b":"),
        (b"Vim    NORMAL", b"\x1bOS\x1bOS", b":"),
    ):
        terminal = Terminal(binary, [], (28, 100))
        try:
            terminal.expect((b"Classic", b"F1 Help"))
            if switch:
                terminal.action(switch, profile)
            def assert_empty():
                terminal.drain(0.1)
                raw = bytes(terminal.output).rsplit(b"\x1b[?25l", 1)[-1]
                frame = ESCAPE.sub(b"", raw)
                assert b"[New file]" not in frame and b"Ln 1/" not in frame, frame
                assert b"\x1b[?25h" not in raw, raw
            assert_empty()
            terminal.action(b"i", (profile, b"F1 Help"))
            assert_empty()
            terminal.action(palette + b"bn\r", (profile, b"F1 Help"))
            assert_empty()
            terminal.action(palette + b"w\r", b"No active document")
            assert_empty()
            terminal.action(b"\x1bOP", (b" | Help  ", b"Read-only"))
            terminal.action(b":o", (b"Search: :o", b"Open file"))
            terminal.action(b"p", (b"Search: :op", b"Open file"))
            terminal.action(b"\r", (b"Search: :op", b"Read-only"))
            visible = ESCAPE.sub(b"", terminal.output)
            assert b"Command o:" not in visible
            terminal.action(b"\x1b[27u", (profile, b"F1 Help"))
            assert_empty()
            terminal.resize(32, 110)
            terminal.expect((profile, b"F1 Help"))
            assert_empty()
            terminal.action(palette + b"o\t", b"Command o: ")
            terminal.action(os.fsencode(path) + b"\r", b"existing document")
            terminal.expect((profile, b"Ln 1/2"))
            assert b"[New file]" not in ESCAPE.sub(b"", terminal.output)
            terminal.send(palette + b"qa\r")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
    terminal = Terminal(binary, [])
    try:
        terminal.expect(b"F1 Help")
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("empty_window: no buffer/caret at startup; all profiles, global help, resize, open and quit OK")


def new_file(binary, directory):
    target = directory / "new.txt"
    terminal = Terminal(binary, [])
    try:
        terminal.expect(b"F1 Help")
        terminal.action(b"\x1b[58;5unew\r", b"[New file]")
        terminal.action(b"\x1b[200~hello \xf0\x9f\x98\x8a\nworld\x1b[201~", b"world")
        terminal.action(b"\x13", b"Command w: ")
        terminal.send(os.fsencode(target) + b"\r")
        terminal.expect(b"Saved")
        assert target.read_bytes() == "hello 😊\nworld".encode()
        terminal.fresh()
        terminal.send(b"\x11")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("new_file: explicit new document, bracketed UTF-8 paste, Save As, clean exit OK")


def large_preview(binary, directory, rows):
    source = directory / "large.csv"
    # Exactly 79 bytes per physical row. Repeated values keep fixture
    # generation fast; row positions are independently checked in the gutter.
    row = b"00000000,123456.123456,234567.234567,345678.345678,456789.456789,567890.567890\n"
    assert len(row) == 79
    block = row * 100_000
    with source.open("wb") as file:
        for _ in range(rows // 100_000):
            file.write(block)
        file.write(row * (rows % 100_000))
    start = time.monotonic()
    terminal = Terminal(binary, [source, directory / "companion.txt"], (24, 100))
    try:
        terminal.expect(row[:40])
        first_view_ms = (time.monotonic()-start)*1000
        early = b"Opening preview" in terminal.output
        # Send rapid relative movement through actual terminal escape codes.
        # 1000 down arrows from original row zero; no intervening render needed.
        terminal.fresh()
        burst = time.monotonic()
        terminal.send(b"\x1b[B" * 1000)
        terminal.expect(b"1001 00000000", timeout=20)
        burst_ms = (time.monotonic()-burst)*1000
        terminal.expect((b"Classic", b"Ln 1001/"), timeout=60)
        ready_cursor_ms = (time.monotonic()-burst)*1000
        # Rapid scroll via actual SGR mouse events on the prepared buffer.
        terminal.action(b"\x1b[<65;10;10M" * 10, b"00000000")
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print(f"large_preview: rows={rows} first_view_ms={first_view_ms:.3f} preview_before_ready={early} "
          f"burst_1000_ms={burst_ms:.3f} ready_cursor_ms={ready_cursor_ms:.3f} full_ready_and_terminal_restore=true")


def large_early_edit(binary, directory, rows):
    source = directory / "large.csv"
    target = directory / "large-edited.csv"
    terminal = Terminal(binary, [source, directory / "companion.txt"], (24, 100))
    try:
        terminal.expect(b"00000000,123456")
        terminal.send(b"E")
        terminal.expect(b"E00000000,123456", timeout=30)
        accepted_early = b"Early edit" in terminal.output
        terminal.expect((b"Classic", b"Ln 1"), timeout=60)
        terminal.action(b"\x1a", b"1 00000000,123456")
        terminal.action(b"\x19", b"1 E00000000,123456")
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.send(os.fsencode(target) + b"\r")
        terminal.expect("Saving…".encode(), timeout=20)
        terminal.send(b"F")
        terminal.expect(b"EF00000000,123456", timeout=20)
        terminal.expect(b"Saved", timeout=90)
        assert target.stat().st_size == rows * 79 + 1
        with target.open("rb") as file:
            assert file.read(16) == b"E00000000,123456"
        with source.open("rb") as file:
            assert file.read(16) == b"00000000,123456."
        assert source.stat().st_size == rows * 79
        # A newer edit remains dirty after the older snapshot is saved.
        terminal.action(QUIT_ALL, b"Unsaved edits")
        terminal.action(b"\x1b", b"F1 Help")
        terminal.action(b"\x13", b"Saving")
        terminal.expect(b"Saved", timeout=90)
        assert target.stat().st_size == rows * 79 + 2
        # Compare every output byte to the source with the two inserted bytes.
        with source.open("rb") as orig, target.open("rb") as saved:
            assert saved.read(2) == b"EF"
            while chunk := orig.read(4 * 1024 * 1024):
                assert saved.read(len(chunk)) == chunk
            assert not saved.read(1)
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print(f"large_early_edit: rows={rows} early_mode_observed={accepted_early} history_save_as_edit_during_save_and_full_byte_match=true")


def external_changes(binary, directory):
    path = directory / "watched.txt"
    path.write_text("first line\nsecond line\n")
    target = directory / "recovered.txt"
    target.write_text("distinct target\n")
    terminal = Terminal(binary, [path, directory / "companion.txt"], (24, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"\x1b[B", (b"Classic", b"Ln 2"))
        terminal.fresh()
        path.write_text("external A\nsecond line\n")
        terminal.expect(b"Reloaded external change")
        terminal.expect(b"external A")
        terminal.expect((b"Classic", b"Ln 2"))
        # Same length replaced by rename.
        other = directory / "replacement.txt"
        other.write_text("external B\nsecond line\n")
        terminal.fresh()
        os.replace(other, path)
        terminal.expect(b"external B")
        terminal.expect(b"Reloaded external change")
        terminal.fresh()
        path.unlink()
        terminal.expect(b"File removed; text retained")
        terminal.expect(b"external B")
        terminal.action(QUIT_ALL, b"only local text remains")
        terminal.action(b"\x1b", b"F1 Help")
        terminal.fresh()
        path.write_text("external C\nsecond line\n")
        terminal.expect(b"external C")
        terminal.expect(b"Reloaded external change")
        terminal.action(b"L", b"Lsecond line")
        terminal.fresh()
        path.write_text("external D\nsecond line\n")
        terminal.expect(b"Disk conflict")
        terminal.expect(b"Lsecond line")
        terminal.action(b"\x13", b"Save failed")
        assert path.read_text() == "external D\nsecond line\n"
        # Confirm overwrite of a distinct existing destination.
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.send(os.fsencode(target) + b"\r")
        terminal.expect(b"Replace existing file?")
        assert target.read_text() == "distinct target\n"
        target.write_text("changed after confirmation\n")
        terminal.action(b"y", b"Save failed")
        assert target.read_text() == "changed after confirmation\n"
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.send(os.fsencode(target) + b"\r")
        terminal.expect(b"Replace existing file?")
        terminal.action(b"y", b"Saved")
        assert target.read_text() == "external C\nLsecond line\n"
        assert path.read_text() == "external D\nsecond line\n"
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("external_changes: in-place reload, rename, delete, reappear, dirty conflict, checked overwrite, rebind OK")


def callers(binary, directory):
    import shutil
    import importlib.util
    git = shutil.which("git")
    if git:
        repo = directory / "caller-git"
        repo.mkdir()
        subprocess.run([git, "init", "-q", str(repo)], check=True)
        for key, value in [("user.name", "Edutor tests"), ("user.email", "test@example.invalid")]:
            subprocess.run([git, "-C", str(repo), "config", key, value], check=True)
        terminal = Terminal(git, ["-C", repo, "commit", "--allow-empty"], env={"GIT_EDITOR": str(binary)})
        try:
            terminal.expect((b"Classic", b"Ln 1"))
            terminal.action(b"Edutor Git test", b"Edutor Git test")
            terminal.action(b"\x13", b"Saved")
            terminal.fresh()
            terminal.send(b"\x11")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
        subject = subprocess.check_output([git, "-C", str(repo), "log", "-1", "--format=%s"])
        assert subject.strip() == b"Edutor Git test"
        print("caller_git: real git commit with Edutor, saved message OK")
    else:
        print("caller_git: SKIPPED (git unavailable)")
    if importlib.util.find_spec("IPython"):
        path = directory / "caller.py"
        path.write_text("value = 1\n")
        terminal = Terminal(sys.executable, ["-m", "IPython", "--simple-prompt", "-c", f"%ed -x {path}"],
                            env={"EDITOR": str(binary), "IPYTHONDIR": str(directory / "ipython")})
        try:
            terminal.expect((b"Classic", b"Ln 1"), timeout=20)
            terminal.action(b"\t", b"    value = 1")
            terminal.action(b"\x13", b"Saved")
            terminal.fresh()
            terminal.send(b"\x11")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
        assert path.read_bytes() == b"\tvalue = 1\n"
        print("caller_ipython: real %ed -x, same Classic behavior and literal Tab OK")
    else:
        print("caller_ipython: SKIPPED (IPython unavailable)")



def profiles_and_buffers(binary, directory):
    first = directory / "profile-a.txt"
    second = directory / "profile-b.txt"
    first.write_text("alpha beta gamma\nsecond row\nthird row\n")
    second.write_text("one two three\nlast row\n")
    terminal = Terminal(binary, [first, second], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.expect(b"profile-b.txt")
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"g", b"Select to first nonblank character")
        terminal.action(b"\x1b", b"EduSel    NORMAL")
        terminal.action(b"\x1bOP", b"EduSel | Help")
        terminal.action(b"Undo", b"Search: Undo")
        terminal.expect(b"Undo")
        terminal.action(b"\x1b", b"EduSel    NORMAL")
        terminal.action(b"xd", b"1 second row")
        terminal.action(b"u", b"1 alpha beta gamma")
        terminal.action(b"\x1b", b"EduSel    NORMAL")
        terminal.action(b"1ggiH\x1b", b"Halpha beta gamma")
        terminal.action(b"gn", b"one two three")
        terminal.action(b"\x1bOS", b"Vim    NORMAL")
        terminal.action(b"dd", b"1 last row")
        terminal.action(b"u", b"1 one two three")
        terminal.action(b"dw", b"1 two three")
        terminal.action(b"u", b"1 one two three")
        terminal.action(b"vld", b"1 e two three")
        terminal.action(b":w\r", b"Saved")
        assert second.read_text() == "e two three\nlast row\n"
        terminal.action(b":bp\r", b"Halpha beta gamma")
        terminal.action(b"\x1bOS", (b"Classic", b"Ln"))
        terminal.action(b"\x1a", b"1 alpha beta gamma")
        terminal.action(b"\x19", b"1 Halpha beta gamma")
        # Save As cannot overwrite a file open in the second buffer.
        terminal.action(b"\x1b[58;5u", b"Command: ")
        terminal.action(b"w " + os.fsencode(second) + b"\r", b"Target already open")
        assert second.read_text() == "e two three\nlast row\n"
        terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        terminal.action(b"\x13", b"Saved")
        assert first.read_text() == "Halpha beta gamma\nsecond row\nthird row\n"
        # Watch the inactive file, then switch to it by clicking its tab.
        terminal.fresh()
        second.write_text("external buffer\nlast row\n")
        terminal.drain(1)
        terminal.action(b"\x1b[<0;27;1M\x1b[<0;27;1m", b"external buffer")
        terminal.action(b"\x10", b"Halpha beta gamma")
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("profiles_and_buffers: two startup buffers, F4, grouped prefix/help, EduSel and Vim edits, independent history, palette save, duplicate target guard, inactive reload, mouse tab and quit OK")


def dirty_buffers(binary, directory):
    first = directory / "dirty-a.txt"
    second = directory / "dirty-b.txt"
    first.write_text("first\n")
    second.write_text("second\n")
    terminal = Terminal(binary, [first, second], (24, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"A", b"Afirst")
        terminal.action(b"\x0e", b"second")
        terminal.action(b"B", b"Bsecond")
        terminal.action(QUIT_ALL, b"Unsaved edits")
        terminal.action(b"d", b"Afirst")
        terminal.action(b"\x1b", (b"Classic", b"Ln"))
        terminal.action(b"\x0e", b"Bsecond")
        terminal.action(QUIT_ALL, b"Unsaved edits")
        terminal.action(b"s", b"Afirst")
        terminal.expect(b"Unsaved edits")
        terminal.fresh()
        terminal.send(b"d")
        terminal.close()
        assert first.read_text() == "first\n"
        assert second.read_text() == "Bsecond\n"
    except BaseException:
        terminal.dispose()
        raise
    print("dirty_buffers: all modified buffers prompted, Cancel retains both, selective Save/Discard OK")



def keyboard_and_presentation(binary, directory):
    first = directory / "keyboard-a.txt"
    second = directory / "keyboard-b.txt"
    target = directory / "keyboard-saved.txt"
    first.write_text("alpha beta gamma\nsecond row\n")
    second.write_text("other buffer\n")
    terminal = Terminal(binary, [first, second], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        assert b"\x1b[>15u" in terminal.output, "extended keyboard request absent"
        assert b"\x1b[38;2;169;170;146m" + "›keyboard-a.txt".encode() in terminal.output
        assert b"\x1b[38;2;149;131;155m keyboard-b.txt" in terminal.output
        assert b"\x1b[6 q" in terminal.output, "Classic insertion cursor absent"

        # Kitty standalone left Ctrl, with a press and a release.
        terminal.action(b"\x1b[57442;5:1u", b"Hold Ctrl, press a listed shortcut")
        assert b"Hold Ctrl, press a listed shortcut" in ESCAPE.sub(b"", terminal.output)
        terminal.expect(b"Ctrl+Shift+s")
        terminal.expect(b"Ctrl+Right")
        terminal.action(b"\x1b[57442;1:3u", (b"Classic", b"Ln 1"))
        terminal.drain(0.35)
        assert b"Hold Ctrl, press a listed shortcut" not in ESCAPE.sub(b"", terminal.output)
        # Right Ctrl quick press and release should not open a delayed menu.
        terminal.fresh()
        terminal.send(b"\x1b[57448;5:1u\x1b[57448;1:3u")
        terminal.drain(0.4)
        assert b"Hold Ctrl, press a listed shortcut" not in ESCAPE.sub(b"", terminal.output)
        # Prefix remains usable while Ctrl is physically held, without waiting.
        terminal.action(b"\x1b[57442;5:1u\x1b[110;5u\x1b[57442;1:3u", b"other buffer")
        terminal.action(b"\x10", b"alpha beta gamma")

        # Actual Ctrl+A is a search inside Help, and acts only after Esc.
        terminal.action(b"\x1bOP", b"Classic | Help")
        assert b"\x1b[38;2;161;163;139m" in terminal.output, "olive heading absent"
        terminal.action(b"select all", b"Search: select all")
        terminal.expect(b"Ctrl+a")
        terminal.action(b"\x01", b"Search: Ctrl+a")
        terminal.action(b"\r", b"Search: Ctrl+a")
        terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        terminal.action(b"\x01", (b"Classic", b"Ln"))
        terminal.action(b"REPLACED", b"1 REPLACED")
        terminal.action(b"\x1a" * 8, b"alpha beta gamma")
        # No F2 shortcut; save-as available with both actual shifted encodings.
        terminal.fresh()
        terminal.send(b"\x1bOQ")
        terminal.drain(0.35)
        assert b"Command w:" not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"\x1b[115;6u", b"Command w: ")
        terminal.action(b"\x1b", (b"Classic", b"Ln"))
        terminal.action(b"\x1bOP", b"Classic | Help")
        terminal.action(b"save as", b"Search: save as")
        terminal.action(b"\x1b[115:83;6u", b"Search: Ctrl+Shift+s")
        terminal.action(b"\x1b[27u", b"Classic")
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.send(os.fsencode(target) + b"\r")
        terminal.expect(b"Saved")
        assert target.read_text() == first.read_text()
        # Actual Kitty colon forms, plus unshifted semicolon must not trigger.
        for event in (b"\x1b[59:58;6u", b"\x1b[59;6u", b"\x1b[58;5u"):
            terminal.action(event, b"Command: ")
            terminal.action(b"\x1b", (b"Classic", b"Ln"))
            terminal.action(b"\x1bOP", b"Classic | Help")
            terminal.action(event, b"Search: Ctrl+:")
            terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        terminal.fresh()
        terminal.send(b"\x1b[59;5u")
        terminal.drain(0.35)
        assert b"Command: " not in ESCAPE.sub(b"", terminal.output)
        # F3 must not open the palette in the editor or in Help.
        terminal.fresh()
        terminal.send(b"\x1bOR")
        terminal.drain(0.35)
        assert b"Command: " not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"\x1bOP", b"Classic | Help")
        terminal.fresh()
        terminal.send(b"\x1bOR")
        terminal.drain(0.35)
        assert b"Command: " not in ESCAPE.sub(b"", terminal.output)
        # Bare colon stays search text; palette access is independent.
        terminal.action(b"\x1b[3~:", b"Search: :")
        terminal.action(b"\x1b[27u", b"Classic")
        terminal.action(b"\x1b[58;5u", b"Command: ")
        terminal.action(b"w " + os.fsencode(directory / "fallback-save.txt") + b"\r", b"Saved")
        assert (directory / "fallback-save.txt").read_bytes() == target.read_bytes()
        # Disable and reenable hold hints, no accidental delayed popup.
        terminal.action(b"\x1b[58;5uset hints off\r", b"Hints off")
        terminal.fresh()
        terminal.send(b"\x1b[57442;5:1u")
        terminal.drain(0.4)
        assert b"Hold Ctrl, press a listed shortcut" not in ESCAPE.sub(b"", terminal.output)
        terminal.send(b"\x1b[57442;1:3u")
        terminal.action(b"\x1b[58;5uset hints on\r", b"Hints on")
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        assert b"\x1b[38;2;198;200;168m\x1b[48;2;48;54;64mNORMAL" in terminal.output
        assert b"\x1b[2 q" in terminal.output
        assert b"\x1b]12;#B8AD8F\x1b\\" in terminal.output
        terminal.action(b"g", b"Select to first nonblank character")
        # Actual menu order is by the shortcut, independent of descriptions.
        visible = ESCAPE.sub(b"", terminal.output)
        positions = [visible.rfind(name) for name in (
            b"Select lines to end of document", b"Select lines to beginning of document", b"Select to line start", b"Select to line end",
            b"Switch to next buffer", b"Switch to previous buffer", b"Select to first nonblank character")]
        assert all(p >= 0 for p in positions) and positions == sorted(positions), positions
        terminal.action(b"\x1b", b"EduSel    NORMAL")
        terminal.action(b"i", b"EduSel    INSERT")
        assert b"\x1b[38;2;162;201;224m\x1b[48;2;48;54;64mINSERT" in terminal.output
        assert b"\x1b[6 q" in terminal.output
        assert b"\x1b]112\x1b\\" in terminal.output
        # Release does not type twice; extended shifted letter types correctly.
        terminal.action(b"\x1b[97:65;2u\x1b[97:65;2:3u", b"Aalpha beta gamma")
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b"\x1bOS", b"Vim    NORMAL")
        assert b"\x1b[2 q" in terminal.output
        terminal.action(b"i", b"Vim    INSERT")
        assert b"\x1b[6 q" in terminal.output
        terminal.action(b"\x1b[27u", b"Vim    NORMAL")
        terminal.action(b":qa\r", b"Unsaved edits")
        terminal.fresh()
        terminal.send(b"d")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("keyboard_and_presentation: extended/legacy decoding, left/right Ctrl press/release, quick chords, read-only F1 search, F2/F3 absent, both Save As encodings, three colon encodings, hints toggle, sorted g popup, RGB tab/section/mode colors, cursor shapes and cleanup OK")



def buffer_commands_and_numpad(binary, directory):
    first = directory / "commands-a.txt"
    second = directory / "commands-b.txt"
    third = directory / "commands-c.txt"
    target = directory / "commands-new.txt"
    first.write_bytes(b"abc\r\nsecond word\r\nthird\r\n")
    second.write_text("other\n")
    third.write_text("third-file\n")
    terminal = Terminal(binary, [first, second], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        # Keypad navigation is normalized to the corresponding main key.
        terminal.action(b"\x1b[57420u", (b"Classic", b"Ln 2"))
        terminal.action(b"\x1b[57423u", Cursor(1))
        terminal.action(b"\x1b[57424u", Cursor(12))
        terminal.action(b"\x1b[57419u", (b"Classic", b"Ln 1"))
        terminal.action(b"\x1b[57405u", b"abc6")
        terminal.action(b"\x1a", b"1 abc")
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"1gg", (b"EduSel    NORMAL", b"Ln 1"))
        terminal.action(b"\x1b[57401uxd", b"1 third")
        terminal.action(b"u", b"1 abc")
        terminal.action(b"\x1bOS", b"Vim    NORMAL")
        terminal.action(b"gg$", Cursor(3))
        terminal.action(b"a!\x1b", b"abc!")
        terminal.action(b"l", Cursor(4))  # cannot cross CRLF
        terminal.action(b"0h", Cursor(1))
        terminal.action(b"X", b"1 abc!")
        terminal.action(b"2dw", b"1 ")  # next line remains intact
        terminal.action(b":w\r", b"Saved")
        assert first.read_bytes() == b"\r\nsecond word\r\nthird\r\n"
        terminal.action(b"G", b"Ln 3/4")
        # Last visible line (not the empty line after final LF).
        terminal.action(b"gg", b"Ln 1")
        terminal.action(b":o " + os.fsencode(third) + b"\r", b"third-file")
        terminal.action(b":o " + os.fsencode(first) + b"\r", b"second word")
        terminal.action(b":new\r", b"[New file]")
        terminal.action(b"iNEW\x1b", b"1 NEW")
        terminal.action(b":w " + os.fsencode(target) + b"\r", b"Saved")
        assert target.read_text() == "NEW"
        terminal.action(b":q\r", b"third-file")
        # close only one dirty buffer; other buffers stay available.
        terminal.action(b"ggiZ\x1b", b"Zthird-file")
        terminal.action(b":q\r", b"Unsaved edits")
        terminal.action(b"\x1b", b"Vim    NORMAL")
        terminal.action(b":q\r", b"Unsaved edits")
        terminal.action(b"d", b"other")
        terminal.action(b":set profile classic\r", (b"Classic", b"Ln"))
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("buffer_commands_and_numpad: actual keypad arrows/Home/End/number/count, line-local Vim movement/append/delete, G, open/reuse/new/direct Save As/close/cancel/discard/profile command OK")


def counted_lines_and_close(binary, directory):
    companion = directory / "line-companion.txt"
    companion.write_bytes(b"untouched\n")
    original = b"".join(f"line-{n}\r\n".encode() for n in range(1, 13))
    after_five = b"".join(f"line-{n}\r\n".encode() for n in range(6, 13))
    # Every profile uses the same core selection/deletion and count operations.
    profiles = [
        ("classic-ctrl-count", b"", b"\x1b[53;5u\x1b[B\x1b[3~", b"\x1b[53;5u\x0b", b"\x1a", b"\x13"),
        ("classic-portable-count", b"", b"\x15" + b"5\x1b[B\x1b[3~", b"\x15" + b"5\x0b", b"\x1a", b"\x13"),
        ("edusel", b"\x1bOS", b"5xd", b"5xd", b"u", b":w\r"),
        ("vim", b"\x1bOS\x1bOS", b"5dd", b"5dd", b"u", b":w\r"),
    ]
    for name, profile, select_delete, delete, undo, save in profiles:
        path = directory / f"{name}.txt"
        path.write_bytes(original)
        terminal = Terminal(binary, [path, companion], (28, 100))
        try:
            terminal.expect((b"Classic", b"Ln 1"))
            if profile:
                terminal.action(profile, b"EduSel    NORMAL" if name == "edusel" else b"Vim    NORMAL")
            terminal.action(select_delete, b"1 line-6")
            terminal.action(save, b"Saved")
            assert path.read_bytes() == after_five, name
            terminal.action(undo, b"1 line-1")
            # Undo restores the previous selection as well as text. Reset to
            # the same initial caret before comparing counted line deletion.
            terminal.action(b"\x1b[1;5H", b"Ln 1")
            terminal.action(delete, b"1 line-6")
            terminal.action(save, b"Saved")
            assert path.read_bytes() == after_five, name
            # Close via palette (shared operation); companion remains visible.
            terminal.action(b"\x1b[58;5uq\r" if not profile else b":q\r", b"1 untouched")
            terminal.fresh()
            terminal.send(b"\x11" if not profile else b":q\r")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
    print("counted_lines: Classic enhanced and portable counts, EduSel 5xd, Vim 5dd; identical saved bytes, undo, direct line deletion and close OK")

    path = directory / "repeated-lines.txt"
    path.write_bytes(original)
    terminal = Terminal(binary, [path, companion], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        # Plain digits remain literal, and an escaped count does not leak.
        terminal.action(b"57", b"57line-1")
        terminal.action(b"\x1a\x1a", b"1 line-1")
        terminal.action(b"\x15" + b"5", b"Count: 5")
        terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        # Paste is normal editing, not a way to leave a latent count.
        terminal.action(b"\x15" + b"5\x1b[200~PASTE\x1b[201~", b"PASTEline-1")
        terminal.action(b"\x1a", b"1 line-1")
        # Three Shift+Down presses extend the same whole-line selection.
        terminal.action(b"\x1b[1;2B" * 3 + b"\x1b[3~", b"1 line-4")
        # One discrete Ctrl+k press plus repeat events. Only one line deleted.
        terminal.action(b"\x1b[107;5:1u\x1b[107;5:2u" +
                        b"\x1b[107;5:2u" * 10, b"1 line-5")
        terminal.action(b"\x13", b"Saved")
        assert path.read_bytes() == b"".join(f"line-{n}\r\n".encode() for n in range(5, 13))
        # Unassigned Ctrl+x is not a destructive line command.
        terminal.fresh()
        terminal.send(b"\x18" + b"\x1b[120;5:2u" * 5)
        terminal.drain(0.2)
        terminal.action(b"\x13", b"Already saved")
        assert path.read_bytes().startswith(b"line-5\r\n")
        # A dirty close asks only about this document; Cancel retains it.
        terminal.action(b"Z", b"Zline-5")
        terminal.action(b"\x11", b"Unsaved edits")
        terminal.action(b"\x1b[27u", b"Zline-5")
        terminal.action(b"\x11", b"Unsaved edits")
        terminal.action(b"s", b"1 untouched")
        assert path.read_bytes().startswith(b"Zline-5\r\n")
        assert companion.read_bytes() == b"untouched\n"
        terminal.fresh()
        terminal.send(b"\x11")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise

    # Clean close without prompting. Repeat events must not close the next tab.
    terminal = Terminal(binary, [path, companion], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"\x1b[113;5:1u" + b"\x1b[113;5:2u" * 5, b"1 untouched")
        assert terminal.process.poll() is None
        terminal.fresh()
        terminal.send(b"\x11")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("repeated_lines_and_close: literal digits, count cancel, held Ctrl, repeated selection, repeat-safe delete, Ctrl+x unassigned, dirty cancel/save, clean immediate close and repeat-safe Ctrl+q OK")


def edusel_line_boundary_selection(binary, directory):
    original = b"one\r\ntwo\r\nthree\r\nfour\r\nlast"
    companion = directory / "boundary-companion.txt"
    companion.write_bytes(b"untouched\n")
    for name, sequence, expected in [
        ("ge", b"2gglged", b"one\r\n"),
        ("gg", b"3gg2lggd", b"four\r\nlast"),
        ("xge", b"2ggxged", b"one\r\n"),
        ("xgg", b"3ggxggd", b"four\r\nlast"),
        ("2Xgg", b"3gg2Xggd", b"four\r\nlast"),
        ("counted-xge", b"2gg2xged", b"one\r\n"),
    ]:
        path = directory / f"boundary-{name}.txt"
        path.write_bytes(original)
        terminal = Terminal(binary, [path, companion], (28, 100))
        try:
            terminal.expect((b"Classic", b"Ln 1"))
            terminal.action(b"\x1bOS", b"EduSel    NORMAL")
            terminal.action(sequence, (b"1 " + expected.splitlines()[0], b"/2"))
            terminal.action(b":w\r", b"Saved")
            assert path.read_bytes() == expected, name
            terminal.action(b"u", b"1 one")
            terminal.action(b":w\r", b"Saved")
            assert path.read_bytes() == original, name
            terminal.fresh()
            terminal.send(b":qa\r")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
    print("edusel_line_boundary_selection: x/X, counts, gg/ge, exact saved bytes and undo OK")


def edusel_horizontal_selection(binary, directory):
    original = b"abcdef\r\nuvwxyz\r\n"
    path = directory / "edusel-horizontal.txt"
    companion = directory / "edusel-horizontal-companion.txt"
    companion.write_bytes(b"untouched\n")
    for sequence, expected in [
        (b"lld", b"def\r\nuvwxyz\r\n"),
        (b"2ld", b"def\r\nuvwxyz\r\n"),
        (b"3lhd", b"abef\r\nuvwxyz\r\n"),
        (b"3l\x1b[27ud", b"abcef\r\nuvwxyz\r\n"),
        (b"2ljd", b"abcdef\r\nuvxyz\r\n"),
        (b"3l\x1b[Dd", b"abdef\r\nuvwxyz\r\n"),
    ]:
        path.write_bytes(original)
        terminal = Terminal(binary, [path, companion], (28, 100))
        try:
            terminal.expect((b"Classic", b"Ln 1"))
            terminal.action(b"\x1bOS", b"EduSel    NORMAL")
            terminal.send(sequence + b":w\r")
            terminal.expect(b"Saved")
            assert path.read_bytes() == expected, sequence
            terminal.action(b"u", b"abcdef")
            terminal.action(b":w\r", b"Saved")
            assert path.read_bytes() == original, sequence
            terminal.send(b":qa\r")
            terminal.close()
        except BaseException:
            terminal.dispose()
            raise
    print("edusel_horizontal_selection: repeated, counted, reversed and cancelled selections, pure vertical and arrow movement, exact saved bytes and undo OK")


def edusel_word_regressions(binary, directory):
    companion = directory / "edusel-companion.txt"
    companion.write_text("other\n")
    path = directory / "edusel-words.txt"
    # Exact reported gl Esc b b scenario, plus forward and end-of-word
    # selections on real text. Compare persisted contents, not only status.
    original = b"Open it together with editor-test.py to exercise independent buffers.\r\n" + b"alpha beta gamma\r\n" + b"alpha  beta   gamma\r\n" + b"ab-cd  ef-gh\r\n" + b"line\r\n" * 7
    path.write_bytes(original)
    terminal = Terminal(binary, [path, companion], (28, 110))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"gl\x1b[27ubb", Cursor(50, 1, 12))
        terminal.action(b"d", b"exercise buffers.")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original.replace(b"independent ", b"", 1)
        terminal.action(b"u", b"independent buffers.")
        terminal.action(b"1ggw", Cursor(5, 1, 12))
        terminal.drain()
        # 12 lines -> seven-cell gutter: fifth byte is the visible space.
        cursor_positions = re.findall(rb"\x1b\[(\d+);(\d+)H\x1b\[\?25h", terminal.output)
        assert cursor_positions[-1] == (b"2", b"12"), cursor_positions[-1]
        terminal.action(b"w", Cursor(8, 1, 12))
        terminal.action(b"d", b"Open together")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original.replace(b"Open it ", b"Open ", 1)
        terminal.action(b"u", b"Open it together")
        terminal.action(b"1gge", Cursor(4, 1, 12))
        terminal.action(b"e", Cursor(7, 1, 12))
        terminal.action(b"d", b"Open  together")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original.replace(b"Open it ", b"Open  ", 1)
        terminal.action(b"u", b"Open it together")
        terminal.action(b"3gg", Cursor(1, 3, 12))
        terminal.action(b"2w", Cursor(14, 3, 12))
        terminal.action(b"d", b"3 gamma")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original.replace(b"alpha  beta   gamma", b"gamma", 1)
        terminal.action(b"u", b"alpha  beta   gamma")
        terminal.action(b"4ggW", Cursor(7, 4, 12))
        terminal.action(b"E", Cursor(12, 4, 12))
        terminal.action(b"B", Cursor(8, 4, 12))
        terminal.action(b"B", Cursor(1, 4, 12))
        terminal.action(b"d", b"4 ef-gh")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original.replace(b"ab-cd  ", b"", 1)
        terminal.action(b"u", b"ab-cd  ef-gh")
        terminal.action(b"10gg", Cursor(1, 10, 12))
        terminal.drain()
        assert b"g: press" not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"3gg", Cursor(1, 3, 12))
        terminal.action(b"1gg", Cursor(1, 1, 12))
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original
        terminal.fresh()
        terminal.send(b":qa\r")
        terminal.close()
    except BaseException:
        if terminal.process.poll() is None:
            terminal.dispose()
        raise
    print("edusel_word_regressions: reported gl Esc b b, exact saved bytes after b/w/e/W/B/E, repeated motions, counts, CRLF and 10gg verified")



def navigation_regressions(binary, directory):
    path = directory / "navigation.txt"
    companion = directory / "line-companion.txt"
    companion.write_bytes(b"untouched\n")
    original = b"alpha beta gamma\r\n    second long row\r\n\r\nparagraph next\r\nlast row\r\n\r\nfinal paragraph\r\n"
    path.write_bytes(original)
    terminal = Terminal(binary, [path, companion], (28, 100), env={"KITTY_WINDOW_ID": "1"})
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        assert b"\x1b]1337;SetUserVar=edutor_active=MQ==\x07" in terminal.output
        terminal.action(b"\x07", b"Go to line: ")
        terminal.action(b"0\r", b"Enter a positive line number")
        terminal.action(b"\x7f4\r", Cursor(1, 4, 8))
        terminal.action(b"\x07" + b"2\r", Cursor(1, 2, 8))
        terminal.action(b"\x05", b"Select to first nonblank character")
        assert b"Go to line start" not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"s", Cursor(4, 2, 8))
        # s now selects indentation directly, no uppercase H continuation.
        terminal.action(b"\x1b[3~", b"2 second long row")
        terminal.action(b"\x1a", b"    second long row")
        terminal.action(b"\x1b[27u", Cursor(5, 2, 8))
        terminal.action(b"\x07" + b"4\r", Cursor(1, 4, 8))
        terminal.action(b"\x1b[53;5u\x07", Cursor(1, 5, 8))
        terminal.action(b"\x1b[1;5A", Cursor(1, 1, 8))
        terminal.action(b"\x1b[57420;5u", Cursor(1, 8, 8))
        terminal.action(b"\x1b[57419;5u", Cursor(1, 1, 8))
        terminal.action(b"\x05l", Cursor(16, 1, 8))
        terminal.action(b"\x05h", Cursor(1, 1, 8))
        terminal.action(b"\x05l", Cursor(16, 1, 8))
        terminal.action(b"\x1b[3~", b"1 ")
        terminal.action(b"\x1a", b"alpha beta gamma")
        terminal.action(b"\x05s", Cursor(1, 1, 8))
        terminal.action(b"\x05\x1b[108;5u", Cursor(16, 1, 8))
        terminal.action(b"\x1b[27u", Cursor(16, 1, 8))
        terminal.action(b"\x1b[1;5H", Cursor(1, 1, 8))
        terminal.action(b"\x1b[57418;5u", Cursor(6, 1, 8))
        terminal.action(b"\x1b[3~", b"1 beta gamma")
        terminal.action(b"\x1a", b"alpha beta gamma")
        terminal.action(b"\x1b[1;5H", Cursor(1, 1, 8))
        terminal.action(b"\x1b[57418;5u\x1b[27u\x1b[C", Cursor(7, 1, 8))
        terminal.action(b"\x1b[57417;2u", Cursor(6, 1, 8))
        terminal.action(b"\x1b[3~", b"alphabeta gamma")
        terminal.action(b"\x1a", b"alpha beta gamma")
        terminal.action(b"\x0e", b"1 untouched")
        terminal.action(b"\x10", b"alpha beta gamma")
        terminal.action(b"\x1b[110:78;6u", b"[New file]")
        terminal.action(b"\x11", b"1 untouched")
        terminal.action(b"\x10", b"alpha beta gamma")
        terminal.action(b"\x1bOP", b"Classic | Help")
        terminal.action(b"quit editor", b"Ctrl+: qa")
        terminal.action(b"\x1b", (b"Classic", b"Ln"))
        terminal.action(b"\x1bOP", b"Classic | Help")
        terminal.action(b"absolute line", b"count then Ctrl+g")
        terminal.expect(b"Go to absolute line N")
        terminal.action(b"\x1b", (b"Classic", b"Ln"))
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"1gg3l", Cursor(4, 1, 8))
        terminal.action(b"j", Cursor(4, 2, 8))
        terminal.action(b"2j", Cursor(1, 4, 8))
        terminal.action(b"2k", Cursor(1, 2, 8))
        terminal.action(b"5gg", Cursor(1, 5, 8))
        terminal.action(b"1ggw", Cursor(6, 1, 8))
        terminal.action(b"w", Cursor(11, 1, 8))
        terminal.action(b"b", Cursor(7, 1, 8))
        terminal.action(b"1ggfm", Cursor(14, 1, 8))
        terminal.action(b"fm", Cursor(15, 1, 8))
        terminal.action(b"1ggtm", Cursor(13, 1, 8))
        terminal.action(b"1gggl", Cursor(16, 1, 8))
        terminal.drain()
        # Real terminal block cursor: line 2, column 23 (gutter + 16th glyph).
        cursor_positions = re.findall(rb"\x1b\[(\d+);(\d+)H\x1b\[\?25h", terminal.output)
        assert cursor_positions[-1] == (b"2", b"23"), cursor_positions[-1]
        terminal.action(b"d", b"1 ")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original[len(b"alpha beta gamma"):]
        terminal.action(b"u", b"alpha beta gamma")
        terminal.action(b"1gge\x1b[27u", Cursor(5, 1, 8))
        terminal.action(b"gld", b"1 alph")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == b"alph" + original[len(b"alpha beta gamma"):]
        terminal.fresh()
        terminal.send(b":qa\r")
        terminal.close()
        assert b"\x1b]1337;SetUserVar=edutor_active\x07" in terminal.output
    except BaseException:
        if terminal.process.poll() is None:
            terminal.dispose()
        raise
    print("navigation_regressions: Kitty enter/exit marker, counts/goto, Ctrl/Shift arrows and keypad, buffers/new/close, Classic help, EduSel j/k counts, inclusive word/find/gl cursor, exact CRLF preservation and deletion OK")


def till_and_save_dialogs(binary, directory):
    path = directory / "till-table.txt"
    companion = directory / "till-companion.txt"
    target = directory / "new name.txt"
    original = b"| ST01 | 244.12 | 244.00 | 0.12 |\r\n"
    path.write_bytes(original)
    companion.write_bytes(b"second\n")
    terminal = Terminal(binary, [path, companion], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"1ggt2", Cursor(9))
        terminal.action(b"t2", Cursor(14))
        terminal.action(b"t2", Cursor(18))
        terminal.action(b"d", b"| ST01 | 244.1244.00")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original[:14] + original[18:]
        terminal.action(b"u", b"| ST01 | 244.12")
        terminal.action(b":w\r", b"Saved")
        assert path.read_bytes() == original
        # A clean :w is not a quit decision and does not rewrite the file.
        stamp = path.stat().st_mtime_ns
        terminal.action(b":w\r", b"Already saved")
        assert path.stat().st_mtime_ns == stamp
        assert b"Unsaved edits" not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b":w", b"Save all files and quit editor")
        visible = ESCAPE.sub(b"", terminal.output)
        for label in (b"Save As", b"wq", b"wqa", b"Tab/", b"Enter: run", b"Esc: cancel"):
            assert label in visible, label
        for label in (b"Open new file", b"Set configuration"):
            assert label in visible, label
        assert b"Select N whole lines" not in visible
        terminal.action(b" abc", b"Command w: abc")
        assert b"\x1b[48;2;23;27;32m\x1b[38;2;194;201;212mabc" in terminal.output
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b":w\t", b"Command w: ")
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b":w " + os.fsencode(target) + b"\r", b"Saved")
        assert target.read_bytes() == path.read_bytes() == original
        # Clean and modified save-and-close, with a different buffer remaining.
        terminal.action(b"1ggiX\x1b[27u", b"X| ST01")
        terminal.action(b":wq\r", b"1 second")
        assert target.read_bytes() == b"X" + original
        terminal.action(b"iY\x1b[27u", b"Ysecond")
        terminal.action(b":q\r", b"save   discard   cancel (Esc)")
        assert b"\x1b[1ms\x1b[22m" in terminal.output
        for letter in (b"s", b"d", b"c"):
            assert b"\x1b[38;2;224;161;160m\x1b[1m" + letter + b"\x1b[22m\x1b[38;2;170;179;192m" in terminal.output
        terminal.action(b"c", b"Ysecond")
        terminal.fresh()
        terminal.send(b":wqa\r")
        terminal.close()
        assert companion.read_bytes() == b"Ysecond\n"
    except BaseException:
        terminal.dispose()
        raise

    # wqa must save all dirty documents, without showing a discard prompt.
    first = directory / "save-all-first.txt"
    second = directory / "save-all-second.txt"
    first.write_bytes(b"first\n")
    second.write_bytes(b"second\n")
    terminal = Terminal(binary, [first, second], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln"))
        terminal.action(b"A", b"Afirst")
        terminal.action(b"\x0e", b"second")
        terminal.action(b"B", b"Bsecond")
        terminal.action(b"\x1bOP", b"Classic | Help")
        terminal.action(b":", b"Search: :")
        terminal.action(b"\x1b[27u", b"Classic")
        terminal.action(b"\x1b[58;5u", b"Command: ")
        terminal.fresh()
        terminal.send(b"wqa\r")
        terminal.close()
        assert first.read_bytes() == b"Afirst\n"
        assert second.read_bytes() == b"Bsecond\n"
        assert b"Unsaved edits" not in ESCAPE.sub(b"", terminal.output)
    except BaseException:
        terminal.dispose()
        raise

    # Save-all failure after the first successful save retains both buffers.
    terminal = Terminal(binary, [first, second], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln"))
        terminal.action(b"X", b"XAfirst")
        terminal.action(b"\x0e", b"Bsecond")
        terminal.action(b"Y", b"YBsecond")
        terminal.fresh()
        second.write_bytes(b"external\n")
        terminal.expect(b"Disk conflict")
        terminal.action(b"\x10", b"XAfirst")
        terminal.action(b"\x1b[58;5uwqa\r", b"Save failed")
        assert first.read_bytes() == b"XAfirst\n"
        assert second.read_bytes() == b"external\n"
        terminal.expect(b"YBsecond")
        terminal.action(b"\x10", b"XAfirst")
        terminal.action(b"\x0e", b"YBsecond")
        terminal.action(QUIT_ALL, b"Unsaved edits")
        terminal.fresh()
        terminal.send(b"d")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise

    # Save-and-quit with unnamed buffer: cancelling or failing a save
    # never closes the document or loses the typed text.
    terminal = Terminal(binary, [], (28, 100))
    try:
        terminal.expect((b"Classic", b"F1 Help"))
        terminal.action(b"\x1b[58;5unew\r", b"[New file]")
        terminal.action(b"kept text", b"kept text")
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b":wq\r", b"Command w: ")
        terminal.action(b"\x1b[27u", b"kept text")
        terminal.action(b":wq\r", b"Command w: ")
        terminal.action(os.fsencode(directory / "missing-dir" / "new.txt") + b"\r", b"Save failed")
        assert terminal.process.poll() is None
        terminal.action(b":q\r", b"Unsaved edits")
        terminal.fresh()
        terminal.send(b"d")
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("till_and_save_dialogs: reported t2 repetition, exact persisted bytes, full-list Save priority and input field, clean save, shared Save As, mnemonic cancel, wq/wqa and save failure retention OK")


def palette_and_counted_arrows(binary, directory):
    first = directory / "palette-first.txt"
    second = directory / "palette-second.txt"
    original = b"alpha beta gamma delta epsilon zeta\r\nsecond\r\nthird\r\nfourth\r\nfifth\r\nsixth\r\n"
    first.write_bytes(original)
    second.write_bytes(b"untouched\n")
    terminal = Terminal(binary, [first, second], (32, 110))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"\x1bOP", b"EduSel | Help")
        visible = ESCAPE.sub(b"", terminal.output)
        assert 0 <= visible.find(b"Open command palette") < visible.find(b"Switch profile")
        assert b":delete-lines" not in visible and b":keys" not in visible
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b":", b"Command: ")
        visible = ESCAPE.sub(b"", terminal.output)
        assert b"Command: :" not in visible
        terminal.action(b"save", b"Save As")
        # Navigation changes focus, not the query or columns.
        field = b"\x1b[48;2;23;27;32m\x1b[38;2;194;201;212m"
        focus = b"\x1b[48;2;62;72;86m"
        for key, row in [(b"\t", b"w +Save file"), (b"\t", b"w <path> +Save As"),
                         (b"\t", b"wq +Save and close file"),
                         (b"\t", b"wqa +Save all files"),
                         (b"\x1b[Z", b"wq +Save and close file")]:
            terminal.action(key, b"Command: save")
            frame = bytes(terminal.output).rsplit(b"\x1b[?25l", 1)[-1]
            assert field + b"save " in frame
            assert focus in frame
            assert re.search(row, ESCAPE.sub(b"", frame))
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b":wabc", b"Command: wabc")
        visible = ESCAPE.sub(b"", terminal.output)
        assert b"Save As" in visible and b"Save all" in visible
        assert b"Match: w" in visible
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        # No duplicate modal arrow operations, even when received from a keypad.
        terminal.action(b"1gg", Cursor(1, 1, 7))
        terminal.action(b"\x1b[1;5C\x1b[57420;5u\x1b[1;2B", Cursor(1, 1, 7))
        terminal.action(b"5wd", b"1 zeta")
        terminal.action(b":w\r", b"Saved")
        expected = b"zeta" + original[original.index(b"\r\n"):]
        assert first.read_bytes() == expected
        terminal.action(b"u", b"alpha beta gamma")
        terminal.action(b":w\r", b"Saved")
        terminal.action(b"1gg", Cursor(1, 1, 7))
        terminal.action(b"\x1bOS\x1bOS", (b"Classic", b"Ln 1"))
        terminal.action(b"\x1b[53;5u\x1b[C\x1b[3~", b"1 zeta")
        terminal.action(b"\x13", b"Saved")
        assert first.read_bytes() == expected
        terminal.action(b"\x1a", b"alpha beta gamma")
        terminal.action(b"\x13", b"Saved")
        # Backward word motion: compare exact deletion against EduSel.
        terminal.action(b"\x1b[1;5A", Cursor(1, 1, 7))
        terminal.action(b"\x05l\x1b[27u", Cursor(35))
        terminal.action(b"\x1b[50;5u\x1b[57417u\x1b[3~", b"alpha beta gamma delta ")
        terminal.action(b"\x13", b"Saved")
        assert first.read_bytes() == b"alpha beta gamma delta " + original[original.index(b"\r\n"):]
        terminal.action(b"\x1a", b"alpha beta gamma")
        terminal.action(b"\x13", b"Saved")
        # Count+Up selects five lines including the current line.
        terminal.action(b"\x1b[53;5u\x07", Cursor(1, 5, 7))
        terminal.action(b"\x1b[53;5u\x1b[57419u\x1b[3~", b"1 sixth")
        terminal.action(b"\x13", b"Saved")
        assert first.read_bytes() == b"sixth\r\n"
        terminal.action(b"\x1a", b"alpha beta gamma")
        terminal.action(b"\x13", b"Saved")
        terminal.action(b"\x1b[51;5u\x07", Cursor(1, 3, 7))
        terminal.action(b"\x1b[1;2A\x1b[1;2A\x1b[3~", b"2 fourth")
        terminal.action(b"\x13", b"Saved")
        assert first.read_bytes() == original.replace(b"second\r\nthird\r\n", b"")
        terminal.action(b"\x1a", b"second")
        terminal.action(b"\x13", b"Saved")
        # Search descriptions never execute a destructive suggestion.
        terminal.action(b"Z", b"Z")
        terminal.action(b"\x1b[58;5udiscard\r", (b"Command: discard", b"Close file (discard changes)"))
        terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        assert terminal.process.poll() is None
        terminal.action(b"\x1b[58;5uq!\r", b"1 untouched")
        assert first.read_bytes() == original
        terminal.action(b"Y", b"Yuntouched")
        terminal.fresh()
        terminal.send(b"\x1b[58;5uqa!\r")
        terminal.close()
        assert second.read_bytes() == b"untouched\n"
    except BaseException:
        terminal.dispose()
        raise
    print("palette_and_counted_arrows: clean input, help ordering, contiguous search, Tab cycles, EduSel/Classic shared count selections, keypad, force close/quit without disk changes OK")

def palette_arguments_and_status(binary, directory):
    # Set explicit working directory and home to a controlled fixture tree.
    work = directory / "palette-paths"
    work.mkdir()
    home = work / "home"
    home.mkdir()
    project = home / "python-edu"
    project.mkdir()
    (project / "readme.md").write_text("home document\n")
    for name in ("ab10.txt", "ab02.txt", "ab1.txt", "zab.txt", "a-b.txt", ".ab.txt"):
        (work / name).write_text("existing " + name)
    (work / "ab-dir").mkdir()
    first = work / "first.md"
    second = work / "second.py"
    first.write_bytes(b"first\n")
    second.write_bytes(b"second\n")
    terminal = Terminal(binary, [first, second], (32, 110), cwd=work, env={"HOME": str(home)})
    field = b"\x1b[48;2;23;27;32m\x1b[38;2;194;201;212m"
    try:
        terminal.expect((b"Classic", b"Ln 1/2", b"F1 Help"))
        status = ESCAPE.sub(b"", terminal.output).split(b"F1 Help")[-2].rsplit(b"Classic",1)[-1]
        assert b"Ln 1/2 Col 1" in status and b"byte " not in status and b"|" not in status
        assert re.search(rb"\b[0-2]\d:[0-5]\d    F1 Help", ESCAPE.sub(b"", terminal.output))
        assert b"\x1b[38;2;214;179;139m" in terminal.output
        terminal.action(b"\x1b[C", b"Ln 1/2 Col 2")
        terminal.action(b"\x1b[D", b"Ln 1/2 Col 1")
        assert b"\x1b[38;2;132;141;136m" in terminal.output
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        # Colon is search text in Help; open the palette separately.
        terminal.action(b"\x1bOP", b"EduSel | Help")
        terminal.action(b":", b"Search: :")
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b":", b"Command: ")
        assert field + b" " in terminal.output
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b":w\r", b"Already saved")
        assert b"Command w:" not in ESCAPE.sub(b"", terminal.output)
        # Actual w + Tab enters an empty path field, not the first filename.
        terminal.action(b":w\t", b"Command w: ")
        terminal.expect(b"ab10.txt")
        assert b"\x1b[38;2;162;201;224mw" in terminal.output
        assert field + b" " in terminal.output
        terminal.action(b"ab", b"Command w: ab")
        terminal.drain(0.45)
        frame = ESCAPE.sub(b"", bytes(terminal.output).rsplit(b"\x1b[?25l",1)[-1])
        names = [b"ab1.txt", b"ab02.txt", b"ab10.txt", b"zab.txt", b"ab-dir/"]
        assert all(n in frame for n in names), frame
        assert [frame.index(n) for n in names] == sorted(frame.index(n) for n in names)
        assert b"a-b.txt" not in frame and b".ab.txt" not in frame
        for expected in [*names, names[0]]:
            terminal.action(b"\t", b"Command w: " + expected)
            assert field + expected in terminal.output
        terminal.action(b"\x1b[Z", b"Command w: ab-dir/")
        terminal.expect(b"Enter: open directory")
        terminal.action(b"\r", b"Command w: ab-dir/")
        terminal.drain(0.05)
        assert (work / "ab-dir").is_dir()
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        # Space is exactly equivalent to Tab for entering argument mode.
        terminal.action(b":w ", b"Command w: ")
        terminal.action(b"nomatch-xyz", b"Command w: nomatch-xyz")
        terminal.drain(0.4)
        frame = ESCAPE.sub(b"", bytes(terminal.output).rsplit(b"\x1b[?25l",1)[-1])
        assert all(n not in frame for n in names)
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        # Rapid path typing plus Tab and Enter before background listing returns.
        terminal.action(b":w ~/pyth\t\r", b"Command w: ~/python-edu/")
        assert (project / "readme.md").read_text() == "home document\n"
        terminal.action(b"new name.mdx", b"Command w: ~/python-edu/new name.mdx")
        terminal.action(b"\x7f\r", b"Saved")
        assert (project / "new name.md").read_bytes() == first.read_bytes()
        terminal.expect(b"~/python-edu/new name.md")
        # The same argument UI also opens an existing document.
        terminal.action(b":o\r", b"Command o: ")
        terminal.action(b"~/python-edu/read\t\r", b"home document")
        terminal.expect(b"~/python-edu/readme.md")
        terminal.action(b"1gg", Cursor(1,1,2))
        terminal.action(b":set ", (b"Command set: ", b"Interaction profile", b"Automatic prefix hints"))
        terminal.action(b"profile vi\t\r", b"Vim    NORMAL")
        terminal.action(b"\x1bOP", b"Vim | Help")
        terminal.action(b":", b"Search: :")
        terminal.action(b"\x1b[27u", b"Vim    NORMAL")
        terminal.action(b":", b"Command: ")
        terminal.action(b"set hints ", b"Command set: hints ")
        terminal.action(b"of\t\r", b"Hints off")
        # Switch to Classic and save from its normal shortcut; common label.
        terminal.action(b":set profile classic\r", b"Classic")
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.action(b"ab1\t\r", b"Replace existing file?")
        terminal.action(b"\x1b[27u", b"Classic")
        assert (work / "ab1.txt").read_text() == "existing ab1.txt"
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("palette_arguments_and_status: independent Help and palette, immediate save, common argument label and color, path filtering/natural order, cyclic completion, directory navigation, HOME expansion, fast Tab+Enter, new-file save, validation, shared open and profile choices, overwrite protection, status roles OK")


def searchable_shortcuts(binary, directory):
    work = directory / "shortcut-fixtures"
    work.mkdir()
    first = work / "first.md"
    second = work / "second.py"
    original = b"alpha beta gamma\nsecond line\n"
    first.write_bytes(original)
    second.write_bytes(b"untouched\n")
    folder = work / "subdirectory"
    folder.mkdir()
    (work / "subdirectory02").mkdir()
    (folder / "inside01.txt").write_text("one")
    (folder / "inside02.txt").write_text("two")
    t = Terminal(binary, [first, second], (36, 124), cwd=work)
    try:
        t.expect((b"Classic", b"first.md", b"second.py"))
        # F1 is the only Help entry point in every profile.
        t.action(b"\x1bOP", b"Classic | Help")
        t.action(b"word", (b"Search: word", b"Ctrl+Left", b"Ctrl+Right"))
        t.action(b"\x1b[1;5C", b"Search: Ctrl+Right")
        t.action(b"\r\r", b"Search: Ctrl+Right")
        t.action(b"\x1b[27u", b"Classic")
        t.action(b"\x1bOS", b"EduSel    NORMAL")
        t.action(b"\x1bOPword", (b"Search: word", b"Select backward to word start"))
        t.action(b"\r\t", b"Search: word")
        t.action(b"\x1b[27u", b"EduSel    NORMAL")
        t.action(b":shortcuts\r", b"Unknown or not yet implemented command")
        t.action(b"\x1b[27u", b"EduSel    NORMAL")
        t.action(b"\x1bOP", b"EduSel | Help")
        t.action(b"file", (b"Search: file", b"Open file", b"Save file"))
        frame = ESCAPE.sub(b"", t.output).rsplit(b"EduSel | Help", 1)[-1]
        assert frame.find(b":o") < frame.find(b"Open file"), frame
        t.action(b"\x1b[3~zzzzno-match", b"Search: zzzzno-match")
        frame = ESCAPE.sub(b"", t.output).rsplit(b"EduSel | Help", 1)[-1]
        # No-match Help and command-name search keep their default lists.
        assert b"Open file" in frame and b"Save file" in frame
        t.action(b"\x1b[27u", b"EduSel    NORMAL")
        # Directory choice remains on the sibling level until Enter; Enter
        # shows real children, first Tab then cycles them without dummy input.
        t.action(b":w sub\t", (b"Command w: subdirectory/", b"Enter: open directory"))
        t.action(b"\t", b"Command w: subdirectory02/")
        t.action(b"\t", b"Command w: subdirectory/")
        t.action(b"\r", (b"subdirectory/inside01.txt", b"subdirectory/inside02.txt"))
        t.action(b"\t", b"Command w: subdirectory/inside01.txt")
        t.action(b"\t", b"Command w: subdirectory/inside02.txt")
        t.action(b"\t", b"Command w: subdirectory/inside01.txt")
        t.action(b"\x1b[27u", b"EduSel    NORMAL")
        t.action(b"\x1bOS", b"Vim    NORMAL")
        t.action(b"gg", Cursor(1, 1, 3))
        t.action(b"\x1bOP", b"Vim | Help")
        t.action(b"word", (b"Search: word", b"Go to next word"))
        t.action(b"\r", b"Search: word")
        t.action(b"\x1b[27u", b"Vim    NORMAL")
        t.action(b"w", Cursor(7, 1, 3))
        t.action(b"\x1bOS", b"Classic")
        t.action(b"\x1bOP", b"Classic | Help")
        t.action(b"save", (b"Search: save", b"Save file", b"Ctrl+s"))
        t.action(b"\x1b[27u", b"Classic")
        t.send(QUIT_ALL)
        t.close()
        assert first.read_bytes() == original
        assert second.read_bytes() == b"untouched\n"
        assert (folder / "inside01.txt").read_text() == "one"
    except BaseException:
        t.dispose()
        raise
    print("searchable_shortcuts: stable full-list order, all profiles, F1-only entry, shortcut and description matching, read-only shortcut search, nested directory traversal, exact persisted bytes OK")


def counted_help_shortcuts(binary, directory):
    first = directory / "help-counts.txt"
    second = directory / "help-counts-other.txt"
    source = b"alpha beta gamma delta epsilon\nsecond line\nthird line\nfourth line\nfifth line\nsixth line\n"
    first.write_bytes(source)
    second.write_bytes(b"untouched\n")
    t = Terminal(binary, [first, second], (36, 124), cwd=directory)
    try:
        t.expect(b"Classic")
        t.action(b"\x1bOPselect lines forward", b"Search: select lines forward")
        t.action(b"\r", b"Search: select lines forward")
        t.action(b"\x1b[27u", b"Classic")
        # Counted editing uses the ordinary dispatcher, not Help.
        for profile in [b"EduSel", b"Vim"]:
            t.action(b"\x1bOS", profile + b"    NORMAL")
            t.action(b"1gg" if profile == b"EduSel" else b"gg", Cursor(1, 1, 7))
            t.action(b"\x1bOP5l", b"Search: 5l")
            t.action(b"\r", b"Search: 5l")
            t.action(b"\x1b[27u", Cursor(1, 1, 7))
            t.action(b"5l", Cursor(6, 1, 7))
            t.action(b"5h", Cursor(1, 1, 7))
            t.action(b":w\r", b"Already saved")
        t.action(b"\x1bOS", b"Classic")
        t.send(QUIT_ALL)
        t.close()
        assert first.read_bytes() == source
        assert second.read_bytes() == b"untouched\n"
    except BaseException:
        t.dispose()
        raise
    print("counted_help_shortcuts: read-only count search and direct counted modal movements, exact unchanged bytes OK")


def edusel_search_selection_contrast(binary, directory):
    path = directory / "search-contrast.txt"
    companion = directory / "search-contrast-companion.txt"
    original = b"prefix needle suffix needle\nneedle outside scope\n"
    path.write_bytes(original)
    companion.write_bytes(b"untouched\n")
    t = Terminal(binary, [path, companion], (36, 124), cwd=directory)
    # Edu Dark document match and 50% selection blends over ordinary/current row.
    fg = b"\x1b[38;2;245;195;106m"
    backgrounds = (b"\x1b[48;2;48;59;72m", b"\x1b[48;2;43;54;67m")

    def assert_visible_matches():
        t.drain()
        frame = bytes(t.output).rsplit(b"\x1b[?25l", 1)[-1]
        assert sum(frame.count(bg + fg + b"needle") for bg in backgrounds) == 2, frame

    try:
        t.expect((b"Classic", b"prefix needle suffix needle"))
        t.action(b"\x1bOS", b"EduSel    NORMAL")
        t.action(b"x", b"prefix needle suffix needle")
        t.action(b"/needle", (b"Search: needle", b"2 matches"))
        assert_visible_matches()
        t.action(b"\r", (b"EduSel", b"2 matches"))
        assert_visible_matches()
        t.action(b":w\r", b"Already saved")
        t.fresh()
        t.send(b":qa\r")
        t.close()
        assert path.read_bytes() == original
        assert companion.read_bytes() == b"untouched\n"
    except BaseException:
        t.dispose()
        raise
    print("edusel_search_selection_contrast: scoped matches remain visible; unchanged saved bytes OK")


def styled_help_results(binary, directory):
    first = directory / "styled.md"
    second = directory / "styled.py"
    first.write_text("alpha beta gamma\n")
    second.write_text("print(1)\n")
    t = Terminal(binary, [first, second], (36, 124), cwd=directory)
    selected = b"\x1b[38;2;225;185;221m"
    matched = b"\x1b[38;2;208;211;157m"
    focused = b"\x1b[48;2;62;72;86m"

    def frame():
        t.drain()
        return bytes(t.output).rsplit(b"\x1b[?25l", 1)[-1]

    def ordered(raw, items):
        text = ESCAPE.sub(b"", raw)
        positions = [text.index(item) for item in items]
        assert positions == sorted(positions), text

    try:
        t.expect(b"Classic")
        for profile in (b"Classic", b"EduSel", b"Vim"):
            t.action(b"\x1bOPsa", (profile + b" | Help", b"Search: sa", b"Save file"))
            raw = frame()
            ordered(raw, [b"Save file", b"Save As (type new filename)",
                          b"Save and close file", b"Save all files and quit editor"])
            assert raw.count(matched + b"Sa") == 4, raw[-1800:]
            t.action(b"\t\r", b"Search: sa")
            raw = frame()
            assert raw.count(matched + b"Sa") == 4, raw[-1800:]
            assert selected + b"> " not in raw
            assert focused in raw
            t.action(b"\x1b[3~fil", b"Search: fil")
            count = frame().count(matched + b"fil")
            assert count >= 8
            t.action(b"r", (b"Search: filr", b"Match: fil"))
            assert frame().count(matched + b"fil") == count
            t.action(b"\x7f", b"Search: fil")
            assert frame().count(matched + b"fil") == count
            t.action(b"\x1b[27u", b"F1 Help")
            t.action(b"\x1bOPq", b"Search: q")
            ordered(frame(), [b"Quit editor", b"Quit editor (discard all changes)",
                              b"Save all files and quit editor"])
            t.action(b"\x1b[27u", b"F1 Help")
            if profile != b"Classic":
                t.action(b"\x1bOPinsert", b"Search: insert")
                ordered(frame(), [b"Insert after cursor/selection", b"Insert at line end",
                                  b"Insert before cursor/selection", b"Insert at first nonblank"])
                t.action(b"\x1b[27u", b"F1 Help")
            t.action(b"\x1bOS", b"F1 Help")
        # Same styling and search ranking in the command palette and arguments.
        t.action(b"\x1b[58;5usa", (b"Command: sa", b"Save file"))
        raw = frame()
        assert raw.count(matched + b"Sa") == 4
        t.action(b"\x7f", b"Command: s")
        raw = frame()
        assert matched + b"S" in raw and matched + b"Sa" not in raw
        t.action(b"\x1b[27u", b"Classic")
        t.action(b"\x1b[58;5uw styled", (b"styled.md", b"styled.py"))
        raw = frame()
        assert raw.count(matched + b"styled") == 2, raw[-1800:]
        t.action(b"\t", b"Command w: styled.md")
        raw = frame()
        assert selected + b"styled.md" in raw and matched + b"styled" not in raw
        assert focused in raw
        t.action(b"\x1b[27u", b"Classic")
        t.send(QUIT_ALL)
        t.close()
        assert first.read_text() == "alpha beta gamma\n"
        assert second.read_text() == "print(1)\n"
    except BaseException:
        t.dispose()
        raise
    print("styled_help_results: all profiles, semantic save/insert order, unchanged quit ranking, persistent match spans in Help, palette/path, no text mutation OK")


def shared_menu_search(binary, directory):
    first = directory / "shared-menu.md"
    second = directory / "shared-menu.py"
    original = b"alpha beta gamma\nsecond line\nthird line\n"
    first.write_bytes(original)
    second.write_text("untouched\n")
    t = Terminal(binary, [first, second], (36, 124), cwd=directory)
    try:
        t.expect(b"Classic")
        t.action(b"\x1bOS", b"EduSel    NORMAL")
        t.action(b"\x1bOPg", (b"Search: g", b"Select lines to beginning of document", b"Select lines to end of document"))
        frame = ESCAPE.sub(b"", t.output)
        assert frame.find(b"Select lines to beginning of document") < frame.find(b"Select lines to end of document")
        t.action(b"e", b"Search: ge")
        t.action(b"\r", b"Search: ge")
        t.action(b"\x1b[27u", Cursor(1, 1, 4))
        for query, label in [(b"gg", b"Select lines to beginning of document"), (b"u", b"Undo"),
                             (b"U", b"Redo"), (b"x", b"Select line(s) forward")]:
            t.action(b"\x1bOP" + query, (b"Search: " + query, label))
            t.action(b"\r", b"Search: " + query)
            t.action(b"\x1b[27u", Cursor(1, 1, 4))
        for profile in (b"EduSel", b"Vim", b"Classic"):
            palette = b"\x1b[58;5u" if profile == b"Classic" else b":"
            t.action(b"\x1bOP", profile + b" | Help")
            t.action(b"clo", (b"Close file after saving", b"Close editor after saving all files"))
            frame = ESCAPE.sub(b"", t.output)
            assert re.search(rb"(?:Ctrl\+: )?wq +Close file after saving|:wq +Close file after saving", frame), frame
            t.action(b"\r", b"Search: clo")
            frame = ESCAPE.sub(b"", t.output)
            assert re.search(rb"(?:Ctrl\+: wq|:wq) +Close file after saving", frame), frame
            t.action(b"\x1b[27u", b"F1 Help")
            t.action(palette, b"Command: ")
            t.action(b"sa", b"Save file")
            frame = ESCAPE.sub(b"", t.output)
            assert re.search(rb"w +Save file", frame)
            t.action(b"\r", (b"Command: sa", b"Save file"))
            assert b"\x1b[48;2;62;72;86m" in t.output
            t.action(b"\t", (b"Command: sa", b"Save As"))
            assert b"\x1b[48;2;62;72;86m" in t.output
            t.action(b"\x7f", b"Command: s")
            t.action(b"\x1b[27u", b"F1 Help")
            t.action(b"\x1bOS", b"F1 Help")
        t.action(b":w\r", b"Already saved")
        t.send(b":qa\r")
        t.close()
        assert first.read_bytes() == original
        assert second.read_text() == "untouched\n"
    except BaseException:
        t.dispose()
        raise
    print("shared_menu_search: shortcut-first g/gg/ge/x, smart-case individual Undo/Redo matches, shared Close and Save search groups and palette layout/selection in all profiles, exact file bytes OK")



def menu_focus_and_cancel(binary, directory):
    """Check complete menu journeys against the live screen, not just keys."""
    original = b"alpha beta gamma\nsecond line\nthird line\n"
    companion = directory / "menu-companion.txt"
    companion.write_bytes(b"untouched\n")
    for profile in (b"EduSel", b"Classic", b"Vim"):
        source = directory / ("menu-" + profile.decode() + ".txt")
        source.write_bytes(original)
        t = Terminal(binary, [source, companion], (36, 124), cwd=directory)
        palette = b"\x1b[58;5u" if profile == b"Classic" else b":"
        esc = b"\x1b[27u"

        def frame():
            t.drain()
            return bytes(t.output).rsplit(b"\x1b[?25l", 1)[-1]

        def plain():
            return ESCAPE.sub(b"", frame())

        try:
            t.expect(Cursor(1, 1, 4))
            if profile != b"Classic":
                t.action(b"\x1bOS", b"EduSel    NORMAL")
                if profile == b"Vim":
                    t.action(b"\x1bOS", b"Vim    NORMAL")
            # Establish a dirty document and a real selection before help.
            if profile == b"Classic":
                t.action(b"Z\x1b[D\x1b[1;2C", b"Zalpha beta gamma")
            elif profile == b"EduSel":
                t.action(b"iZ" + esc + b"1ggw", b"Zalpha beta gamma")
            else:
                t.action(b"iZ" + esc + b"ggvl", b"Zalpha beta gamma")
            before = frame()
            assert b"Zalpha beta gamma" in ESCAPE.sub(b"", before)
            assert b" *" in ESCAPE.sub(b"", before)

            t.action(b"\x1bOPsa", (profile + b" | Help", b"Search: sa", b"Save file"))
            # Tab and Enter never activate a result or replace the search.
            t.action(b"\x1b[Z\t\r", b"Search: sa")
            assert b"Save file" in plain()
            t.action(b"\x7f\x7fzzzzno-match", b"Search: zzzzno-match")
            t.action(b"\t\r", b"Search: zzzzno-match")
            assert b"Save file" in plain()
            assert b"Shortcut:" not in plain()
            t.action(esc, (profile, b"Ln 1/4"))
            assert frame() == before, "F1 cancellation changed the document view"

            # Even repeated Enter cannot execute a destructive help result.
            t.action(b"\x1bOPdiscard changes", b"Search: discard changes")
            t.action(b"\r\r", b"Search: discard changes")
            t.action(b"\x1b[13;1:2u", b"Search: discard changes")
            t.action(esc, (profile, b"Ln 1/4"))
            assert frame() == before, "Help search/cancel changed the document view"

            # Help cannot switch profile or open the palette.
            t.action(b"\x1bOP:", b"Search: :")
            t.action(b"\r\x1bOS", b"Search: F4")
            t.action(esc, (profile, b"Ln 1/4"))
            assert frame() == before
            # Palette remains a separate command execution mechanism.
            t.action(palette, b"Command: ")
            t.action(b"discard changes", b"Command: discard changes")
            t.action(b"\r", (b"Command: discard changes", b"Close file (discard changes)"))
            assert b"\x1b[48;2;62;72;86m" in t.output
            t.action(b"\x1b[13;1:2u", b"Command: discard changes")
            t.action(esc, (profile, b"Ln 1/4"))
            assert frame() == before, "Palette cancellation changed the document view"
            assert source.read_bytes() == original

            # Save the actual dirty document and ensure neither menu
            # introduced extra text, undo or an unwanted document switch.
            t.action(palette + b"w\r", b"Saved")
            assert source.read_bytes() == b"Z" + original
            t.send(palette + b"qa\r")
            t.close()
        except BaseException:
            t.dispose()
            raise
        assert companion.read_bytes() == b"untouched\n"
    print("menu_focus_and_cancel: all profiles, no-match, inert destructive Help results and repeat, independent palette, exact restored screen and saved bytes OK")


def key_diagnostic(binary, directory):
    path = directory / "diagnostic.txt"
    original = b"unchanged\n"
    path.write_bytes(original)
    terminal = Terminal(binary, [path, directory / "line-companion.txt"], (28, 100))
    try:
        terminal.expect((b"Classic", b"Ln 1"))
        terminal.action(b"\x1b[58;5ukeys\r", b"Terminal input test")
        terminal.action(b"\x1b[115;6u", b"Press: Char('s')")
        terminal.expect(b"CONTROL | SHIFT" if b"CONTROL | SHIFT" in ESCAPE.sub(b"", terminal.output) else b"SHIFT | CONTROL")
        terminal.action(b"\x1b[115:83;6u", b"Press: Char('S')")
        secret = b"cd /private/path\n"
        terminal.action(b"\x1b[200~" + secret + b"\x1b[201~", f"Paste: {len(secret)} bytes (not inserted)".encode())
        assert secret not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        terminal.action(b"\x13", b"Already saved")
        assert path.read_bytes() == original
        # The actual Save As command remains reachable in the normal editor.
        terminal.action(b"\x1b[115:83;6u", b"Command w: ")
        terminal.action(b"\x1b[27u", (b"Classic", b"Ln"))
        terminal.fresh()
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("key_diagnostic: both Save As key encodings, paste length without clipboard content, no document mutation, ordinary Save As still works")


def config_and_numbers(binary, directory):
    root = directory / "config-numbers"
    root.mkdir()
    f = root / "lines.txt"
    original = b"alpha\nbeta\ngamma\ndelta\nepsilon"
    f.write_bytes(original)
    env = {"XDG_CONFIG_HOME": str(root / "config")}
    config = root / "config" / "edutor" / "config.toml"
    t = Terminal(binary, [f], (24, 140), env=env)
    try:
        t.expect(Cursor(1, 1, 5))
        template = config.read_text()
        assert '# numbers = "relative"' in template
        assert '# profile = "classic"' in template
        assert '# scrolloff = "lower-third"' in template
        t.action(b"\x07" + b"3\r", (b"2 alpha", b"1 beta", b"3 gamma", b"1 delta", b"2 epsilon"))
        t.action(b"\x1b[58;5uset numbers absolute\r", (b"1 alpha", b"2 beta", b"3 gamma", b"4 delta"))
        t.action(b"\x1b[58;5uset numbers off\r", b"Ln 3/5")
        t.drain(.3)
        frame = ESCAPE.sub(b"", bytes(t.output).rsplit(b"\x1b[?25l", 1)[-1])
        assert b"gamma" in frame and b"3 gamma" not in frame
        persisted = config.read_text()
        assert 'numbers = "off"' in persisted and '# profile = "classic"' in persisted
        t.action(b"\x1b[58;5uset wrap-width 83\r", b"Ln 3/5")
        t.drain(.2)
        assert "wrap_width = 83" in config.read_text()
        t.fresh()
        config.write_text('# custom\n[editor]\nnumbers = "absolute"\n')
        t.expect((b"1 alpha", b"2 beta", b"3 gamma", b"4 delta"))
        t.fresh()
        config.write_text('[editor]\nnumbers = 99\n')
        t.expect(b"Config:")
        frame = ESCAPE.sub(b"", bytes(t.output).rsplit(b"\x1b[?25l", 1)[-1])
        assert b"3 gamma" in frame
        t.send(QUIT_ALL)
        t.close()
        assert f.read_bytes() == original
    except BaseException:
        t.dispose()
        raise
    print("config_and_numbers: generated defaults, relative/absolute/off, live reload, invalid config retains values, no source changes OK")


def keymap_startup(binary, directory):
    root = directory / "keymap-startup"
    root.mkdir()
    f = root / "test.txt"
    f.write_text("test\n")
    env = {"XDG_CONFIG_HOME": str(root / "config")}
    config = root / "config" / "edutor" / "keymaps.toml"
    t = Terminal(binary, [f], (24, 140), env=env)
    try:
        t.expect(Cursor(1, 1, 2))
        template = config.read_text()
        assert "[classic.normal]" in template and '# "file.save" = "Ctrl+s"' in template
        t.action(b"\x1b[58;5u", b"Command: ")
        t.send(b"qa\r")
        t.close()
    except BaseException:
        t.dispose()
        raise
    malformed = '# personal comment\n[classic.normal]\n"file.save" = [\n'
    config.write_text(malformed)
    t = Terminal(binary, [f], (24, 140), env=env)
    try:
        t.expect(Cursor(1, 1, 2))
        t.expect(b"Keymaps:")
        t.action(b"\x1bOP", (b"Ctrl+s", b"Save file"))
        t.action(b"\x1b[27u", b"F1 Help")
        t.action(b"\x1b[58;5u", b"Command: ")
        t.send(b"qa\r")
        t.close()
        assert config.read_text() == malformed
    except BaseException:
        t.dispose()
        raise
    print("keymap_startup: first launch template, malformed TOML defaults, persistent notice and preserved user text OK")


def custom_keymaps(binary, directory):
    root = directory / "keymap-case"
    root.mkdir()
    config = root / "config" / "edutor" / "keymaps.toml"
    config.parent.mkdir(parents=True)
    first, second = root / "first.md", root / "second.py"
    first.write_bytes(b"alpha beta gamma\n")
    second.write_bytes(b"second\n")
    initial = """[classic.normal]
"file.save" = "F2"
"ui.palette" = "F3"
[edusel.normal]
"navigate.word.next" = "z z"
"navigate.character.right" = "r"
[vim.normal]
"edit.history.undo" = "z z"
"""
    config.write_text(initial)
    terminal = Terminal(binary, [first, second], (32, 140), cwd=root,
                        env={"XDG_CONFIG_HOME": str(root / "config")})
    try:
        terminal.expect((b"Classic", b"alpha beta gamma"))
        terminal.action(b"X", b"Xalpha beta gamma")
        terminal.send(b"\x13") # old Ctrl+s
        terminal.drain(0.3)
        assert first.read_bytes() == b"alpha beta gamma\n"
        terminal.action(b"\x1bOP", (b"F2", b"Save file", b"F3", b"Open command palette"))
        terminal.action(b"save", (b"F2", b"Save file"))
        terminal.action(b"\t\r", b"Search: save")
        terminal.action(b"\x1b[27u", b"Classic")
        terminal.action(b"\x1bOQ", b"Saved")
        assert first.read_bytes() == b"Xalpha beta gamma\n"
        terminal.action(b"Y", b"XYalpha beta gamma")
        config.write_text(initial.replace('"file.save" = "F2"', '"file.save" = "F3"'))
        terminal.expect(b"Keymaps: Classic: shortcut/prefix collision")
        terminal.send(b"\x1bOQ")
        terminal.drain(0.6)
        assert first.read_bytes() == b"XYalpha beta gamma\n", "invalid config replaced last valid map"
        terminal.fresh()
        config.write_text(initial.replace('"file.save" = "F2"', '"file.save" = "F5"'))
        terminal.expect(b"Keymaps updated")
        terminal.action(b"Z", b"XYZalpha beta gamma")
        terminal.send(b"\x1bOQ")
        terminal.drain(0.2)
        assert first.read_bytes() == b"XYalpha beta gamma\n"
        terminal.action(b"\x1b[15~", b"Saved")
        assert first.read_bytes() == b"XYZalpha beta gamma\n"
        # Palette entry is remappable, old Ctrl+: is not a second alias.
        terminal.fresh()
        terminal.send(b"\x1b[58;5u")
        terminal.drain(0.2)
        assert b"Command: " not in ESCAPE.sub(b"", terminal.output)
        terminal.action(b"\x1bOR", b"Command: ")
        terminal.action(b"\x1b[27u", b"F1 Help")
        # EduSel: new prefix hint, count and help; old w is removed.
        terminal.action(b"\x1bOS", b"EduSel    NORMAL")
        terminal.action(b"1gg", Cursor(1,1,2))
        terminal.fresh()
        terminal.send(b"z")
        terminal.expect((b"z: press next key", b"Select word and following spaces"))
        terminal.action(b"z", Cursor(9,1,2))
        terminal.action(b"\x1b[27u", b"F1 Help")
        terminal.action(b"1gg", Cursor(1,1,2))
        # Help displays the actual remapped shortcut in its own column and
        # the count example in the description, not the old "r / Nr" label.
        description = b"Move and select right 1 or N characters (e.g. 5r)"
        terminal.action(b"\x1bOPr", (b"Search: r", description))
        frame = ESCAPE.sub(b"", bytes(terminal.output).rsplit(b"\x1b[?25l", 1)[-1])
        assert re.search(rb" r +" + re.escape(description), frame), frame
        terminal.action(b"i\t", (b"Search: ri", b"Move and select right"))
        terminal.action(b"\x1b[27u", b"EduSel    NORMAL")
        terminal.action(b"5r", Cursor(6,1,2))
        terminal.action(b"1gg", Cursor(1,1,2))
        terminal.send(b"wd:w\r")  # old w inactive, d deletes just one character
        terminal.expect(b"Saved")
        assert first.read_bytes() == b"YZalpha beta gamma\n"
        # Vim: remapped undo acts via the same operation.
        terminal.action(b"\x1bOS", b"Vim    NORMAL")
        terminal.action(b"ggx", b"Zalpha beta gamma")
        terminal.send(b"u")
        terminal.drain(0.1)
        terminal.action(b"zz:w\r", b"Already saved")
        assert first.read_bytes() == b"YZalpha beta gamma\n"
        terminal.action(b"\x1bOS", b"Classic")
        terminal.fresh()
        config.write_text("")
        terminal.expect(b"Keymaps updated")
        terminal.action(b"\x1bOP", (b"Ctrl+s", b"Ctrl+:"))
        terminal.action(b"\x1b[27u", b"F1 Help")
        terminal.send(QUIT_ALL)
        terminal.close()
    except BaseException:
        terminal.dispose()
        raise
    print("custom_keymaps: replacement, all three profiles, help, counts, prefix, live reload, collision rejection, defaults restored OK")


def main():
    binary = Path(sys.argv[1] if len(sys.argv)>1 else "target/release/edutor").resolve()
    with tempfile.TemporaryDirectory(prefix="edutor-terminal-test-",
                                     dir=os.environ.get("EDUTOR_TEST_DIR", str(Path.cwd()))) as directory:
        directory = Path(directory)
        cache = directory / "snapshots"
        os.environ["EDUTOR_CACHE_DIR"] = str(cache)
        os.environ["XDG_CONFIG_HOME"] = str(directory / "config")
        config = directory / "config" / "edutor" / "config.toml"
        config.parent.mkdir(parents=True)
        config.write_text('[editor]\nnumbers = "absolute"\nwrap = "off"\nscrolloff = 2\n')
        config_and_numbers(binary, directory)
        normal_edit(binary, directory)
        profiles_and_buffers(binary, directory)
        keyboard_and_presentation(binary, directory)
        buffer_commands_and_numpad(binary, directory)
        dirty_buffers(binary, directory)
        counted_lines_and_close(binary, directory)
        edusel_line_boundary_selection(binary, directory)
        edusel_horizontal_selection(binary, directory)
        edusel_word_regressions(binary, directory)
        edusel_search_selection_contrast(binary, directory)
        navigation_regressions(binary, directory)
        till_and_save_dialogs(binary, directory)
        palette_and_counted_arrows(binary, directory)
        palette_arguments_and_status(binary, directory)
        searchable_shortcuts(binary, directory)
        counted_help_shortcuts(binary, directory)
        styled_help_results(binary, directory)
        shared_menu_search(binary, directory)
        menu_focus_and_cancel(binary, directory)
        key_diagnostic(binary, directory)
        keymap_startup(binary, directory)
        custom_keymaps(binary, directory)
        start_screen_tutorial(binary, directory)
        empty_window(binary, directory)
        new_file(binary, directory)
        external_changes(binary, directory)
        callers(binary, directory)
        if len(sys.argv) > 2:
            large_preview(binary, directory, int(sys.argv[2]))
            large_early_edit(binary, directory, int(sys.argv[2]))
        assert not any(cache.iterdir()), "snapshot directory not cleaned up"


if __name__ == "__main__":
    main()
