#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
sdk=${ANDROID_HOME:-"$HOME/Android/Sdk"}
bt=${BUILD_TOOLS:-"$sdk/build-tools/35.0.0"}
jarfile=${ANDROID_JAR:-"$sdk/platforms/android-35/android.jar"}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/classes" "$work/dex"
javac --release 8 -classpath "$jarfile" -d "$work/classes" src/dev/lenslink/*.java
jar cf "$work/classes.jar" -C "$work/classes" .
"$bt/d8" --min-api 28 --lib "$jarfile" --output "$work/dex" "$work/classes.jar"
"$bt/aapt2" compile --dir res -o "$work/resources.zip"
"$bt/aapt2" link -o "$work/base.apk" -I "$jarfile" --manifest AndroidManifest.xml -A assets "$work/resources.zip"
jar uf "$work/base.apk" -C "$work/dex" classes.dex
"$bt/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
key=${LENSLINK_KEY:-"$HOME/.lenslink-test.p12"}
if [[ ! -f "$key" ]]; then
    keytool -genkeypair -alias lenslink -keystore "$key" -storetype PKCS12 -keyalg RSA \
        -keysize 3072 -validity 3650 -dname "CN=LensLink Local Build" -storepass:env LENSLINK_PASS
fi
"$bt/apksigner" sign --ks "$key" --ks-pass env:LENSLINK_PASS --out LensLink.apk "$work/aligned.apk"
"$bt/apksigner" verify --verbose LensLink.apk
