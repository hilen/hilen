.DEFAULT_GOAL := standalone

.PHONY: fmt smoke check check-full install
fmt:
	hl fmt

smoke:
	hl -O0 standalone
	HILEN_TEST_COMPILER=standalone/target/standalone standalone/target/standalone test tests/driver --filter smoke_

check: fmt
	$(MAKE) smoke

check-full: test-standalone
	typos

HL_INSTALL ?= $(shell command -v hl || echo "$(HOME)/.local/bin/hl")
HL_TOOLS = target/tools

install: standalone
	sh bootstrap/install.sh install "$(HL_BUILD)/hl" "$(HL_INSTALL)" "$(HL_TOOLS)"
	"$(HL_INSTALL)" prepare-std

.PHONY: tools test-install
tools:
	sh bootstrap/install.sh tools "$(HL_TOOLS)"

test-install:
	sh tests/install/run.sh

SSL_RELEASE = openssl-3.5.10
SSL_SHA256 = 809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
SSL_BUILD = target/$(SSL_RELEASE)

ifeq ($(shell uname -s),Linux)
SSL_INCLUDE = $(SSL_BUILD)/include
SSL_LIB = $(SSL_BUILD)
SSL_STANDARD = gnu23
join_archive = printf '%s\n' 'create $(1)' 'addmod $(2)' $(foreach lib,$(3),'addlib $(lib)') save end | ar -M
else
OPENSSL_PREFIX ?= /opt/homebrew/opt/openssl@3
SSL_INCLUDE = $(OPENSSL_PREFIX)/include
SSL_LIB = $(OPENSSL_PREFIX)/lib
SSL_STANDARD = c23
join_archive = /usr/bin/libtool -static -o $(1) $(2) $(3)
endif

TLS_DIR = libraries/tls/native

.PHONY: tls
tls: target/native/libhilen_tls.a

target/native/libhilen_tls.a: $(TLS_DIR)/tls.c $(TLS_DIR)/hilen_tls.h $(SSL_LIB)/libssl.a $(SSL_LIB)/libcrypto.a
	mkdir -p $(@D)
	$(CC) -std=$(SSL_STANDARD) -O2 -I$(SSL_INCLUDE) -c $< -o $(@D)/tls.o
	$(call join_archive,$@,$(@D)/tls.o,$(SSL_LIB)/libssl.a $(SSL_LIB)/libcrypto.a)

CRYPTO_DIR = libraries/crypto/native

.PHONY: crypto
crypto: target/native/libhilen_crypto.a

target/native/libhilen_crypto.a: $(CRYPTO_DIR)/crypto.c $(CRYPTO_DIR)/hilen_crypto.h $(SSL_LIB)/libcrypto.a
	mkdir -p $(@D)
	$(CC) -std=$(SSL_STANDARD) -O2 -I$(SSL_INCLUDE) -c $< -o $(@D)/crypto.o
	$(call join_archive,$@,$(@D)/crypto.o,$(SSL_LIB)/libcrypto.a)

$(SSL_BUILD)/libcrypto.a: $(SSL_BUILD)/libssl.a

$(SSL_BUILD)/libssl.a:
	mkdir -p target
	curl --proto '=https' --proto-redir '=https' -fLsS https://github.com/openssl/openssl/releases/download/$(SSL_RELEASE)/$(SSL_RELEASE).tar.gz -o $(SSL_BUILD).tar.gz
	printf '%s  %s\n' $(SSL_SHA256) $(SSL_BUILD).tar.gz | shasum -a 256 -c -
	tar -xzf $(SSL_BUILD).tar.gz -C target
	cd $(SSL_BUILD) && ./Configure no-shared no-tests no-module --openssldir=/etc/ssl
	$(MAKE) -C $(SSL_BUILD) -j8 build_libs

.PHONY: package-tls
package-tls: $(SSL_BUILD)/libssl.a
	mkdir -p target/package-tls
	$(CC) -std=c23 -O2 -I$(SSL_BUILD)/include -c $(TLS_DIR)/tls.c -o target/package-tls/tls.o
	/usr/bin/libtool -static -o target/package-tls/libhilen_tls.a target/package-tls/tls.o $(SSL_BUILD)/libssl.a $(SSL_BUILD)/libcrypto.a
	cp $(TLS_DIR)/hilen_tls.h $(TLS_DIR)/tls.c $(SSL_BUILD)/LICENSE.txt target/package-tls/

