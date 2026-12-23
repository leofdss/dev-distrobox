"""Drive the terminal editors in the disposable project created by check-real-container.sh."""

import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import signal
import struct
import sys
import termios
import time


def check_editor(binary, editor):
    path = Path.cwd() / f"{editor} file with spaces.txt"
    path.write_text("original\n", encoding="utf-8")
    ready = path.with_suffix(".ready")
    edit = f"edited with {editor}".encode()
    if editor == "nano":
        settings = ["--ignorercfiles"]
        keys = edit + b"\r\x0f\r\x18"
    else:
        mark_ready = f'call writefile(["ready"], {json.dumps(str(ready))})'
        settings = ["-u", "NONE", "-i", "NONE", "-n", "-c", mark_ready]
        keys = b"i" + edit + b"\r\x1b:wq\r"

    child, terminal = pty.fork()
    if child == 0:
        os.environ["TERM"] = "xterm"
        os.execv(binary, [binary, "edit", editor, *settings, "--", str(path)])

    output = bytearray()
    completed = False
    sent_keys = False
    try:
        fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline:
            readable, _, _ = select.select([terminal], [], [], 0.2)
            if readable:
                try:
                    output.extend(os.read(terminal, 8192))
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
            nano_ready = editor == "nano" and path.name.encode() in output and b"^X" in output
            if not sent_keys and (ready.exists() or nano_ready):
                os.write(terminal, keys)
                sent_keys = True
            pid, status = os.waitpid(child, os.WNOHANG)
            if pid:
                completed = True
                if os.waitstatus_to_exitcode(status) != 0 or not sent_keys:
                    raise RuntimeError(f"{editor} did not finish the terminal edit")
                break
        else:
            raise TimeoutError(f"{editor} did not exit before the timeout")
        if path.read_bytes() != edit + b"\noriginal\n":
            raise RuntimeError(f"{editor} did not save text to the expected file")
    except Exception:
        sys.stderr.buffer.write(output[-4096:])
        raise
    finally:
        os.close(terminal)
        if not completed:
            try:
                os.killpg(child, signal.SIGTERM)
            except ProcessLookupError:
                pass
            os.waitpid(child, 0)
    print(f"{editor} saved a file with spaces from a terminal", flush=True)


for editor_name in ("vim", "nvim", "nano"):
    check_editor(sys.argv[1], editor_name)
