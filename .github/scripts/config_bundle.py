"""Builds the remote configuration bundle (see crates/core/src/remote.rs) from data/.

Usage: config_bundle.py <out.json> <generated>
`generated` is an RFC 3339 UTC time (the last commit that touched data/); apps replace their
cached bundle only with a newer one. Sign the output with `tauri signer sign`.
"""

import json
import pathlib
import sys

out, generated = sys.argv[1], sys.argv[2]
data = pathlib.Path("data")
bundle = {
    "schema": 1,
    "generated": generated,
    "catalog": (data / "platforms.toml").read_text(encoding="utf-8"),
    "seeds": json.loads((data / "seeds.json").read_text(encoding="utf-8")),
    "certs": {p.stem: p.read_text(encoding="utf-8") for p in sorted((data / "certs").glob("*.pem"))},
}
pathlib.Path(out).parent.mkdir(parents=True, exist_ok=True)
with open(out, "w", encoding="utf-8") as f:
    json.dump(bundle, f, ensure_ascii=False, separators=(",", ":"))
print(f"{out}: {len(bundle['certs'])} certs, generated {generated}")
