# Runtime Center: Mod Tools and World

Status: ambient crowd and traffic density are **IMPLEMENTED** for the recognized executable. Entity spawning, deletion, placement, weather, time and free-camera tools remain **NOT IMPLEMENTED**.

The continuation investigation checked entity pools in `vehicle.rs`, the build hook table, settings serialization, DirectStorage, frame jobs, script events and upstream population work in [larpcity/larp#2563](https://github.com/larpcity/larp/pull/2563). The local executable has the exact BLAKE3 identity `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`. Read-only disassembly confirms the ambient pedestrian getter at RVA `0x4ed4f00`, the road-traffic getter at `0x513f300`, and the parked-traffic getter at `0x4f566a0`. Their callers consume density factors; the getters take no arguments. The wrappers use the ordinary Win64 calling convention with compiler-generated stack/unwind information.

F10 exposes reduction-only choices 0%, 25%, 50%, 75% and 100%. They multiply the title's existing density result on its own calling thread. They do not walk an entity pool, create/delete actors, change entity limits or alter streaming ownership. Existing actors retire through the title's lifecycle, so changes are gradual. Crowd and traffic are independent, with one atomic request per control. Traffic requires both getter hooks; a failed group is rolled back before the title starts. Signature/build mismatches disable the corresponding control. No new environment variables were added.

Two other upstream candidates were deliberately excluded: the desired-pedestrian-cap function at `0x40580`, which participates in shared pool budgeting, and scenario-pedestrian density at `0xe9f40`, whose scripted ownership contract is unverified. This implementation retains both. Static caller checks do not prove mission safety or a measurable performance gain: population counts, mission behavior and visual effects still require an actual gameplay run, recorded separately in [continuation validation](f10-continuation-validation.md).

The compatibility layer exposes imported console services and selected, checked title hooks. It does not expose an engine scripting/native registry. Source inspection found:

| Existing interface | Actual scope | Missing contract |
| --- | --- | --- |
| `crates/larp-hle/src/vehicle.rs`: `seat`, `equipped_weapon_hash`, camera/input hooks | Observes the player's current state and adjusts existing input behavior | No entity creation, mutation, handle validation, ownership or deletion |
| `crates/larp-hle/src/modules/dstorage.rs` | Schedules file reads and decompression for requests already made by the title | No model identifier catalog, model availability check, asset request/completion/cancellation or release service |
| `apps/larp/src/mods.rs` and `gameinput.rs::menu_share` | Loads optional external modules and exchanges input through the existing trainer page | No typed engine entity service; loading a DLL cannot establish safe ownership or cleanup |
| `crates/larp-hle/src/scriptevents.rs` | Bounded receivers for verified UI event hashes; unrelated events forward to the title | No general script-native invocation or title-thread task scheduler |
| `crates/larp-game/src/hooks.rs` | Build-specific settings, rendering, input and subsystem hooks | No supported world/entity lifecycle or weather/time/camera service |

A safe implementation needs a title-thread scheduling API; a validated model catalog and asynchronous load/cancel/release API; generation-checked entity handles; bounded creation and ownership registration; transform/query/delete APIs; and cleanup on world transition, failed load, disconnect and shutdown. World controls also need a state ownership/restoration contract.

None of those contracts can be inferred from a readable vehicle pointer or a GPU resource handle. The center therefore exposes the working first-person and input controls, diagnostics and resource counters, and provides no inactive spawn or world controls. It does not patch archives, inject arbitrary native calls, overwrite saves, or clear caches.
