#!/usr/bin/env python3
"""Annotated function-level disassembly of the unsqueezed !Draw image.

Wraps an ARM `objdump` (set ARM_OBJDUMP, or have arm-none-eabi-objdump on PATH)
and adds what a raw listing lacks: function boundaries, callers, literal-pool
values, the strings those literals point at, and ARM FPA floating point.

Usage:
  annotate.py IMAGE func ADDR...     print the function(s) containing ADDR
  annotate.py IMAGE refs ADDR...     find literal words and branches to ADDR
"""
import bisect
import os
import re
import shutil
import struct
import subprocess
import sys

BASE = 0x8000
RO_END = 0x39E14
PROLOGUE_MOV_IP_SP = 0xE1A0C00D


def objdump() -> str:
    tool = os.environ.get("ARM_OBJDUMP") or shutil.which("arm-none-eabi-objdump")
    if not tool:
        sys.exit("no ARM objdump: set ARM_OBJDUMP")
    return tool


COND = ["eq", "ne", "cs", "cc", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "", "nv"]
DYADIC = ["adf", "muf", "suf", "rsf", "dvf", "rdf", "pow", "rpw", "rmf", "fml", "fdv", "frd", "pol"]
MONADIC = ["mvf", "mnf", "abs", "rnd", "sqt", "log", "lgn", "exp",
           "sin", "cos", "tan", "asn", "acs", "atn", "urd", "nrm"]
FP_CONST = ["#0", "#1", "#2", "#3", "#4", "#5", "#0.5", "#10"]


def fpa(word: int, addr: int, image: "Image") -> str | None:
    """Decode an ARM FPA instruction, which current binutils no longer does."""
    cond, group, cp = COND[word >> 28], (word >> 24) & 0xF, (word >> 8) & 0xF
    fm = FP_CONST[word & 7] if word & 8 else f"f{word & 7}"
    fn, fd = f"f{(word >> 16) & 7}", f"f{(word >> 12) & 7}"
    rounding = ["", "p", "m", "z"][(word >> 5) & 3]
    if group == 0xE and cp == 1:
        prec = "sde?"[((word >> 19) & 1) << 1 | ((word >> 7) & 1)]
        op = (word >> 20) & 0xF
        rd = (word >> 12) & 0xF
        if not word & 0x10:
            if word & 0x8000:
                return f"{MONADIC[op]}{cond}{prec}{rounding} {fd}, {fm}"
            return f"{DYADIC[op]}{cond}{prec}{rounding} {fd}, {fn}, {fm}" if op < 13 else None
        if rd == 15 and op in (9, 11, 13, 15):
            return f"{ {9: 'cmf', 11: 'cnf', 13: 'cmfe', 15: 'cnfe'}[op]}{cond} {fn}, {fm}"
        if op == 0:
            return f"flt{cond}{prec}{rounding} {fn}, r{rd}"
        if op == 1:
            return f"fix{cond}{rounding} r{rd}, {fm}"
        return None
    if group in (0xC, 0xD) and cp in (1, 2):
        load, up, pre, wb = word >> 20 & 1, word >> 23 & 1, word >> 24 & 1, word >> 21 & 1
        rn, off = (word >> 16) & 0xF, (word & 0xFF) * 4 * (1 if up else -1)
        where = f"[r{rn}, #{off}]{'!' if wb else ''}" if pre else f"[r{rn}], #{off}"
        if cp == 2:
            count = ((word >> 22 & 1) << 1 | (word >> 15 & 1)) or 4
            return f"{'lfm' if load else 'sfm'}{cond} {fd}, {count}, {where}"
        prec = "sdep"[(word >> 22 & 1) << 1 | (word >> 15 & 1)]
        text = f"{'ldf' if load else 'stf'}{cond}{prec} {fd}, {where}"
        if rn == 15 and pre and prec in "sd":
            lit = addr + 8 + off
            text += f"  ; ={image.double(lit) if prec == 'd' else image.single(lit)!r} @{lit:#x}"
        return text
    return None


