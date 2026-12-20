"""Measure PTY input-to-visible-result latency of contextual path filtering.

Usage: python3 tests/popup_latency.py binary [second_binary]
The same local directory fixture is used for each executable. Times include
PTY polling, terminal output generation and receipt; not physical Kitty paint.
"""
from pathlib import Path
import statistics
import sys
import tempfile
import time
from terminal_smoke import ESCAPE, Terminal, QUIT_ALL


def measure(binary):
    with tempfile.TemporaryDirectory(prefix="edutor-popup-") as directory:
        root = Path(directory)
        first = root / "first.md"
        second = root / "second.py"
        first.write_text("alpha beta gamma\n")
        second.write_text("print(1)\n")
        for i in range(120):
            (root / f"sample-{i:03}.txt").touch()
        (root / "matched-target.txt").touch()
        (root / "other-target.txt").touch()
        t = Terminal(binary, [first, second], (32, 110), cwd=root,
                     env={"EDUTOR_CACHE_DIR": str(root / "cache"), "XDG_CONFIG_HOME": str(root / "config")})
        try:
            t.expect((b"Classic", b"first.md"))
            t.action(b"\x1b[58;5uw ", b"matched-target.txt")
            samples = []
            for _ in range(12):
                for event, query in [(b"matched", b"matched"), (b"\x7f"*7, b"")]:
                    t.fresh()
                    started = time.monotonic()
                    t.send(event)
                    expected = b"Command w: " + query
                    while time.monotonic() - started < 2:
                        t.drain(0.002)
                        frame = ESCAPE.sub(b"", bytes(t.output).rsplit(b"\x1b[?25l", 1)[-1])
                        # The results must be present, not merely the new text field.
                        if (expected in frame and b"matched-target.txt" in frame
                                and (b"other-target.txt" in frame) == (not query)):
                            samples.append((time.monotonic() - started) * 1000)
                            break
                    else:
                        raise AssertionError(f"Result not visible: {frame[-700:]!r}")
            t.action(b"\x1b[27u", b"F1 Help")
            t.send(QUIT_ALL)
            t.close()
        except BaseException:
            t.dispose()
            raise
        return samples


if __name__ == "__main__":
    for executable in sys.argv[1:]:
        data = measure(Path(executable).resolve())
        print(f"{executable}: n={len(data)}, median={statistics.median(data):.1f} ms, "
              f"max={max(data):.1f} ms")
