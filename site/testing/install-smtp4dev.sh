#!/usr/bin/env bash
set -euo pipefail

# Installs the smtp4dev Linux release binary on a GitHub Actions runner and
# appends its directory to GITHUB_PATH so the fixture tests can spawn it.
version="${SMTP4DEV_VERSION:-3.19.0}"
asset="Rnwood.Smtp4dev-linux-x64-${version}.zip"
url="https://github.com/smtp4dev/smtp4dev.github.io/releases/download/${version}/${asset}"
dir="${RUNNER_TEMP:-/tmp}/smtp4dev-${version}"

mkdir -p "$dir"
curl -fsSL "$url" -o "$dir/smtp4dev.zip"
unzip -q -o "$dir/smtp4dev.zip" -d "$dir"
chmod +x "$dir/smtp4dev"
echo "$dir" >> "$GITHUB_PATH"
echo "Installed smtp4dev ${version} to ${dir}"
ls -la "$dir" | head -20
