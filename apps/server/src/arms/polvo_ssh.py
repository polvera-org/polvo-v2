"""Connects `ssh` to a workbench. `ssh` starts it (`ProxyCommand`) and takes over its connection."""

import os
import random
import socket
import struct
import sys
import time


# A sandbox holds 64 connections of a port, and 32 that Polvo has not taken yet. One more is closed
# before Polvo hears of it. The 32 are over in a moment, so a burst only has to try again.
TRIES = 20
ENDED = (
    "Polvo ended the connection. A turn has at most 64 SSH connections at once: if that many are "
    "open, end one of them first."
)
NO_WAY = (
    "This turn has no way to a workbench. A chat with a message from outside has none, and neither "
    "has a space whose network is off, a hub with no arm, or a turn that started before the hub "
    "had one."
)


def ask(host, port):
    """The connection and the hub's line. None when it was closed without one."""
    answer = b""
    try:
        hub = socket.create_connection(("127.0.0.1", port))
        hub.sendall(host.encode() + b"\n")
        # One byte at a time: what follows the line is for ssh.
        while not answer.endswith(b"\n"):
            byte = hub.recv(1)
            if not byte:
                return None
            answer += byte
        return hub, answer.decode(errors="replace").strip()
    except (BrokenPipeError, ConnectionResetError):
        return None


def connect(host, port):
    """The connection to `sshd`, and why there is none."""
    try:
        for _ in range(TRIES):
            asked = ask(host, port)
            if asked:
                return asked
            time.sleep(random.uniform(0.1, 0.2))
    except ConnectionRefusedError:
        return None, NO_WAY
    except OSError as error:
        return None, f"Polvo did not answer: {error}"
    return None, ENDED


def give(connection):
    with socket.socket(fileno=1) as ssh:
        socket.send_fds(ssh, [b"\0"], [connection.fileno()])


def say(why):
    """Has `ssh` print why. It hides what this script prints when it keeps a connection
    (`ControlPersist`), so it gets a server that disconnects with the reason (RFC 4253, 11.1)."""
    ours, theirs = socket.socketpair()
    text = why.encode()
    # Disconnect, "by application", the text, and no language.
    message = struct.pack(">BII", 1, 11, len(text)) + text + struct.pack(">I", 0)
    padding = 4 + -(len(message) + 9) % 8
    packet = struct.pack(">IB", len(message) + padding + 1, padding) + message + bytes(padding)
    ours.sendall(b"SSH-2.0-Polvo\r\n" + packet)
    give(theirs)
    theirs.close()
    # `ssh` waits for this script to end, and then still writes to the connection.
    if os.fork() == 0:
        ours.settimeout(10)
        try:
            while ours.recv(4096):
                pass
        except OSError:
            pass


def main():
    connection, why = connect(sys.argv[1], int(sys.argv[2]))
    if why:
        say(why)
    else:
        give(connection)


main()
