#!/usr/bin/env bash
set -euo pipefail

project_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)

# Match the rs-infra-ci coverage task so LLVM can attribute executed inline
# functions whose coverage records would otherwise be discarded at link time.
if [[ ${CARGO_ENCODED_RUSTFLAGS+x} ]]; then
    export CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:+${CARGO_ENCODED_RUSTFLAGS}$'\x1f'}-Clink-dead-code"
else
    export RUSTFLAGS="${RUSTFLAGS:+${RUSTFLAGS} }-Clink-dead-code"
fi

exec "$project_root/.infra/bootstrap.sh" .infra/bin/coverage.sh "$@"
