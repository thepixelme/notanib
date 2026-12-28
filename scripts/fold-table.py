#!/usr/bin/env python3
"""Writes crates/core/src/fold/table.rs: letters without case or accents.

    python3 scripts/fold-table.py > crates/core/src/fold/table.rs
"""
import unicodedata

RANGES = [("LATIN", 0xC0, 0x250), ("GREEK_CYRILLIC", 0x370, 0x530), ("MORE", 0x1E00, 0x2000)]
# Letters Unicode doesn't take apart, but that people type as these.
ALIKE = {"đ": "d", "ð": "d", "ø": "o", "ł": "l", "ħ": "h", "ı": "i", "ŧ": "t", "ŀ": "l", "ς": "σ"}


def fold(c):
    parts = unicodedata.normalize("NFD", c.lower())
    base = "".join(p for p in parts if not unicodedata.combining(p))
    base = ALIKE.get(base, base)
    return base if len(base) == 1 else c


print("//! Made by scripts/fold-table.py from Unicode", unicodedata.unidata_version + ".")
for name, start, end in RANGES:
    print(f"\n/// U+{start:04X} to U+{end - 1:04X}, one letter each.")
    print(f'pub const {name}: &str = "\\')
    chars = [f"\\u{{{ord(fold(chr(c))):x}}}" if not fold(chr(c)).isalpha() else fold(chr(c)) for c in range(start, end)]
    for i in range(0, len(chars), 48):
        print("".join(chars[i : i + 48]) + "\\")
    print('";')
