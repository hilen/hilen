SECURE_COMPILER ?= driver/target/driver
SECURE_REGISTRY ?= $(shell cat target/secure-registry)
.PHONY: publish-secure-packages build-secure-packages test-secure-postgres test-secure-web test-crypto-packages

publish-secure-packages: crypto postgres package-tls
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/secure-release.XXXXXXXX"); \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/cache"; \
	for lib in crypto tls db; do "$(SECURE_COMPILER)" publish --binary-only libraries/$$lib; done; \
	for lib in jwt otp web; do \
		dep=crypto; if test "$$lib" = web; then dep=tls; fi; \
		version=$$(awk -F'"' '/^version =/ {print $$2}' libraries/$$dep/hilen.toml); \
		mkdir "$$work/$$lib"; cp libraries/$$lib/*.hl "$$work/$$lib/"; \
		sed "s/^$$dep = .*/$$dep = \"$$version\"/" libraries/$$lib/hilen.toml > "$$work/$$lib/hilen.toml"; \
		"$(SECURE_COMPILER)" publish --binary-only "$$work/$$lib"; \
	done; \
	"$(SECURE_COMPILER)" publish --binary-only target/release-postgres; \
	echo "$$HILEN_REGISTRY" | tee target/secure-registry

build-secure-packages:
	@set -eu; \
	registry="$(abspath $(SECURE_REGISTRY))"; test -d "$$registry/crypto"; \
	test -z "$$(find "$$registry" -type f ! -name index ! -name hilen.toml ! -name hilen.lock ! -name universal.hllib -print)"; \
	shasum -a 256 "$$registry"/*/*/universal.hllib; \
	mkdir -p target; work=$$(mktemp -d "$(CURDIR)/target/secure-apps.XXXXXXXX"); \
	cp -R "$$registry" "$$work/registry"; \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/cache"; \
	for app in vectors tokens entropy secure probe database; do \
		dir="$$work/$$app"; mkdir "$$dir"; \
		case $$app in \
			probe) libs="db postgres"; cp $(DB_TEST)/persistence/secure.hl "$$dir/main.hl" ;; \
			database) libs="db postgres"; cp $(DB_TEST)/main.hl $(DB_TEST)/builder.hl $(DB_TEST)/postgres/postgres.hl "$$dir/" ;; \
			secure) libs="tls web"; cp tests/sources/secure/main.hl "$$dir/" ;; \
			*) libs=crypto; if test "$$app" = tokens; then libs="crypto jwt otp"; fi; cp tests/sources/crypto/$$app.hl "$$dir/main.hl" ;; \
		esac; \
		printf '%s\n' '[package]' "name = \"$$app\"" '[dependencies]' > "$$dir/hilen.toml"; \
		for lib in $$libs; do \
			version=$$(awk -F'"' '/^version =/ {print $$2}' "$$registry/$$lib"/*/hilen.toml); \
			echo "$$lib = \"$$version\"" >> "$$dir/hilen.toml"; \
		done; \
		if test "$$(uname -s)" = Darwin; then \
			"$(SECURE_COMPILER)" -I$(abspath tests/sources/crypto) -I$(abspath tests/sources/secure) -Wl,-map,"$$dir/link.map" "$$dir"; \
			otool -L "$$dir/target/$$app" > "$$dir/imports"; \
		else \
			"$(SECURE_COMPILER)" -I$(abspath tests/sources/crypto) -I$(abspath tests/sources/secure) -Wl,-Map,"$$dir/link.map" "$$dir"; \
			readelf -d "$$dir/target/$$app" > "$$dir/imports"; \
		fi; \
		if grep -E 'lib(crypto|ssl|pq|hilen_crypto|hilen_tls)\.' "$$dir/link.map" "$$dir/imports"; then exit 1; fi; \
	done; \
	mv "$$work/registry" "$$work/offline"; \
	sed 's/vectors passed/offline passed/' tests/sources/crypto/vectors.hl > "$$work/vectors/main.hl"; \
	"$(SECURE_COMPILER)" "$$work/vectors"; \
	echo "$$work" > target/secure-apps
test-secure-postgres:
	@set -eu; \
	apps=$$(cat target/secure-apps); bin="$(abspath $(PG_PREFIX))/bin"; \
	work=$$(mktemp -d /tmp/hilen-secure.XXXXXXXX); \
	trap 'rm -rf "$$work"' EXIT; \
	umask 077; \
	export PGUSER=$$(id -un) PGHOST=127.0.0.1 PGSSLMODE=verify-full PGSSLROOTCERT="$$work/cert.pem"; \
	export PGPORT=$$((20000 + $$$$ % 30000)); \
	od -An -N24 -tx1 /dev/urandom | tr -d ' \n' > "$$work/password"; \
	export PGPASSWORD=$$(cat "$$work/password"); \
	openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost -addext subjectAltName=IP:127.0.0.1 -out "$$work/cert.pem" -keyout "$$work/key.pem" 2>"$$work/cert.log"; \
	openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=other -out "$$work/other.pem" -keyout "$$work/other.key" 2>"$$work/other.log"; \
	"$$bin/initdb" -D "$$work/data" --no-locale -E UTF8 -A scram-sha-256 --pwfile="$$work/password" > "$$work/init.log"; \
	options="-h 127.0.0.1 -p $$PGPORT -k $$work -c ssl_cert_file=$$work/cert.pem -c ssl_key_file=$$work/key.pem"; \
	"$$bin/pg_ctl" -D "$$work/data" -o "$$options -c ssl=on" -l "$$work/log" -w start || { cat "$$work/log"; exit 1; }; \
	trap '"$$bin/pg_ctl" -D "$$work/data" -m fast -w stop && rm -rf "$$work"' EXIT; \
	probe="$$apps/probe/target/probe"; \
	"$$probe" || { tail -20 "$$work/log"; exit 1; }; \
	PGSSLROOTCERT="$$work/other.pem" EXPECT_REJECTION='TLS negotiation' "$$probe"; \
	PGPASSWORD=wrong EXPECT_REJECTION='password authentication failed' "$$probe"; \
	for workers in 1 2 4 8; do \
		HILEN_WORKERS=$$workers HILEN_LISTS=1 "$$apps/database/target/database" 2>"$$work/client" || { cat "$$work/client"; tail -20 "$$work/log"; exit 1; }; \
		grep -Fx 'lists left: 0' "$$work/client"; \
		"$$bin/psql" -X -v ON_ERROR_STOP=1 -d postgres -c 'DROP SCHEMA public CASCADE; CREATE SCHEMA public' >/dev/null; \
	done; \
	"$$bin/pg_ctl" -D "$$work/data" -m fast -o "$$options -c ssl=off" -l "$$work/log" -w restart; \
	PGSSLMODE=require EXPECT_REJECTION='TLS negotiation' "$$probe"
test-secure-web:
	@set -eu; cd "$$(cat target/secure-apps)/secure"; umask 077; \
	openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost -addext subjectAltName=DNS:localhost,IP:127.0.0.1 -addext basicConstraints=critical,CA:FALSE -out cert.pem -keyout key.pem 2>cert.log; \
	openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=other -out other.pem -keyout other.key 2>other.log; \
	openssl req -x509 -key key.pem -not_before 20000101000000Z -not_after 20010101000000Z -subj /CN=localhost -addext subjectAltName=DNS:localhost -out expired.pem; \
	for workers in 1 2 4 8; do \
		HILEN_WORKERS=$$workers HILEN_LISTS=1 ./target/secure 2>client.log || { cat client.log; exit 1; }; \
		grep -Fx 'lists left: 0' client.log; \
	done
test-crypto-packages:
	@set -eu; work=$$(cat target/secure-apps); \
	for app in vectors tokens entropy; do \
		for workers in 1 2 4 8; do \
			HILEN_WORKERS=$$workers HILEN_LISTS=1 "$$work/$$app/target/$$app" 2> "$$work/$$app/log" || { cat "$$work/$$app/log"; exit 1; }; \
			grep -Fx 'lists left: 0' "$$work/$$app/log"; \
		done; \
	done
