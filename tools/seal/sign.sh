#!/bin/sh
# sign.sh DIR [ALIAS]: list the toolchain in DIR and sign the list with the phone's key.
# SEAL_SIGN overrides the signing command (reads stdin, writes the signature).
set -eu
cd "$1"
alias=${2:-evlc-seal}
files="evlc-verify.sh $(ls inq_* | grep -v '\.' )"
sha256sum $files > seal.manifest
if [ -n "${SEAL_SIGN:-}" ]; then
  sh -c "$SEAL_SIGN" < seal.manifest > seal.sig
else
  termux-keystore sign "$alias" SHA256withRSA < seal.manifest > seal.sig
fi
openssl dgst -sha256 -verify seal.pub -signature seal.sig seal.manifest
