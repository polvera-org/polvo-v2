"""Connects `ssh` to a workbench. `ssh` starts it (`ProxyCommand`) and takes over its connection."""

import socket
import sys


# A sandbox holds 64 connections of a port. The next is closed before Polvo hears of it.
ENDED = (
    "Polvo ended the connection. A turn has at most 64 SSH connections at once: if that many are "
    "open, end one of them first."
)


def main():
    host, port = sys.argv[1], int(sys.argv[2])
    answer = b""
    try:
        hub = socket.create_connection(("127.0.0.1", port))
        hub.sendall(host.encode() + b"\n")
        # One byte at a time: what follows the line is for ssh.
        while not answer.endswith(b"\n"):
            byte = hub.recv(1)
            if not byte:
                sys.exit(ENDED)
            answer += byte
    except ConnectionRefusedError:
        sys.exit(
            "This turn has no way to a workbench. A chat with a message from outside has none, "
            "and neither has a space whose network is off, a hub with no arm, or a turn that "
            "started before the hub had one."
        )
    except (BrokenPipeError, ConnectionResetError):
        sys.exit(ENDED)
    except OSError as error:
        sys.exit(f"Polvo did not answer: {error}")
    if answer != b"\n":
        sys.exit(answer.decode(errors="replace").strip())
    with socket.socket(fileno=1) as ssh:
        socket.send_fds(ssh, [b"\0"], [hub.fileno()])


main()