HL_BUILD = target/self-host
HL_PACKAGES = tests/compiler standalone tests/driver tests/sources/typed tests/sources/lifetimes tests/sources/emission tests/c tests/server tests/integration tests/self_host

.PHONY: standalone test-standalone
standalone: $(HL_BUILD)/seed/hl
	$(eval work := $(shell mktemp -d "$(CURDIR)/$(HL_BUILD)/build.XXXXXXXX"))
	test -n "$(work)"
	mkdir "$(work)/home-a" "$(work)/home-b" "$(work)/home-c"
	env -i HOME="$(work)/home-a" PATH="$(CURDIR)/$(HL_TOOLS)" "$(HL_BUILD)/seed/hl" standalone "$(work)/a"
	env -i HOME="$(work)/home-b" PATH="$(CURDIR)/$(HL_TOOLS)" "$(work)/a/program" standalone "$(work)/b"
	env -i HOME="$(work)/home-c" PATH="$(CURDIR)/$(HL_TOOLS)" "$(work)/b/program" standalone "$(work)/c"
	cd "$(work)/b" && find . \( -name '*.c' -o -name '*.h' \) -type f | LC_ALL=C sort > ../first
	cd "$(work)/c" && find . \( -name '*.c' -o -name '*.h' \) -type f | LC_ALL=C sort > ../second
	cmp "$(work)/first" "$(work)/second"
	test -s "$(work)/c/program.c" && test -s "$(work)/c/program.h"
	cd "$(work)" && while read -r file; do cmp "b/$$file" "c/$$file" || exit 1; done < first
	wc -l "$(work)/first"
	cp "$(work)/c/program" "$(work)/hl"
	mv "$(work)/hl" "$(HL_BUILD)/hl"

ifeq ($(shell uname -s),Linux)
SEED_STRIP = -Wl,--gc-sections
SEED_LIBRARIES = -lm -latomic
else
SEED_STRIP = -Wl,-dead_strip
SEED_LIBRARIES = -lm
endif

$(HL_BUILD)/seed/hl: $(wildcard bootstrap/compiler/*.[ch] bootstrap/compiler/std/*) | tools
	mkdir -p "$(@D)"
	cd bootstrap/compiler && "$(CURDIR)/$(HL_TOOLS)/cc" -std=c23 -pthread -ffunction-sections -fdata-sections $(SEED_STRIP) program.c std/*.c $(SEED_LIBRARIES) -o "$(CURDIR)/$@"

test-standalone: standalone tls crypto sqlite $(if $(wildcard target/package-tls/libhilen_tls.a),package-tls)
	export HILEN_TEST_COMPILER="$(CURDIR)/$(HL_BUILD)/hl"; unset HILEN_COMPARE_RUNTIME; \
	for package in $(HL_PACKAGES); do "$$HILEN_TEST_COMPILER" test "$$package" || exit 1; done

DB_DIR = libraries/db/native
PG_PREFIX ?= $(CURDIR)/target/pg
PG_LICENSE ?= $(wildcard target/pg-build/postgresql-*/COPYRIGHT)

