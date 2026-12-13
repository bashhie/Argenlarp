"""Read the pinned title's existing viewport records; never write game memory.

Offsets are source-verified in VODKA ad61e457 crates/larp-game/src/hooks.rs.
The title build must independently match b99f876b... in the launch log. This
records both viewport slots; it does not assume that a foreground screenshot
proves a fixed camera, weather, time or complete simulation equivalence.
"""
import argparse
import ctypes as c
from ctypes import wintypes as w
import json
import math
from pathlib import Path
import struct
import time


class Module(c.Structure):
    _fields_=[("size",w.DWORD),("id",w.DWORD),("pid",w.DWORD),("global_count",w.DWORD),
        ("process_count",w.DWORD),("base",c.c_void_p),("bytes",w.DWORD),("handle",w.HMODULE),
        ("name",w.WCHAR*256),("path",w.WCHAR*260)]


def capture(pid,seconds,output):
    k=c.WinDLL("kernel32",use_last_error=True)
    k.CreateToolhelp32Snapshot.argtypes=[w.DWORD,w.DWORD];k.CreateToolhelp32Snapshot.restype=w.HANDLE
    k.Module32FirstW.argtypes=[w.HANDLE,c.POINTER(Module)];k.Module32NextW.argtypes=k.Module32FirstW.argtypes
    k.OpenProcess.argtypes=[w.DWORD,w.BOOL,w.DWORD];k.OpenProcess.restype=w.HANDLE
    k.ReadProcessMemory.argtypes=[w.HANDLE,c.c_void_p,c.c_void_p,c.c_size_t,c.POINTER(c.c_size_t)]
    k.CloseHandle.argtypes=[w.HANDLE]
    snapshot=k.CreateToolhelp32Snapshot(0x18,pid)
    if snapshot==c.c_void_p(-1).value:raise c.WinError(c.get_last_error())
    module=Module();module.size=c.sizeof(Module);found=[]
    try:
        ok=k.Module32FirstW(snapshot,c.byref(module))
        while ok:
            if module.name.lower().startswith("larp-image"):found.append((module.base,module.name,module.path))
            ok=k.Module32NextW(snapshot,c.byref(module))
    finally:k.CloseHandle(snapshot)
    if len(found)!=1:raise ValueError(f"Expected one mapped title image, found {len(found)}")
    base,name,path=found[0]
    process=k.OpenProcess(0x10|0x1000,False,pid)
    if not process:raise c.WinError(c.get_last_error())
    def read(address,size):
        b=c.create_string_buffer(size);n=c.c_size_t()
        if not k.ReadProcessMemory(process,address,b,size,c.byref(n)) or n.value!=size:
            raise c.WinError(c.get_last_error())
        return b.raw
    samples=[];began=time.monotonic()
    try:
        while time.monotonic()-began<seconds:
            indices=struct.unpack("<2i",read(base+0xA210D10,8))
            cameras=[]
            for index in indices:
                if not 0<=index<16:raise ValueError(f"Invalid viewport index: {index}")
                record=base+0xA94BBB0+index*0x730
                matrix=list(struct.unpack("<16f",read(record+0xC0,64)))
                perspective=list(struct.unpack("<4f",read(record+0x6D0,16)))
                if not all(math.isfinite(x) for x in matrix+perspective):raise ValueError("Invalid viewport floats")
                cameras.append(dict(index=index,matrix=matrix,perspective=perspective))
            samples.append(dict(elapsed_s=time.monotonic()-began,cameras=cameras))
            time.sleep(.1)
    finally:k.CloseHandle(process)
    first=samples[0]["cameras"];delta=[0.,0.]
    for sample in samples:
        for slot in range(2):
            delta[slot]=max(delta[slot],max(abs(a-b) for a,b in zip(first[slot]["matrix"],sample["cameras"][slot]["matrix"])))
    result=dict(pid=pid,module=name,module_path=path,base=hex(base),seconds=seconds,
        source="VODKA ad61e457 Viewports, pinned title 1.0.2.1; read-only process memory",
        maximum_matrix_delta=delta,stable=all(x<1e-5 for x in delta),samples=samples)
    with output.open("x",encoding="utf-8") as f:json.dump(result,f,indent=2)
    print(json.dumps({key:value for key,value in result.items() if key!="samples"}))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--pid",type=int,required=True)
    p.add_argument("--seconds",type=float,default=125);p.add_argument("--output",type=Path,required=True)
    a=p.parse_args();capture(a.pid,a.seconds,a.output)
