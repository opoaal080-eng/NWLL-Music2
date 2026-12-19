#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
output="$PWD/target/apk/lib"
ndk="${ANDROID_NDK_HOME:-${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}/ndk/27.3.13750724}"
case "$(uname -s)" in
    Linux) host=linux-x86_64 ;;
    Darwin) host=darwin-x86_64 ;;
    *) echo "Use a Linux or macOS build host" >&2; exit 1 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"
export CARGO_TARGET_DIR="$PWD/target"
build_abi() {
    local abi="$1" target="$2" linker="$bin/${3:-$2}26-clang"
    local key
    key=$(echo "$target" | tr 'a-z-' 'A-Z_')
    if [[ ! -x "$linker" ]]; then
        echo "Missing $linker. Install NDK r27d and set ANDROID_NDK_HOME." >&2
        exit 1
    fi
    env "CARGO_TARGET_${key}_LINKER=$linker" \
        RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384" \
        cargo build --release --locked --target "$target"
    mkdir -p "$output/$abi"
    cp "target/$target/release/libnightwell_android.so" "$output/$abi/"
}
build_abi arm64-v8a aarch64-linux-android
build_abi x86_64 x86_64-linux-android
if [[ "${1:-}" == libs ]]; then exit; fi
tools="$ANDROID_HOME/build-tools/36.0.0"
mkdir -p target/res/drawable-nodpi target/dex
cp -R res/. target/res/
sdk="$ANDROID_HOME/platforms/android-36/android.jar"
# Only feed this generator's outputs to D8, including on incremental builds.
rustc --edition 2021 tools/host.rs -o target/generate-host
target/generate-host target/host-input
"$tools/d8" --min-api 26 --lib "$sdk" --output target/dex \
    target/host-input/Host{,'$Audio','$Editor','$Controls','$Playback','$Now','$Quick'}.class
rustc --edition 2021 tools/icons.rs -o target/generate-icons
target/generate-icons target/res/drawable
cp ../ios-rust/Branding.xcassets/NightwellRustIcon.appiconset/Icon.png target/res/drawable-nodpi/icon.png
"$tools/aapt2" compile --dir target/res -o target/res.zip
"$tools/aapt2" link -I "$ANDROID_HOME/platforms/android-36/android.jar" --manifest AndroidManifest.xml --debug-mode -o target/raw.apk target/res.zip
(cd target/dex && zip -0 ../raw.apk classes.dex)
(cd target/apk && zip -0 ../raw.apk lib/*/*.so)
"$tools/zipalign" -f -P 16 4 target/raw.apk target/aligned.apk
key="${ANDROID_DEBUG_KEYSTORE:-$PWD/target/debug.keystore}"
if [[ ! -f "$key" ]]; then
  keytool -genkeypair -keystore "$key" -alias androiddebugkey -storepass android -keypass android -dname "CN=Android Debug" -keyalg RSA -keysize 2048 -validity 10000
fi
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android --out target/Nightwell.apk target/aligned.apk
"$tools/apksigner" verify target/Nightwell.apk
python3 - <<'PY'
from zipfile import ZipFile
from pathlib import Path
with ZipFile('target/Nightwell.apk') as z:
    for icon in Path('target/res/drawable').glob('nw_*.xml'):
        assert z.getinfo('res/drawable/'+icon.name).file_size > 0
    dex = z.read('classes.dex')
    assert dex == Path('target/dex/classes.dex').read_bytes()
    assert not any(name.endswith(('.class', '.java', '.kt')) for name in z.namelist())
    for suffix in ('', '$Audio', '$Editor', '$Controls', '$Playback', '$Now', '$Quick'):
        assert f'Lfun/nightwell/music/Host{suffix};'.encode() in dex
    assert b'Host.java' not in dex
    for abi in ('arm64-v8a', 'x86_64'):
        lib = z.read('lib/'+abi+'/libnightwell_android.so')
        assert b'ANativeActivity_onCreate' in lib
        for name in ('onInfo','onBufferingUpdate','onCompletion'):
            assert ('Java_fun_nightwell_music_Host_00024Audio_'+name).encode() in lib
        for hook in ('command', 'promote', 'update', 'navigate', 'result'):
            assert hook.encode() in dex
            assert ('Java_fun_nightwell_music_Host_'+hook).encode() in lib
PY
