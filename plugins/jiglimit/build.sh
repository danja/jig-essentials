#!/usr/bin/env bash
# plugins/jiglimit/build.sh
set -euo pipefail
exec bash "$(dirname "${BASH_SOURCE[0]}")/../../bin/build-plugin.sh" jiglimit