class Image:
    def __init__(self, path: str) -> None:
        self.path = path
        self.data = open(path, "rb").read()
        self.words = struct.unpack(f"<{len(self.data) // 4}I", self.data[: len(self.data) & ~3])
        self.calls: dict[int, list[int]] = {}
        starts = set()
        for i in range((RO_END - BASE) // 4):
            word, addr = self.words[i], BASE + i * 4
            if word == PROLOGUE_MOV_IP_SP:
                starts.add(addr)
            if (word >> 24) & 0xF in (0xA, 0xB) and word >> 28 != 0xF:
                off = word & 0xFFFFFF
                off -= (off & 0x800000) << 1
                target = addr + 8 + off * 4
                if BASE <= target < RO_END:
                    self.calls.setdefault(target, []).append(addr)
                    if (word >> 24) & 0xF == 0xB:
                        starts.add(target)
        self.starts = sorted(starts)

    def word(self, addr: int) -> int | None:
        i = (addr - BASE) // 4
        return self.words[i] if 0 <= i < len(self.words) else None

    def double(self, addr: int) -> float:
        """FPA doubles store the most significant word first."""
        return struct.unpack(">d", struct.pack(">2I", self.word(addr), self.word(addr + 4)))[0]

    def single(self, addr: int) -> float:
        return struct.unpack("<f", struct.pack("<I", self.word(addr)))[0]

    def string(self, addr: int) -> str | None:
        off = addr - BASE
        if not 0 <= off < len(self.data):
            return None
        raw = self.data[off : off + 80].split(b"\0", 1)[0]
        if len(raw) >= 2 and all(32 <= c < 127 for c in raw):
            return raw.decode()
        return None

    def bounds(self, addr: int) -> tuple[int, int]:
        i = bisect.bisect_right(self.starts, addr)
        return self.starts[i - 1], self.starts[i] if i < len(self.starts) else RO_END

    def note(self, line: str) -> str:
        m = re.search(r"@ 0x([0-9a-f]+)$|\[pc.*?@ 0x([0-9a-f]+)", line)
        if not m:
            return line
        target = int(m[1] or m[2], 16)
        text = self.string(target)
        if "ldr" in line and "[pc" in line:
            value = self.word(target)
            if value is None:
                return line
            text = self.string(value)
            return f"{line}  ; ={value:#x} ({value})" + (f" {text!r}" if text else "")
        return line + (f"  ; {text!r}" if text else "")

    def func(self, addr: int) -> None:
        lo, hi = self.bounds(addr)
        callers = [f"{self.bounds(c)[0]:#x}@{c:#x}" for c in self.calls.get(lo, [])]
        print(f"\n=== {lo:#x}..{hi:#x}  callers: {' '.join(callers) or 'none (pointer or export)'}")
        out = subprocess.run(
            [objdump(), "-D", "-b", "binary", "-m", "armv4", f"--adjust-vma={BASE:#x}",
             f"--start-address={lo:#x}", f"--stop-address={hi:#x}", self.path],
            capture_output=True, text=True, check=True).stdout
        for line in out.splitlines():
            if re.match(r"\s+[0-9a-f]+:\t", line):
                at = int(line.split(":")[0], 16)
                text = fpa(self.word(at), at, self)
                print(f"{at:x}: {self.word(at):08x} {text}" if text
                      else self.note(re.sub(r"\s+", " ", line).strip()))

    def refs(self, addr: int) -> None:
        print(f"\n=== refs to {addr:#x} ({self.string(addr)!r})")
        for i, word in enumerate(self.words):
            if word == addr:
                where = BASE + i * 4
                near = f" near function {self.bounds(where)[0]:#x}" if where < RO_END else " (data)"
                print(f"literal {where:#x}{near}")
        for site in self.calls.get(addr, []):
            print(f"branch {site:#x} in {self.bounds(site)[0]:#x}")


def main() -> None:
    if len(sys.argv) < 4 or sys.argv[2] not in ("func", "refs"):
        sys.exit(__doc__)
    image = Image(sys.argv[1])
    for arg in sys.argv[3:]:
        getattr(image, sys.argv[2])(int(arg, 16))


if __name__ == "__main__":
    main()
