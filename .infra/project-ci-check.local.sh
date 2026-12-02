#!/usr/bin/env bash
set -euo pipefail

project_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
python3 - "$project_root/.infra/ci/cargo-matrix.json" <<'PY'
import json
import sys
from pathlib import Path


matrix_path = Path(sys.argv[1])
with matrix_path.open(encoding="utf-8") as matrix_file:
    checks = json.load(matrix_file)["checks"]

expected = {
    "natural-json-time": {"time", "natural-json"},
    "natural-json-time-large-dates": {"time", "natural-json", "large-dates"},
}
errors = []

for name, features in expected.items():
    matching = [check for check in checks if check.get("name") == name]
    if len(matching) != 1:
        errors.append(f"{name}: expected exactly one matrix entry, found {len(matching)}")
        continue

    check = matching[0]
    if check.get("defaultFeatures") is not False:
        errors.append(f"{name}: defaultFeatures must be false")
    if check.get("commands") != ["test"]:
        errors.append(f"{name}: commands must be exactly [\"test\"]")
    actual_features = check.get("features")
    if not isinstance(actual_features, list) or len(actual_features) != len(set(actual_features)):
        errors.append(f"{name}: features must be a duplicate-free list")
    elif set(actual_features) != features:
        errors.append(f"{name}: expected features {sorted(features)}, found {sorted(actual_features)}")

if errors:
    print("cargo matrix validation failed:", file=sys.stderr)
    for error in errors:
        print(f"- {error}", file=sys.stderr)
    sys.exit(1)

print("cargo matrix temporal feature entries are valid")
PY
