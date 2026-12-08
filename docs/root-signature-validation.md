# Root-signature initialization

The local snapshot's eight-thread test failed with HRESULT `0x80070057`
(`E_INVALIDARG`) during `D3D12SerializeVersionedRootSignature`, before native
creation. The Windows 10 system serializer returned exactly:

```text
Unsupported bit-flag set (root signature flags c00).
```

The production description uses version 1.1 and SM 6.6 direct resource and sampler
heap indexing (`0x400 | 0x800`). The original test executable had none of the
application's Agility exports, so Windows selected its system runtime: root
signature 1.1 and binding tier 3 were available, but SM support stopped at 6.5.
The same RTX 5060 Ti with driver 621.47 reports SM 6.6 under Agility SDK 620.
Selecting only an Agility device factory is insufficient: the global serializer
also needs `ApplyToGlobalState` before the test creates any devices.

Parameters, descriptor ranges and static samplers were inspected. The failing
fixture contains one fully initialized four-DWORD constant at b0/space0 with ALL
visibility, no ranges and no samplers. Its arrays outlive synchronous hashing and
serialization. Production descriptor ranges remain in stable `Box` allocations
while the parameter vector grows; sampler descriptions initialize every field.
The production flags and root layout are preserved. This is a test-runtime
preparation failure, not an invalid root layout or evidence of unsupported GPU
hardware. A flags-zero control succeeded on the system runtime; each direct
indexing flag failed separately there and succeeded under the selected Agility
runtime. Debug-layer messages were captured; the valid cases had no ERROR or
CORRUPTION messages.

The corrected local-copy test passed both its content-key test and eight-thread
creation test, with exactly one native initialization. The original reference
snapshot is unchanged. The upstream port adds a cache before serialization while
retaining upstream's cache by serialized bytes and device. Failures are removed
with an identity check so subsequent calls retry; successful entries keep their
device alive through the native child. Serialized bytes, sampler-place suffixes
and pipeline blob names retain their upstream meanings.

Tests cover every descriptor-range and sampler field, root union types, visibility,
flags, pointer independence, concurrent initialization, shared byte ownership,
unchanged serialized bytes and retrying invalid descriptions. The native test
runs its hardware assertions in a child test process so another unit test cannot
initialize the global D3D12 runtime first. It uses a capable system runtime where
available, otherwise the application's SDK 620 placed in `D3D12` beside the test
executable. It fails with a clear requirement if SM 6.6 is unavailable; it does not
skip the assertions or remove production flags.

A debug-build synthetic measurement of 2,000 repeated simple descriptions took
4,064 microseconds through upstream serialization plus its byte cache and 1,493
microseconds through the description cache on this machine. This measures this
specific CPU path, not gameplay or FPS. Root-cache performance is not a gameplay
benchmark.
