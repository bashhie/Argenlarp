"""Vendor reviewed immutable schema/locales; preserve the historical upstream pin."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]


def vendor(runtime):
    upstream = "88d765f726927340520885a15d95ec960cc3e2ce"
    mappings = {
        "crates/larp-game/src/settings.rs": "argenlarp-integration/runtime-extreme/settings.rs",
        "crates/larp-hle/src/runtime.rs": "argenlarp-integration/runtime-extreme/runtime.rs",
        "launcher/src/locales/extra.ts": "launcher/src/locales/extra.ts",
        "launcher/src/locales/zh-CN.ts": "launcher/src/locales/zh-CN.ts",
        "launcher/src/i18n.ts": "launcher/src/i18n.ts",
    }
    records = []
    for source, destination in mappings.items():
        data = subprocess.check_output(["git", "-C", str(runtime), "show", upstream + ":" + source])
        target = ROOT / destination
        if target.exists():
            raise ValueError("Preserve existing input: " + str(target))
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        records.append(dict(source=source, destination=destination, sha256=hashlib.sha256(data).hexdigest()))
    record = ROOT / "argenlarp-integration/runtime-extreme/vendor-provenance.json"
    record.write_text(json.dumps(dict(upstream_commit=upstream, historical_pin="901ec6ca149c3440dbd732abfc98f64d00438ffe",
                                     license="GPL-3.0-or-later", inputs=records), indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    vendor(parser.parse_args().runtime)
