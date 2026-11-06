#!/usr/bin/env python3
"""Shim that delegates dynamic_island_gtk.py invocations to the Rust binary."""
import os
import sys

RUST_BIN = os.path.join(
    os.path.dirname(os.path.abspath(__file__)),
    "dynamic_island_rs",
    "target",
    "release",
    "dynamic-island",
)

if __name__ == "__main__":
    os.execv(RUST_BIN, [RUST_BIN, *sys.argv[1:]])
