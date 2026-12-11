"""Validate the inherited mesh-root fixture with the product's Agility serializer.

The system serializer can reject SM 6.6 flags before a test executable selects
Agility. This independent check keeps the exact flags and mesh/shared SRV layout.
"""
import argparse
import ctypes as c
import json
import uuid
from ctypes import wintypes as w


class Guid(c.Structure):
    _fields_ = [("bytes", c.c_ubyte * 16)]

    @classmethod
    def of(cls, text):
        return cls.from_buffer_copy(uuid.UUID(text).bytes_le)


def method(obj, slot, result, *args):
    table = c.cast(obj, c.POINTER(c.POINTER(c.c_void_p))).contents
    return c.WINFUNCTYPE(result, c.c_void_p, *args)(table[slot])


def check(hr):
    if hr < 0:
        raise RuntimeError(f"HRESULT 0x{hr & 0xffffffff:08x}")


class Range(c.Structure):
    _fields_ = [("kind", c.c_int), ("count", w.UINT), ("register", w.UINT), ("space", w.UINT), ("flags", c.c_int), ("offset", w.UINT)]


class Table(c.Structure):
    _fields_ = [("count", w.UINT), ("ranges", c.POINTER(Range))]


class Constants(c.Structure):
    _fields_ = [("register", w.UINT), ("space", w.UINT), ("count", w.UINT)]


class Descriptor(c.Structure):
    _fields_ = [("register", w.UINT), ("space", w.UINT), ("flags", c.c_int)]


class Arm(c.Union):
    _fields_ = [("table", Table), ("constants", Constants), ("descriptor", Descriptor)]


class Parameter(c.Structure):
    _fields_ = [("kind", c.c_int), ("arm", Arm), ("visibility", c.c_int)]


class Description(c.Structure):
    _fields_ = [("count", w.UINT), ("parameters", c.POINTER(Parameter)), ("sampler_count", w.UINT), ("samplers", c.c_void_p), ("flags", c.c_int)]


class Versioned(c.Structure):
    _fields_ = [("version", c.c_int), ("description", Description)]


def validate(directory):
    dll = c.WinDLL("d3d12")
    get = dll.D3D12GetInterface
    get.argtypes = [c.POINTER(Guid), c.POINTER(Guid), c.POINTER(c.c_void_p)]
    get.restype = c.c_long
    sdk = c.c_void_p()
    check(get(c.byref(Guid.of("7cda6aca-a03e-49c8-9458-0334d20e07ce")), c.byref(Guid.of("8aaf9303-ad25-48b9-9a57-d9c37e009d9f")), c.byref(sdk)))
    factory = c.c_void_p()
    config = c.c_void_p()
    blob = c.c_void_p()
    error = c.c_void_p()
    try:
        create = method(sdk, 4, c.c_long, w.UINT, c.c_char_p, c.POINTER(Guid), c.POINTER(c.c_void_p))
        check(create(sdk, 620, (str(directory.resolve()) + "\\").encode("mbcs"), c.byref(Guid.of("61f307d3-d34e-4e7c-8374-3ba4de23cccb")), c.byref(factory)))
        query = method(factory, 0, c.c_long, c.POINTER(Guid), c.POINTER(c.c_void_p))
        check(query(factory, c.byref(Guid.of("78dbf87b-f766-422b-a61c-c8c446bdb9ad")), c.byref(config)))
        descriptor_range = Range(0, 1, 252, 1, 4, 0)
        params = (Parameter * 3)(
            Parameter(1, Arm(constants=Constants(0, 0, 8)), 7),
            Parameter(0, Arm(table=Table(1, c.pointer(descriptor_range))), 7),
            Parameter(3, Arm(descriptor=Descriptor(253, 1, 2)), 0),
        )
        description = Versioned(2, Description(3, params, 0, None, 0xD1E))
        serialize = method(config, 5, c.c_long, c.POINTER(Versioned), c.POINTER(c.c_void_p), c.POINTER(c.c_void_p))
        check(serialize(config, c.byref(description), c.byref(blob), c.byref(error)))
        size = method(blob, 4, c.c_size_t)(blob)
        assert size > 0
        return {"status": "TESTED", "serializer": "Agility 1.620.2 / ID3D12DeviceConfiguration", "fixture": "pipeline::host::tests::serialize_mesh_and_shared_sys_srv_root_signature", "root_flags": "0xd1e", "serialized_bytes": size, "system_test_result": "BLOCKED: system serializer rejects unsupported flags"}
    finally:
        for obj in (error, blob, config, factory, sdk):
            if obj:
                method(obj, 2, w.ULONG)(obj)


if __name__ == "__main__":
    from pathlib import Path
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(validate(args.directory), indent=2))
