#!/bin/bash
# Makes the key every published version is signed with. Once: Android accepts an update only from
# the same key, so losing the file or its password means no more updates.
#   ./make-key.sh <file.p12>
# with HARPER_KEY_ALIAS and HARPER_KEY_PASSWORD set by a password manager. The password comes from the
# environment, never from the command line; nothing prints it.
set -eu
: "${HARPER_KEY_ALIAS:?the alias of the key}" "${HARPER_KEY_PASSWORD:?the password of the key}"
key=${1:?where to write the key}
[ ! -e "$key" ] || { echo "$key exists already, leaving it as it is" >&2; exit 1; }
[ "${#HARPER_KEY_PASSWORD}" -ge 16 ] || { echo "the password is shorter than 16 characters" >&2; exit 1; }
umask 077
mkdir -p "$(dirname "$key")"
keytool -genkeypair -storetype PKCS12 -keystore "$key" -alias "$HARPER_KEY_ALIAS" \
	-keyalg RSA -keysize 4096 -sigalg SHA256withRSA -validity 18250 \
	-dname "CN=Harper SK, O=sk-spell" \
	-storepass:env HARPER_KEY_PASSWORD -keypass:env HARPER_KEY_PASSWORD
keytool -list -keystore "$key" -storepass:env HARPER_KEY_PASSWORD | grep -i 'fingerprint\|PrivateKeyEntry'
ls -l "$key"