.PHONY: package-libraries package-inputs
package-inputs: sqlite postgres package-scripts
	mkdir -p target/package-crypto target/package-tls target/package-db target/package-sqlite target/package-postgres
	cp $(DB_DIR)/hilen_db.h target/package-db/
	cp target/native/libhilen_sqlite.a target/package-sqlite/
	cp target/native/libhilen_postgres.a $(DB_DIR)/hilen_postgres.h target/package-postgres/
	@set -e; for driver in sqlite postgres; do \
		cp libraries/$$driver/driver.h target/package-$$driver/; \
		sed "s|../../$$driver/driver.h|driver.h|" $(DB_DIR)/database.c > target/package-$$driver/database.c; \
	done
	@set -eu; for name in sqlite postgres web jwt otp; do \
		dest=target/release-$$name; mkdir -p "$$dest"; \
		cp libraries/$$name/*.hl "$$dest/"; \
		case "$$name" in web) dep=tls;; jwt|otp) dep=crypto;; *) dep=db;; esac; \
		version=$$(awk -F'"' '/^version =/ {print $$2}' libraries/$$dep/hilen.toml); \
		sed "s|^$$dep = .*|$$dep = \"$$version\"|" libraries/$$name/hilen.toml > "$$dest/hilen.toml"; \
	done

ifeq ($(shell uname -s),Linux)
PG_INCLUDE ?= $(shell pg_config --includedir)
PG_RELEASE = postgresql-17.5
PG_BUILD = target/$(PG_RELEASE)
PG_SHA256 = fcb7ab38e23b264d1902cb25e6adafb4525a6ebcbd015434aeef9eda80f528d8

$(PG_BUILD)/.static-libs: $(SSL_BUILD)/libssl.a
	curl --proto '=https' --proto-redir '=https' -fLsS https://ftp.postgresql.org/pub/source/v17.5/$(PG_RELEASE).tar.bz2 -o $(PG_BUILD).tar.bz2
	printf '%s  %s\n' $(PG_SHA256) $(PG_BUILD).tar.bz2 | sha256sum -c -
	tar -xjf $(PG_BUILD).tar.bz2 -C target
	cd $(PG_BUILD) && ./configure --without-zlib --without-icu --without-readline --with-ssl=openssl CPPFLAGS=-I$(CURDIR)/$(SSL_BUILD)/include LDFLAGS=-L$(CURDIR)/$(SSL_BUILD)
	$(MAKE) -C $(PG_BUILD)/src/backend -j6 generated-headers
	$(MAKE) -C $(PG_BUILD)/src/interfaces/libpq -j6 libpq.a submake-libpgport
	touch $@

package-libraries: package-inputs $(PG_BUILD)/.static-libs
	test "$$(uname -m)" = x86_64
	cp $(PG_BUILD)/src/interfaces/libpq/libpq-fe.h $(PG_BUILD)/src/include/postgres_ext.h $(PG_BUILD)/src/include/pg_config_ext.h target/package-postgres/
	cat $(PG_BUILD)/COPYRIGHT $(SSL_BUILD)/LICENSE.txt > target/package-postgres/LICENSE.txt
	printf '%s\n' 'create target/package-postgres/libpq.a' 'addlib $(PG_BUILD)/src/interfaces/libpq/libpq.a' \
		'addlib $(PG_BUILD)/src/common/libpgcommon_shlib.a' 'addlib $(PG_BUILD)/src/port/libpgport_shlib.a' \
		'addlib $(SSL_BUILD)/libssl.a' 'addlib $(SSL_BUILD)/libcrypto.a' save end | ar -M
	cp /usr/include/sqlite3.h "$$($(CC) -print-file-name=libsqlite3.a)" target/package-sqlite/
	cp /usr/share/doc/libsqlite3-dev/copyright target/package-sqlite/LICENSE.txt
	@set -eu; for lib in crypto tls; do \
		dir=target/package-$$lib; src=libraries/$$lib/native; \
		cp "$$src/hilen_$$lib.h" "$$src/$$lib.c" "$$dir/"; \
		cp "$(SSL_BUILD)/LICENSE.txt" "$$dir/"; \
		$(CC) -std=gnu23 -fPIC -O2 -I$(SSL_BUILD)/include -c "$$src/$$lib.c" -o "$$dir/$$lib.o"; \
		{ echo "create $$dir/libhilen_$$lib.a"; echo "addmod $$dir/$$lib.o"; \
		  if test "$$lib" = tls; then echo "addlib $(SSL_BUILD)/libssl.a"; fi; \
		  echo "addlib $(SSL_BUILD)/libcrypto.a"; echo save; echo end; } | ar -M; \
	done
else
PG_INCLUDE ?= $(PG_PREFIX)/include
package-libraries: package-tls package-inputs
	test -f "$(PG_LICENSE)"
	cd "$(PG_INCLUDE)" && cp libpq-fe.h postgres_ext.h pg_config_ext.h "$(CURDIR)/target/package-postgres/"
	$(CC) -std=c23 -O2 -I$(SSL_BUILD)/include -c $(CRYPTO_DIR)/crypto.c -o target/package-crypto/crypto.o
	/usr/bin/libtool -static -o target/package-crypto/libhilen_crypto.a target/package-crypto/crypto.o $(SSL_BUILD)/libcrypto.a
	cp $(CRYPTO_DIR)/hilen_crypto.h $(CRYPTO_DIR)/crypto.c $(SSL_BUILD)/LICENSE.txt target/package-crypto/
	/usr/bin/libtool -static -o target/package-postgres/libpq.a $(PG_PREFIX)/lib/libpq.a $(PG_PREFIX)/lib/libpgcommon_shlib.a $(PG_PREFIX)/lib/libpgport_shlib.a $(SSL_BUILD)/libssl.a $(SSL_BUILD)/libcrypto.a
	cat "$(PG_LICENSE)" $(SSL_BUILD)/LICENSE.txt > target/package-postgres/LICENSE.txt
endif

.PHONY: sqlite postgres
sqlite: target/native/libhilen_sqlite.a
postgres: target/native/libhilen_postgres.a

target/native/libhilen_sqlite.a: $(DB_DIR)/database.c $(DB_DIR)/hilen_db.h libraries/sqlite/driver.h
	mkdir -p $(@D)
	$(CC) -std=c23 -O2 -pthread -DHILEN_SQLITE -c $< -o $(@D)/sqlite.o
	ar rcs $@ $(@D)/sqlite.o

target/native/libhilen_postgres.a: $(DB_DIR)/database.c $(DB_DIR)/hilen_db.h libraries/postgres/driver.h
	mkdir -p $(@D)
	$(CC) -std=c23 -O2 -pthread -DHILEN_POSTGRES -I$(PG_INCLUDE) -c $< -o $(@D)/postgres.o
	ar rcs $@ $(@D)/postgres.o

DB_COMPILER ?= $(HL_BUILD)/hl
DB_TEST = tests/sources/database

.PHONY: test-postgres
test-postgres: postgres
	@set -eu; \
	work=$$(mktemp -d /tmp/hilen-pg.XXXXXXXX); \
	trap 'rm -rf "$$work"' EXIT; \
	bin="$(PG_PREFIX)/bin"; \
	"$$bin/initdb" -D "$$work/data" --no-locale -E UTF8 -A trust > "$$work/init.log"; \
	"$$bin/pg_ctl" -D "$$work/data" -o "-h '' -k $$work" -l "$$work/log" -w start; \
	trap '"$$bin/pg_ctl" -D "$$work/data" -m fast -w stop && rm -rf "$$work"' EXIT; \
	sed -e 's|../../../../libraries|$(CURDIR)/libraries|g' $(DB_TEST)/postgres/hilen.toml > "$$work/hilen.toml"; \
	cp $(DB_TEST)/main.hl $(DB_TEST)/builder.hl $(DB_TEST)/postgres/postgres.hl "$$work/"; \
	PGHOST="$$work" PGUSER=$$(id -un) "$(DB_COMPILER)" run -I"$(CURDIR)/$(DB_DIR)" -L"$(CURDIR)/target/native" -I"$(PG_PREFIX)/include" -L"$(PG_PREFIX)/lib" "$$work"

WEB_HL ?= $(HL_BUILD)/hl
WEB_CC = $(WASI_SDK)/bin/clang --target=wasm32-wasip1-threads
WEB_FLAGS = -std=c23 -O2 -pthread -Wall -Wextra -Werror -Wno-unused-parameter -Wno-sign-compare -Wno-atomic-alignment -D_WASI_EMULATED_GETPID
WEB_LINK = -Wl,--import-memory,--export-memory,--shared-memory,--initial-memory=33554432,--max-memory=1073741824 -lwasi-emulated-getpid
WEB_REPLACED = $(addprefix std/,file.c host.c machine.c net.c process.c readiness.c stack.c)
WEB_FILES = $(filter-out $(WEB_REPLACED),$(wildcard std/*.c)) $(wildcard std/web/*.c)

WEB_STRIP = import { stripTypeScriptTypes } from "node:module"; import { readFileSync, writeFileSync } from "node:fs"; \
	writeFileSync(process.argv[2], stripTypeScriptTypes(readFileSync(process.argv[1], "utf8")).replace(/[ \t]+$$/gm, "").replace(/\n{3,}/g, "\n\n"));

WEB_PAGE = node --no-warnings --input-type=module -e '$(WEB_STRIP)' std/web/page.ts

.PHONY: web-page
web-page:
	$(WEB_PAGE) std/web/page.js

.PHONY: test-web
test-web:
	@test -n "$(WASI_SDK)" || { echo "Set WASI_SDK to a folder of wasi-sdk 35"; exit 1; }
	mkdir -p target/web
	$(WEB_CC) $(WEB_FLAGS) -iquote std $(WEB_FILES) tests/web/tasks.c $(WEB_LINK) -o target/web/tasks.wasm
	$(WEB_PAGE) target/web/page.js
	cmp target/web/page.js std/web/page.js
	node tests/web/host.ts target/web/tasks.wasm
	WASI_SDK="$(abspath $(WASI_SDK))" "$(WEB_HL)" --target web tests/web/page
	node tests/web/host.ts tests/web/page/target/web/page.wasm | diff tests/web/page/expected.txt -

# Run make install-formats first, it installs the browser.
WEB_BROWSER ?= chromium
WEB_PROGRAMS = tests/web/page $(wildcard tests/web/programs/*.hl examples/memory/*.hl examples/threads/*.hl) \
	$(shell find examples/basics -name '*.hl' | sort) examples/projects/import_c.hl examples/projects/multiple_files \
	examples/system/arguments.hl examples/system/input.hl examples/system/time.hl \
	"examples/system/cli.hl -- demo -r src" "examples/system/subcommands.hl -- flash disk2"

.PHONY: test-browser
test-browser:
	node tests/web/browser.ts "$(WEB_HL)" $(WEB_BROWSER) $(WEB_PROGRAMS)
	node tests/web/server.ts "$(WEB_HL)" $(WEB_BROWSER)

.PHONY: view-tests
view-tests:
	hl -Itests/registry/views tests/registry/views

.PHONY: regex xml
regex: target/native/libhilen_regex.a
xml: target/native/libhilen_xml.a

target/native/libhilen_regex.a: libraries/regex/native/regex.c libraries/regex/native/hilen_regex.h
target/native/libhilen_xml.a: libraries/xml/native/xml.c libraries/xml/native/hilen_xml.h
target/native/libhilen_regex.a target/native/libhilen_xml.a:
	mkdir -p $(@D)
	$(CC) -std=c23 -fPIC -O2 -c $< -o $@.o
	$(AR) rcs $@ $@.o

.PHONY: package-scripts test-scripts
package-scripts: regex xml
	@set -eu; for name in regex xml; do \
		dir=target/package-$$name; mkdir -p "$$dir"; \
		cp libraries/$$name/native/* target/native/libhilen_$$name.a "$$dir/"; \
	done

test-scripts: regex xml tls crypto
	@set -eu; for name in process system time net toml; do \
		"$(HL_BUILD)/hl" run tests/sources/shorts_$$name.hl; \
	done
	"$(HL_BUILD)/hl" run -Ilibraries/tls/native -Ltarget/native tests/sources/shorts_web
	"$(HL_BUILD)/hl" run -Ilibraries/crypto/native -Ilibraries/regex/native -Ilibraries/xml/native -Ltarget/native tests/sources/shorts_packages

.PHONY: formats install-formats
formats:
	cd libraries/formats && npm ci --no-audit --no-fund
	cd libraries/formats && npm run build

install-formats: formats
	cd libraries/formats && node node_modules/playwright-core/cli.js install chromium --only-shell
	mkdir -p "$(HOME)/.local/bin"
	ln -sfn "$(CURDIR)/libraries/formats/dist/main.mjs" "$(HOME)/.local/bin/hilen-formats"

.PHONY: test-portable test-formats
test-portable: tls crypto
	"$(HL_BUILD)/hl" run tests/sources/portable.hl
	"$(HL_BUILD)/hl" run -Ilibraries/crypto/native -Ltarget/native tests/sources/extensions
	"$(HL_BUILD)/hl" run -Ilibraries/tls/native -Ltarget/native tests/sources/session

test-formats:
	HILEN_FORMATS="$(CURDIR)/libraries/formats/dist/main.mjs" "$(HL_BUILD)/hl" run tests/sources/documents
