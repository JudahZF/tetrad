#!/usr/bin/env python3
"""SSH ProxyCommand for CorOS 4.1.x on the Quad Cortex.

CorOS boots with a kernel Netfilter hook (`zenwall`) that drops IPv4 TCP traffic
starting with `SSH-`. On CorOS 4.1.x the hook inspects each incoming segment on
its own, so sending the client's first line one byte per TCP segment bypasses it.

On CorOS 4.2.0, `zenwall` tracks both directions with `nf_conntrack` and
reassembles the first 4 bytes, so this proxy does not work on 4.2.0. Turn on
Settings → Tetrad → SSH on the unit instead: Tetrad disables `zenwall` while
SSH is enabled, so plain `ssh` works without a proxy on 4.1.x and 4.2.0.

Part of Tetrad: scripts/qc-ssh-proxy.py. `scripts/install.sh --proxy` uses it
(docs/install.md, "SSH problems"). For plain ssh on 4.1.x, in ~/.ssh/config:
    Host qc
        HostName <unit-ip>
        Port <port>
        User root
        IdentityFile ~/.ssh/<your-key>
        ProxyCommand python3 /path/to/tetrad/scripts/qc-ssh-proxy.py %h %p
"""

import os
import select
import socket
import sys
import time


def main() -> None:
    host, port = sys.argv[1], int(sys.argv[2])
    sock = socket.create_connection((host, port), timeout=10)
    sock.settimeout(None)
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

    stdin, stdout = sys.stdin.fileno(), sys.stdout.fileno()
    banner_sent = False
    pending = b""

    while True:
        readable, _, _ = select.select([sock, stdin], [], [])
        if sock in readable:
            data = sock.recv(65536)
            if not data:
                return
            os.write(stdout, data)
        if stdin in readable:
            data = os.read(stdin, 65536)
            if not data:
                sock.shutdown(socket.SHUT_WR)
                return
            if banner_sent:
                sock.sendall(data)
                continue
            pending += data
            if b"\n" not in pending:
                continue
            line, _, rest = pending.partition(b"\n")
            for byte in line + b"\n":
                sock.send(bytes([byte]))
                time.sleep(0.002)
            if rest:
                sock.sendall(rest)
            banner_sent = True


if __name__ == "__main__":
    main()
