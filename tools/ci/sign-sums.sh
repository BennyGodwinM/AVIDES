#!/usr/bin/env bash
# Sign <dir>/SHA256SUMS.txt with the release key: tools/ci/sign-sums.sh <dir>
# MINISIGN_SECRET_KEY holds the text of a password-less minisign secret key (RELEASING.md).
# While packaging/update-key.pub has no key, unsigned releases are allowed. Once it has one, a tagged
# release without the secret fails, because installed apps would refuse the update.
set -euo pipefail
dir=${1:?directory holding SHA256SUMS.txt}
pub=$(grep -m1 -E '^RW[A-Za-z0-9+/]{54}$' "$(dirname "$0")/../../packaging/update-key.pub" || true)
if [ -z "${MINISIGN_SECRET_KEY:-}" ]; then
  if [ -n "$pub" ] && [[ "${GITHUB_REF:-}" == refs/tags/* ]]; then
    echo "::error::packaging/update-key.pub has a key but the MINISIGN_SECRET_KEY secret is not set"
    exit 1
  fi
  echo "no signing key secret: SHA256SUMS.txt is not signed"
  exit 0
fi
command -v minisign >/dev/null || { sudo apt-get update -qq && sudo apt-get install -y -qq minisign; }
key=$(mktemp)
trap 'rm -f "$key"' EXIT
printf '%s\n' "$MINISIGN_SECRET_KEY" > "$key"
minisign -S -s "$key" -m "$dir/SHA256SUMS.txt" -t "AVIDES ${GITHUB_REF_NAME:-preview}"
# Proves the secret matches the key that is built into the app.
if [ -n "$pub" ]; then minisign -V -P "$pub" -m "$dir/SHA256SUMS.txt"; fi
