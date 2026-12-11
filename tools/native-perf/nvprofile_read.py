"""Read the existing NVIDIA shader-heap profile without creating or changing it.

The pinned runtime writes this setting during device startup. A benchmark must
check it first because the performance program forbids driver-profile changes.
NVAPI definitions match the pinned runtime's nvprofile.rs and NVIDIA's V1 ABI.
"""
from __future__ import annotations

import argparse
import ctypes as c
import json
from pathlib import Path


class Application(c.Structure):
    _fields_ = [("version", c.c_uint32), ("predefined", c.c_uint32),
                ("name", c.c_uint16 * 2048), ("friendly", c.c_uint16 * 2048),
                ("launcher", c.c_uint16 * 2048)]


class Value(c.Structure):
    _fields_ = [("dword", c.c_uint32), ("rest", c.c_ubyte * 4096)]


class Setting(c.Structure):
    _fields_ = [("version", c.c_uint32), ("name", c.c_uint16 * 2048),
                ("id", c.c_uint32), ("kind", c.c_uint32), ("location", c.c_uint32),
                ("current_predefined", c.c_uint32), ("predefined_valid", c.c_uint32),
                ("predefined", Value), ("current", Value)]


def inspect(executable: Path) -> dict:
    assert c.sizeof(Application) == 12296 and c.sizeof(Setting) == 12320
    library = c.CDLL("nvapi64.dll")
    query = library.nvapi_QueryInterface
    query.argtypes, query.restype = [c.c_uint32], c.c_void_p

    def function(number, *args):
        address = query(number)
        if not address:
            raise RuntimeError(f"NVAPI interface missing: {number:#x}")
        return c.CFUNCTYPE(c.c_int32, *args)(address)

    initialize = function(0x0150E828)
    create = function(0x0694D52E, c.POINTER(c.c_void_p))
    destroy = function(0xDAD9CFF8, c.c_void_p)
    load = function(0x375DBD6B, c.c_void_p)
    find = function(0xEEE566B2, c.c_void_p, c.c_wchar_p,
                    c.POINTER(c.c_void_p), c.POINTER(Application))
    get = function(0x73BF8338, c.c_void_p, c.c_void_p, c.c_uint32, c.POINTER(Setting))

    def check(status, operation):
        if status:
            raise RuntimeError(f"{operation}: NVAPI status {status}")

    check(initialize(), "initialize")
    session = c.c_void_p()
    check(create(c.byref(session)), "create read session")
    try:
        check(load(session), "load read session")
        profile = c.c_void_p()
        application = Application()
        application.version = c.sizeof(Application) | (1 << 16)
        status = find(session, str(executable.resolve()), c.byref(profile), c.byref(application))
        result = {"executable": str(executable.resolve()), "read_only": True,
                  "application_status": status, "setting_id": "0x001abc0f"}
        if status:
            return result | {"runtime_would_change_profile": True}
        setting = Setting()
        setting.version = c.sizeof(Setting) | (1 << 16)
        status = get(session, profile, 0x001ABC0F, c.byref(setting))
        ready = status == 0 and setting.kind == 0 and bool(setting.current.dword & 0x40000000)
        return result | {"setting_status": status, "value": f"0x{setting.current.dword:08x}",
                         "runtime_would_change_profile": not ready}
    finally:
        destroy(session)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    args = parser.parse_args()
    print(json.dumps(inspect(args.executable), indent=2))
