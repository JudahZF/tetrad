#!/usr/bin/env python3
"""Locate Tetrad's existing ZenUI reads in a downloaded CorOS package, offline.

This prints candidate addresses, never table contents. It does not enable a
firmware profile. A unique byte match still needs a check of the code using it.
"""

import argparse
import hashlib
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile

SITES = Path(__file__).resolve().parents[2] / "crates/tetrad-firmware/data/v4_1_1_sites.tsv"
REFERENCE = "c3c2d0a645443948bf4ffd7a9a2222911a548a773c8e09c218af1aeed65c09d7"
MAX_IMAGE = 1024 * 1024 * 1024
MAX_ZENUI = 96 * 1024 * 1024


def segments(data: bytes) -> list[tuple[int, int, int]]:
    """File offset, VA and file-backed size of each ELF32 ARM load segment."""
    if data[:6] != b"\x7fELF\x01\x01" or struct.unpack_from("<H", data, 18)[0] != 40:
        raise ValueError("Expected a little-endian ELF32 ARM image")
    offset = struct.unpack_from("<I", data, 28)[0]
    stride, count = struct.unpack_from("<HH", data, 42)
    if stride != 32 or count > 128:
        raise ValueError("Invalid program header table")
    loads = []
    for i in range(count):
        kind, start, va, _, size = struct.unpack_from("<5I", data, offset + i * stride)
        if kind == 1:
            if start + size > len(data) or va + size > 1 << 32:
                raise ValueError("Invalid load segment")
            loads.append((start, va, size))
    if not loads:
        raise ValueError("No load segments")
    return loads


def locate(candidate: bytes, loads: list[tuple[int, int, int]], table: bytes) -> int | str:
    """Return a VA only if exactly one loadable copy exists."""
    match = None
    for start, base, span in loads:
        index = candidate.find(table, start, start + span)
        if index < 0:
            continue
        if match is not None or candidate.find(table, index + 1, start + span) >= 0:
            return "ambiguous"
        match = base + index - start
    return match if match is not None else "missing"


def compare(reference: bytes, candidate: bytes) -> None:
    old, new = segments(reference), segments(candidate)
    print("# 4.1.0 VA\tlength\tcandidate VA or status\tevidence\tsite")
    for line in SITES.read_text().splitlines():
        if line.startswith("#"):
            continue
        address, length, _, _, name = line.split("\t", 4)
        va, size = int(address, 16), int(length, 16)
        (start, base, span), = [
            load for load in old if load[1] <= va and va + size <= load[1] + load[2]
        ]
        source = start + va - base
        result = locate(candidate, new, reference[source:source + size])
        evidence = "table"
        # For short, repeated tables, try the surrounding data as well. A
        # changed neighbour tells us nothing about which copy is correct.
        if result == "ambiguous":
            for pad in (32, 128, 512):
                before = min(va - base, pad)
                end = min(start + span, source + size + pad)
                context = locate(candidate, new, reference[source - before:end])
                if context == "missing":
                    break
                if isinstance(context, int):
                    result = context + before
                    evidence = f"context-{pad}"
                    break
        value = f"0x{result:08x}" if isinstance(result, int) else result
        print(address, length, value, evidence, name, sep="\t")


def inspect(package: Path, work: Path) -> bytes:
    # Only copy the regular image member. Never extract paths or run package code.
    with tarfile.open(package, "r|gz") as archive:
        for item in archive:
            if item.name not in ("rootfs.ext3", "./rootfs.ext3"):
                continue
            if not item.isfile() or not 0 < item.size <= MAX_IMAGE:
                raise ValueError("Invalid or oversized rootfs.ext3")
            with archive.extractfile(item) as src, (work / "rootfs").open("xb") as dst:
                shutil.copyfileobj(src, dst)
            break
        else:
            raise ValueError("Missing rootfs.ext3")
    # debugfs opens read-only by default. It can return 0 even for a missing file.
    for path in ("/opt/neuraldsp/ZenUI", "/usr/bin/loadsharc_SC589",
                 "/etc/init.d/S80drvinit", "/opt/neuraldsp/sysupdate_run.sh"):
        name = Path(path).name
        subprocess.run(["debugfs", "-R", f"dump {path} {name}", "rootfs"],
                       cwd=work, check=True)
        file = work / name
        if not file.is_file() or not 0 < file.stat().st_size <= MAX_ZENUI:
            raise ValueError(f"Missing or oversized {path}")
        algorithm = "md5" if name in ("S80drvinit", "sysupdate_run.sh") else "sha256"
        with file.open("rb") as src:
            print("#", path, algorithm, hashlib.file_digest(src, algorithm).hexdigest())
    return (work / "ZenUI").read_bytes()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zenui_410", type=Path)
    parser.add_argument("update_bin", type=Path)
    args = parser.parse_args()
    with args.zenui_410.open("rb") as src:
        reference = src.read(MAX_ZENUI + 1)
    if hashlib.sha256(reference).hexdigest() != REFERENCE:
        sys.exit("Expected the original CorOS 4.1.0 ZenUI as the first argument")
    with tempfile.TemporaryDirectory() as work:
        compare(reference, inspect(args.update_bin, Path(work)))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, struct.error, tarfile.TarError, subprocess.CalledProcessError) as e:
        sys.exit(str(e))
