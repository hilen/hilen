#!/bin/sh
set -eu
image=${HILEN_IMAGE:-hilen:local}
mkdir -p target
work=$(mktemp -d "$PWD/target/db-login.XXXXXXXX")
name=hilen-login-$$
cleanup() {
    docker rm -fv "$name" >/dev/null 2>&1 || true
    docker network rm "$name" >/dev/null
    rm -rf "$work"
}
docker network create "$name" >/dev/null
trap cleanup EXIT
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=pg -addext subjectAltName=DNS:pg \
    -keyout "$work/server.key" -out "$work/server.crt" 2>/dev/null
cp tests/sources/database/login/main.hl "$work/"
case "$1" in
    source)
        sed 's|../../../../libraries|/src/libraries|g' tests/sources/database/postgres/hilen.toml > "$work/hilen.toml"
        docker run --rm -v "$PWD/libraries:/src/libraries:ro" -v "$work:/work" -w /work "$image" \
            sh -ec 'ln -s "$(command -v clang)" /usr/local/bin/cc; exec hl "$@"' sh \
                -I/src/libraries/db/native -I/src/libraries/tls/native -I/src/libraries/crypto/native -I/src/libraries/postgres/native .
        ;;
    package)
        postgres=$(awk -F'"' '/^version =/ {print $2}' libraries/postgres/hilen.toml)
        db=$(awk -F'"' '/^db =/ {print $2}' "$HILEN_REGISTRY/postgres/$postgres/hilen.toml")
        printf '[package]\nname = "postgres_fixture"\n[dependencies]\ndb = "%s"\npostgres = "%s"\n' \
            "$db" "$postgres" > "$work/hilen.toml"
        docker run --rm -v "$work:/work" -w /work -v "$HILEN_REGISTRY:/registry:ro" \
            -e HILEN_REGISTRY=/registry "$image" hl build .
        ;;
    *) exit 2 ;;
esac
for tls in off on; do
    docker run -d --name "$name" --network "$name" --network-alias pg \
        -e POSTGRES_PASSWORD=testpass -e POSTGRES_HOST_AUTH_METHOD=scram-sha-256 \
        -v "$work/server.key:/key:ro" -v "$work/server.crt:/cert:ro" postgres:17 \
        sh -ec 'install -o postgres -m 600 /key /tmp/server.key
            exec docker-entrypoint.sh postgres -c ssl="$1" -c ssl_cert_file=/cert -c ssl_key_file=/tmp/server.key' sh "$tls" >/dev/null
    docker exec "$name" timeout 30 sh -c 'until pg_isready -h 127.0.0.1 -U postgres >/dev/null; do sleep 0.2; done' || {
        docker logs "$name"
        exit 1
    }
    docker run --rm --network "$name" -v "$work/target:/app:ro" -v "$work/server.crt:/cert:ro" \
        -e PGSSLROOTCERT=/cert -e TEST_TLS="$tls" "$image" /app/postgres_fixture
    docker rm -fv "$name" >/dev/null
done
