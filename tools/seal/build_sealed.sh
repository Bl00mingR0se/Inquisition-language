#!/bin/sh
# build_sealed.sh TOOLDIR MODULUS_HEX OUTDIR
# Writes OUTDIR/inq_driver (refuses to start unsealed), evlc-verify.sh and seal.pub.
# TOOLDIR holds a working toolchain (inq_driver and its stages); it compiles the
# sealed driver, and its stages are copied next to it.
set -eu
[ $# -eq 3 ] || { echo "usage: build_sealed.sh TOOLDIR MODULUS_HEX OUTDIR" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
n=$(printf %s "${2#Modulus=}" | tr 'A-F' 'a-f')
case $n in *[!0-9a-f]*|'') echo "modulus must be hex" >&2; exit 2;; esac
case ${#n} in 512|768|1024) ;; *) echo "need a 2048, 3072 or 4096 bit modulus" >&2; exit 2;; esac
tools=$(cd "$1" && pwd)
mkdir -p "$3"; out=$(cd "$3" && pwd)
[ "$tools" != "$out" ] || { echo "OUTDIR must not be TOOLDIR" >&2; exit 2; }
src="$out/inq_driver_sealed.inq"
d="$root/selfhost/inq_driver.inq"; s="$root/selfhost/inq_sha256.inq"
# driver without its last line, with every spawn checked
awk '$0 == "return main_driver()" {next}
     {print}
     $0 == "fun spawn(arena, path, argv):" {print "   if seal_may_run(path) == 0:"; print "      say(\"SEAL_FAIL a program is missing or changed\")"; print "      return 9"; hit++}
     END {if (hit != 1) exit 1}' "$d" > "$src"
# the SHA-256 core: from rotr32 up to the end of sha_compress
awk '/^fun rotr32/ {on=1} on && /^fun / && !/^fun (rotr32|add32|store32_tab|load32_tab|sha_init_k|sha_init_h|sha_compress)\(/ {on=0} on' "$s" >> "$src"
grep -v '^# ' "$here/seal.inq" >> "$src"
printf '\nfun seal_n_hex():\n   return "%s"\n\nif seal_ok() == 0:\n   say("SEAL_FAIL this toolchain is sealed and the seal does not check out")\n   return 9\nreturn main_driver()\n' "$n" >> "$src"
for f in "$tools"/inq_*; do
  [ "${f##*/}" = inq_driver ] || cp "$f" "$out/"
done
(cd "$tools" && ./inq_driver "$src" "$out/inq_driver" >/dev/null)
chmod +x "$3/inq_driver"
cp "$here/evlc-verify.sh" "$3/evlc-verify.sh"; chmod +x "$3/evlc-verify.sh"
# public key in PEM form, for the outside checker
cnf=$(mktemp)
printf 'asn1=SEQUENCE:k\n[k]\na=SEQUENCE:alg\nb=BITWRAP,SEQUENCE:rsa\n[alg]\no=OID:rsaEncryption\np=NULL\n[rsa]\nn=INTEGER:0x%s\ne=INTEGER:65537\n' "$n" > "$cnf"
openssl asn1parse -genconf "$cnf" -noout -out "$cnf.der"
openssl pkey -pubin -inform DER -in "$cnf.der" -out "$3/seal.pub"
rm -f "$cnf" "$cnf.der"
echo "built. next: tools/seal/sign.sh $3"
