#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
bash macos/build.sh
open "$PWD/dist"
