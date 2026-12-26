#!/bin/sh
set -eu

bundle=$1
device=$2
runtime=$3
identifier=$(plutil -extract CFBundleIdentifier raw "$bundle/Info.plist")
simulator=$(xcrun simctl create "Hilen iOS trust test" "$device" "$runtime")
cleanup() {
    xcrun simctl shutdown "$simulator" >/dev/null 2>&1 || true
    xcrun simctl delete "$simulator"
}
trap cleanup EXIT

xcrun simctl boot "$simulator"
xcrun simctl bootstatus "$simulator" -b
xcrun simctl install "$simulator" "$bundle"
container=$(xcrun simctl get_app_container "$simulator" "$identifier" data)
cd "$container/Documents"
umask 077
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost \
    -addext subjectAltName=DNS:localhost -out cert.pem -keyout key.pem 2>cert.log
SIMCTL_CHILD_HILEN_TRUST_TEST_HOST=${HILEN_TRUST_TEST_HOST:-example.com} \
SIMCTL_CHILD_HILEN_TRUST_TEST_PATH=${HILEN_TRUST_TEST_PATH:-/} \
    xcrun simctl launch "$simulator" "$identifier"
for second in $(seq 1 30); do
    if test -f status; then
        cat output.txt errors.txt
        test "$(cat status)" = 0
        exit
    fi
    sleep 1
done
cat output.txt errors.txt 2>/dev/null || true
printf 'The simulator trust test did not finish\n' >&2
exit 1
