"""Compatibility entry point for the single VODKA-derived ArgenLARP packaging path.

Requires --runtime, --launcher, --gameplay and --output. The runtime directory
must contain the directly built argenlarp.exe with the original ArgenLARP F10.
"""
import runpy
from pathlib import Path

if __name__ == "__main__":
    runpy.run_path(str(Path(__file__).with_name("package-release.py")), run_name="__main__")
