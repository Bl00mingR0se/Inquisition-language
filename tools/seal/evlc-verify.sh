#!/bin/sh
# The outside lock: run the sealed toolchain only if the seal checks out.
# Usage: evlc-verify.sh TOOLDIR PUBKEY [driver arguments]
# Keep your own copy of this script and of PUBKEY somewhere the build cannot write.
set -u
[ $# -ge 2 ] || { echo "usage: evlc-verify.sh TOOLDIR PUBKEY [args]" >&2; exit 2; }
key=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
cd "$1" || exit 9
shift 2
fail() { echo "SEAL_FAIL $1" >&2; exit 9; }
command -v openssl >/dev/null || fail "openssl is missing"
command -v sha256sum >/dev/null || fail "sha256sum is missing"
openssl dgst -sha256 -verify "$key" -signature seal.sig seal.manifest >/dev/null 2>&1 || fail "bad signature"
sha256sum -c seal.manifest >/dev/null 2>&1 || fail "a file is missing or changed"
for f in inq_driver inq_checker inq_lex inq_parse inq_arm64 evlc-verify.sh; do
  grep -q "  $f\$" seal.manifest || fail "$f is not in the manifest"
done
exec ./inq_driver "$@"
