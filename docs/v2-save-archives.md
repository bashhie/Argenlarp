# ArgenLARP V2 save archives

The launcher’s **Save Games** page operates on the selected title’s existing
`<data>/<TitleId>/saves` directory. It does not migrate persistent local
`storage`, settings, caches, game assets or credentials. Use the established
data folder when updating. The integration is `xgamesave-v1`; legacy/unversioned
save directories must first be migrated by the runtime that owns them.

Choose **Export Save (.ZIP)** with the game closed. The native Save dialog
chooses a new destination. Export never overwrites an existing archive. Every
member and the completed archive are read and verified before publication.
Stored ZIP entries are intentional: small save backups need no compression and
cannot trigger the importer’s compression-ratio limit on highly repetitive data.

Choose **Import Save (.ZIP)** to inspect an archive. The preview lists its game
ID, provider/profile/container directories, file names, sizes, destination and
existing-file count. **Back up & import saves** explicitly replaces the complete
selected title’s save tree. All existing slots are retained under
`<data>/<TitleId>/.argenlarp-save-backups/<transaction>/original`.
ZIPs without an ArgenLARP manifest are preview-only. No automatic destructive
mapping is inferred for them.

Schema 1 has this layout (no explicit directory members):

```text
ArgenLARP-Save-Backup/
  manifest.json
  saves/<16-hex-user>/<service>/<container~hash>/v<positive-number>/manifest
  saves/<16-hex-user>/<service>/<container~hash>/v<positive-number>/0
  saves/<16-hex-user>/<service>/<container~hash>/v<positive-number>/1
```

The JSON manifest contains `format`, `schemaVersion`, `integration`,
`runtimeVersion`, `titleId`, `exportedAt` (Unix seconds) and `files` with `path`,
`bytes` and `sha256`. Paths are relative to `saves/`. SHA-256 is verified in
addition to the ZIP CRC; it provides integrity, not publisher authentication.
Only schema 1 is supported. A different runtime version is accepted with this
same save integration/schema. Unknown schema versions are refused.

Limits: 4,096 files, 256 MiB per file, 512 MiB expanded save data, 1 MiB manifest,
12 filesystem nesting levels, and 200:1 compression ratio above 1 MiB. ZIP64,
multi-disk, encrypted entries, links, special files, case collisions, unsafe
Windows names, absolute/traversing paths, scripts and nested archives are refused.
Entries are streamed to newly created files in a separate staging tree and their
actual byte counts are bounded. The runtime’s binary container manifest and
numbered blobs are checked before replacement. Symlinks/junctions in destination
paths are refused.

The game and launcher use an OS file lock beside `saves` for the full operation.
This covers separate V2 launcher instances and direct V2 runtime launches. The
launcher also refuses save operations while `argenlarp.exe` or known older `larp.exe`/`vodka.exe`
processes are open; older renamed runtimes must be closed manually. Locked files
cause a failure with the original preserved.

Before commit, the archive hash and live-save revision must match their preview.
A flushed journal precedes the directory renames. A failed commit restores the
original directory, retaining failed new data and diagnostics. A process crash
leaves the journal; **Recover previous saves** completes rollback before another
launch. The V2 launcher blocks Play while that journal is pending. Recovery is
idempotent; it never deletes an original archive, old backup or interrupted tree.

Automated evidence includes valid export/import, declined replacement, changed
archive/destination, CRC/SHA failures, malformed paths, duplicate case variants,
decompression limits, links, invalid XGameSave manifests, both commit boundaries
and recovery from a simulated process interruption. The native production test
also exercises the actual Windows ZIP picker and preview cancellation.
