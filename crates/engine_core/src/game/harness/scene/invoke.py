"""Run one trusted adapter turn without sharing the engine's command pipe."""
import os
import queue
import signal
import subprocess
import sys
import threading
import time

LIMIT = 32768


def read_reply(descriptor, result):
    # A descendant may hold the pipe open after the adapter exits. Never
    # block the deadline thread on a pipe read or a buffered stream lock.
    data = bytearray()
    try:
        while len(data) <= LIMIT:
            chunk = os.read(descriptor, LIMIT + 1 - len(data))
            if not chunk:
                result.put(data)
                return
            data.extend(chunk)
    except OSError:
        pass
    result.put(None)


def run(command, timeout):
    # The engine closes this dedicated stdin after writing a single frame.
    process = subprocess.Popen(command, stdout=subprocess.PIPE, bufsize=0,
                               start_new_session=os.name == "posix")
    deadline = time.monotonic() + timeout
    result = queue.Queue()
    try:
        threading.Thread(target=read_reply, args=(process.stdout.fileno(), result), daemon=True).start()
        data = result.get(timeout=timeout)
        if data is None or process.wait(timeout=max(0, deadline - time.monotonic())) != 0:
            return None
        return data
    except (queue.Empty, subprocess.TimeoutExpired):
        return None
    finally:
        if process.returncode is None:
            try:
                if os.name == "posix":
                    os.killpg(process.pid, signal.SIGKILL)
                else:
                    process.kill()
            except ProcessLookupError:
                pass
            process.wait()
        process.stdout.close()


if __name__ == "__main__":
    try:
        reply = run([sys.argv[1]], 90)
    except OSError:
        sys.exit(1)
    if reply is None:
        sys.exit(1)
    sys.stdout.buffer.write(reply)
