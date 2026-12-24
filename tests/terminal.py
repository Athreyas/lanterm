#!/usr/bin/env python3
"""Run towerview in a real pseudo-terminal: it draws, resizes, ignores the root shell key, quits, and
puts the terminal back.  Usage: terminal.py COMMAND [ARG...]"""
import fcntl, os, pty, select, signal, struct, sys, termios, time


def resize(fd, cols, rows):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def read(fd, seconds):
    out, end = b"", time.time() + seconds
    while time.time() < end:
        if select.select([fd], [], [], 0.1)[0]:
            try:
                data = os.read(fd, 65536)
            except OSError:
                break
            if not data:
                break
            out += data
    return out


pid, fd = pty.fork()
if pid == 0:
    time.sleep(0.5)  # let the parent set the size first
    os.environ.pop("COLORTERM", None)
    os.environ["TERM"] = "xterm-256color"
    os.execvp(sys.argv[1], sys.argv[1:])
resize(fd, 160, 45)
first = read(fd, 8)
assert b"\x1b[?1049h" in first, "did not enter the alternate screen: %r" % first[-300:]
assert b"host" in first and b"recent" in first, "no dashboard drawn: %r" % first[:600]
assert b"\x1b]4;" not in first and b"\x1b]P" not in first, "changed the terminal's own palette"

resize(fd, 60, 15)
os.kill(pid, signal.SIGWINCH)
small = read(fd, 2)
assert b"cpu" in small, "not redrawn after a resize"

os.write(fd, b"s")
after = read(fd, 1.5)
assert b"root shell" not in after and os.waitpid(pid, os.WNOHANG) == (0, 0), "the root shell key is not off"

os.write(fd, b"q")
last = read(fd, 2)
assert b"\x1b[?1049l" in last, "did not leave the alternate screen"
assert b"\x1b[?25h" in last, "cursor still hidden"
_, status = os.waitpid(pid, 0)
assert status == 0, "exit status %d" % status
print("terminal: ok")
