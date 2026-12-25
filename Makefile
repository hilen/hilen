.DEFAULT_GOAL := driver

.PHONY: fmt smoke check check-full install
fmt:
	hl fmt

smoke:
	hl -O0 driver
	HILEN_TEST_COMPILER=driver/target/driver driver/target/driver test tests/driver --filter smoke_

check: fmt
	$(MAKE) smoke

check-full: test-driver
	typos

VERIFAST ?= $(shell command -v verifast)
PROOF_DIR = target/verification
ifeq ($(VERIFAST),)
VERIFAST = $(PROOF_DIR)/tools/bin/verifast
verify-array verify-text verify-compiler verify-output: verification-tools

.PHONY: verification-tools
verification-tools:
	mkdir -p $(PROOF_DIR)
	nix build --impure --file tests/verification/verifast.nix -o $(PROOF_DIR)/tools
endif

VERIFY_JOBS ?= $(shell getconf _NPROCESSORS_ONLN 2>/dev/null | awk '{print ($$1 < 8 ? $$1 : 8)}')

# Keep the parent make's job limit across all verification targets.
define verify-proofs
	$(MAKE) --no-print-directory -f tests/verification/checks.mk \
		$(if $(filter -j% --jobserver%,$(MAKEFLAGS)),,-j$(or $(VERIFY_JOBS),1)) \
		SUITE=$(1) PROOF_DIR="$(PROOF_DIR)" VERIFAST="$(VERIFAST)"
endef

.PHONY: verify-layout
verify-layout:
	$(CC) -std=c23 -iquote std -fsyntax-only tests/verification/layout.c
	@set -e; for target in wasm32-wasip1-threads x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu \
		x86_64-w64-windows-gnu aarch64-w64-windows-gnu arm64-apple-macos x86_64-apple-macos \
		arm64-apple-ios16.0 arm64-apple-ios16.0-simulator aarch64-linux-android35; do \
		case "$$target" in \
			wasm32-*) sizes="-DPROOF_POINTER=4 -DPROOF_LONG=4" ;; \
			*-windows-*) sizes="-DPROOF_POINTER=8 -DPROOF_LONG=4" ;; \
			*) sizes="-DPROOF_POINTER=8 -DPROOF_LONG=8" ;; \
		esac; \
		echo "layout: $$target"; \
		"$(or $(HILEN_NATIVE_CLANG),$(HILEN_CLANG),$(OUTPUT_CLANG))" --target="$$target" -isysroot / \
			-ffreestanding -std=c23 -iquote std $$sizes -fsyntax-only tests/verification/layout.c; \
	done

verify-array verify-text verify-output: verify-layout

.PHONY: verify-array
verify-array:
	"$(or $(HILEN_TEST_COMPILER),hl)" tests/verification/array.hl
	+$(call verify-proofs,array)
	+$(call verify-proofs,padded)
	+$(call verify-proofs,shared)

.PHONY: verify-text
verify-text:
	"$(or $(HILEN_TEST_COMPILER),hl)" test compiler --filter ownership_rewrites
	"$(or $(HILEN_TEST_COMPILER),hl)" tests/verification/array.hl text
	+$(call verify-proofs,text)
	+$(call verify-proofs,mixed)

.PHONY: verify-compiler
verify-compiler:
	mkdir -p $(PROOF_DIR)
	"$(or $(HILEN_TEST_COMPILER),hl)" c driver > $(PROOF_DIR)/driver.c
	"$(or $(HILEN_TEST_COMPILER),hl)" tests/verification/array.hl compiler
	+$(call verify-proofs,compiler)

OUTPUT_CLANG ?= $(shell command -v clang || nix shell nixpkgs\#clang --command which clang)
OUTPUT_CHECKER = tests/verification/output/checker
OUTPUT_PROGRAM = $(OUTPUT_CHECKER)/target/checker

.PHONY: verify-output
verify-output:
	mkdir -p $(PROOF_DIR)
ifeq ($(strip $(HILEN_TEST_COMPILER)),)
	hl -O0 driver
endif
	"$(or $(HILEN_TEST_COMPILER),driver/target/driver)" -O1 $(OUTPUT_CHECKER)
	$(OUTPUT_PROGRAM) proof
	+$(call verify-proofs,comparison)
	+$(call verify-proofs,output)
	$(OUTPUT_PROGRAM) proof-edits
	VERIFAST="$(VERIFAST)" HILEN_NATIVE_CLANG="$(or $(HILEN_NATIVE_CLANG),$(HILEN_CLANG),$(OUTPUT_CLANG))" $(OUTPUT_PROGRAM) verify

HL_INSTALL ?= $(shell command -v hl || echo "$(HOME)/.local/bin/hl")
HL_TOOLS = target/tools

include bootstrap/graphics.mk

install: driver graphics-runtime
	sh bootstrap/install.sh install "$(HL_BUILD)/hl" "$(HL_INSTALL)" "$(HL_TOOLS)" "$(GRAPHICS_RUNTIME)"
	"$(HL_INSTALL)" prepare-std

.PHONY: tools test-install
tools:
	sh bootstrap/install.sh tools "$(HL_TOOLS)"

test-install:
	sh tests/install/run.sh

TLS_DIR = libraries/tls/native
CRYPTO_DIR = libraries/crypto/native

include libraries/portable.mk $(CRYPTO_DIR)/inputs.mk $(TLS_DIR)/inputs.mk

.PHONY: tls package-tls
tls: $(TLS_DIR)/engine.c
package-tls: tls
	mkdir -p target/package-tls
	cp $(TLS_INPUT)/$(MBED)/LICENSE target/package-tls/mbedtls.txt

HL_BUILD = target/self-host
HL_PACKAGES = tests/compiler driver tests/driver tests/sources/typed tests/sources/lifetimes tests/sources/emission tests/c tests/server tests/integration tests/self_host

.PHONY: driver test-driver
driver: $(HL_BUILD)/seed/hl
	$(eval work := $(shell mktemp -d "$(CURDIR)/$(HL_BUILD)/build.XXXXXXXX"))
	test -n "$(work)"
	mkdir "$(work)/home-a" "$(work)/home-b" "$(work)/home-c"
	env -i HOME="$(work)/home-a" PATH="$(CURDIR)/$(HL_TOOLS)" "$(HL_BUILD)/seed/hl" driver "$(work)/a"
	env -i HOME="$(work)/home-b" PATH="$(CURDIR)/$(HL_TOOLS)" "$(work)/a/program" driver "$(work)/b"
	env -i HOME="$(work)/home-c" PATH="$(CURDIR)/$(HL_TOOLS)" "$(work)/b/program" driver "$(work)/c"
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

test-driver: driver tls crypto sqlite
	+@supported=$$("$(HL_BUILD)/hl" supports tools/wayland) && \
		if [ "$$supported" = true ]; then $(MAKE) wayland-bindings WAYLAND_HL="$(CURDIR)/$(HL_BUILD)/hl"; fi
	export HILEN_TEST_COMPILER="$(CURDIR)/$(HL_BUILD)/hl"; unset HILEN_COMPARE_RUNTIME; \
	for package in $(HL_PACKAGES); do "$$HILEN_TEST_COMPILER" test "$$package" || exit 1; done

DB_DIR = libraries/db/native
PG_PREFIX ?= $(CURDIR)/target/pg

package_manifest = sed -e 's|^tls = .*|tls = "$(shell awk -F'"' '/^version =/ {print $$2}' libraries/tls/hilen.toml)"|' \
                       -e 's|^crypto = .*|crypto = "$(shell awk -F'"' '/^version =/ {print $$2}' libraries/crypto/hilen.toml)"|'

.PHONY: package-libraries package-inputs
package-inputs: archive crypto sqlite postgres package-scripts
	mkdir -p target/package-crypto target/package-tls target/package-db target/package-sqlite target/package-postgres
	cp $(DB_DIR)/hilen_db.h target/package-db/
	@set -eu; for name in web jwt otp; do \
		dest=target/release-$$name; mkdir -p "$$dest"; \
		cp libraries/$$name/*.hl "$$dest/"; \
		$(package_manifest) libraries/$$name/hilen.toml > "$$dest/hilen.toml"; \
	done

package-libraries: package-tls package-inputs

.PHONY: sqlite postgres
SQLITE_SRC = libraries/sqlite/native
SQLITE_VERSION = 3510200
SQLITE_ZIP = target/sqlite-input/sqlite-amalgamation-$(SQLITE_VERSION).zip
SQLITE_SHA256 = 6e2a845a493026bdbad0618b2b5a0cf48584faab47384480ed9f592d912f23ec
SQLITE_HASH = $(if $(filter Darwin,$(shell uname -s)),shasum -a 256,sha256sum)

$(SQLITE_ZIP):
	mkdir -p $(@D)
	curl --proto '=https' --proto-redir '=https' -fLsS https://www.sqlite.org/2026/$(@F) -o "$@.part"
	printf '%s  %s\n' $(SQLITE_SHA256) "$@.part" | $(SQLITE_HASH) -c -
	mv "$@.part" "$@"

$(SQLITE_SRC)/engine.c: $(SQLITE_SRC)/config.h $(SQLITE_SRC)/vfs.c $(SQLITE_SRC)/driver.c $(SQLITE_ZIP) Makefile
	printf '%s  %s\n' $(SQLITE_SHA256) $(SQLITE_ZIP) | $(SQLITE_HASH) -c -
	unzip -p $(SQLITE_ZIP) '*/sqlite3.c' > target/sqlite-input/sqlite3.c
	sed -E '/^# *include *<(stdio|stdlib|string|assert|ctype|time|math)\.h>/d' target/sqlite-input/sqlite3.c > target/sqlite-input/core.c
	cat $< target/sqlite-input/core.c $(SQLITE_SRC)/vfs.c $(SQLITE_SRC)/driver.c > target/sqlite-input/engine.c
	mv target/sqlite-input/engine.c $@

sqlite: $(SQLITE_SRC)/engine.c
	mkdir -p target/release-sqlite/native target/package-sqlite target/package-db
	rm -f $(addprefix target/package-sqlite/,libhilen_sqlite.a libsqlite3.a sqlite3.h driver.c driver.h database.c default.c hilen_sync.h abi.h LICENSE.txt)
	cp $(DB_DIR)/hilen_db.h target/package-db/
	cp libraries/sqlite/*.hl target/release-sqlite/
	rm -f target/release-sqlite/native/driver.c target/release-sqlite/native/sqlite3.h
	cp $< target/release-sqlite/native/
	version=$$(awk -F'"' '/^version =/ {print $$2}' libraries/db/hilen.toml); \
		sed "s|^db = .*|db = \"$$version\"|" libraries/sqlite/hilen.toml > target/release-sqlite/hilen.toml

postgres: tls crypto
	mkdir -p target/release-postgres/native
	cp libraries/postgres/*.hl target/release-postgres/
	cp libraries/postgres/native/* target/release-postgres/native/
	version=$$(awk -F'"' '/^version =/ {print $$2}' libraries/db/hilen.toml); \
		tls=$$(awk -F'"' '/^version =/ {print $$2}' libraries/tls/hilen.toml); \
		crypto=$$(awk -F'"' '/^version =/ {print $$2}' libraries/crypto/hilen.toml); \
		sed -e "s|^crypto = .*|crypto = \"$$crypto\"|" -e "s|^db = .*|db = \"$$version\"|" -e "s|^tls = .*|tls = \"$$tls\"|" libraries/postgres/hilen.toml > target/release-postgres/hilen.toml

DB_COMPILER ?= $(HL_BUILD)/hl
DB_TEST = tests/sources/database

start_postgres = bin="$(abspath $(PG_PREFIX))/bin"; \
	umask 077; \
	export PGPORT=$$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'); \
	od -An -N24 -tx1 /dev/urandom | tr -d ' \n' > "$$work/password"; \
	export PGPASSWORD=$$(cat "$$work/password"); \
	"$$bin/initdb" -D "$$work/data" --no-locale -E UTF8 -A scram-sha-256 --pwfile="$$work/password" > "$$work/init.log"; \
	"$$bin/pg_ctl" -D "$$work/data" -o "-h 127.0.0.1 -p $$PGPORT -k $$work" -l "$$work/log" -w start; \
	trap '"$$bin/pg_ctl" -D "$$work/data" -m fast -w stop && rm -rf "$$work"' EXIT

.PHONY: test-postgres test-database-packages
test-database-packages: sqlite postgres
	@set -eu; \
	work=$$(mktemp -d /tmp/hilen-db.XXXXXXXX); \
	trap 'rm -rf "$$work"' EXIT; \
	hl="$(abspath $(DB_COMPILER))"; \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/publisher"; \
	version=$$(awk -F'"' '/^version =/ {print $$2}' libraries/db/hilen.toml); \
	"$$hl" publish --binary-only libraries/db; \
	"$$hl" publish --binary-only libraries/tls; \
	"$$hl" publish --binary-only libraries/crypto; \
	"$$hl" publish --binary-only target/release-sqlite; \
	"$$hl" publish --binary-only target/release-postgres; \
	test -z "$$(find "$$work/registry" -type f ! -name index ! -name hilen.toml ! -name hilen.lock ! -name universal.hllib -print)"; \
	rm -rf "$$work/publisher"; \
	export XDG_CACHE_HOME="$$work/cache"; \
	for app in sqlite write read interrupt readonly postgres both; do \
		dir="$$work/$$app"; mkdir "$$dir"; \
		drivers=sqlite; \
		case $$app in \
			write|read|interrupt|readonly) cp $(DB_TEST)/persistence/$$app.hl "$$dir/main.hl" ;; \
			sqlite) cp $(DB_TEST)/main.hl $(DB_TEST)/builder.hl $(DB_TEST)/sqlite.hl "$$dir/" ;; \
			postgres) drivers=postgres; cp $(DB_TEST)/main.hl $(DB_TEST)/builder.hl $(DB_TEST)/postgres/postgres.hl "$$dir/" ;; \
			both) drivers="sqlite postgres"; cp $(DB_TEST)/persistence/both.hl "$$dir/main.hl" ;; \
		esac; \
		printf '%s\n' '[package]' "name = 'consumer'" '[dependencies]' "db = '$$version'" > "$$dir/hilen.toml"; \
		for driver in $$drivers; do \
			release=$$(awk -F'"' '/^version =/ {print $$2}' libraries/$$driver/hilen.toml); \
			echo "$$driver = '$$release'" >> "$$dir/hilen.toml"; \
		done; \
		if test "$$(uname -s)" = Darwin; then \
			"$$hl" -Wl,-map,"$$dir/link.map" "$$dir"; \
			otool -L "$$dir/target/consumer" > "$$dir/imports"; \
		else \
			"$$hl" -Wl,-Map,"$$dir/link.map" "$$dir"; \
			readelf -d "$$dir/target/consumer" > "$$dir/imports"; \
		fi; \
		if grep -E 'lib(sqlite3|pq|hilen_sqlite|hilen_postgres)\.' "$$dir/link.map" "$$dir/imports"; then exit 1; fi; \
	done; \
	cd "$$work"; \
	export HILEN_LISTS=1; \
	for workers in 1 2 4 8; do \
		HILEN_WORKERS=$$workers ./sqlite/target/consumer 2> sqlite/log || { cat sqlite/log; exit 1; }; \
		grep -Fx 'lists left: 0' sqlite/log || { cat sqlite/log; exit 1; }; \
	done; \
	./write/target/consumer; \
	test -s fruit.db; test -f fruit.db-journal; test ! -s fruit.db-journal; \
	./read/target/consumer; \
	status=0; env -u HILEN_LISTS ./interrupt/target/consumer || status=$$?; \
	test $$status -eq 73; test -s fruit.db-journal; \
	./read/target/consumer; test ! -s fruit.db-journal; \
	chmod 444 fruit.db; ./readonly/target/consumer; chmod 600 fruit.db; \
	$(start_postgres); \
	export PGHOST="$$work" PGUSER=$$(id -un); \
	for app in postgres both; do \
		./$$app/target/consumer 2> $$app/log || { cat $$app/log; exit 1; }; \
		grep -Fx 'lists left: 0' $$app/log || { cat $$app/log; exit 1; }; \
	done

test-postgres: postgres
	mkdir -p target/postgres-settings
	printf '[package]\nname = "postgres_settings"\n' > target/postgres-settings/hilen.toml
	cp libraries/postgres/settings.hl libraries/postgres/url.hl libraries/postgres/digits.hl $(DB_TEST)/postgres/url_tests.hl target/postgres-settings/
	"$(DB_COMPILER)" test target/postgres-settings
	@set -eu; \
	work=$$(mktemp -d /tmp/hilen-pg.XXXXXXXX); \
	trap 'rm -rf "$$work"' EXIT; \
	$(start_postgres); \
	sed -e 's|../../../../libraries|$(CURDIR)/libraries|g' $(DB_TEST)/postgres/hilen.toml > "$$work/hilen.toml"; \
	cp $(DB_TEST)/main.hl $(DB_TEST)/builder.hl $(DB_TEST)/postgres/postgres.hl "$$work/"; \
	PGHOST="$$work" PGUSER=$$(id -un) "$(DB_COMPILER)" run -I"$(CURDIR)/$(DB_DIR)" -I"$(CURDIR)/$(TLS_DIR)" -I"$(CURDIR)/$(CRYPTO_DIR)" -I"$(CURDIR)/libraries/postgres/native" "$$work"

WEB_HL ?= $(HL_BUILD)/hl
WEB_CC = $(WASI_SDK)/bin/clang --target=wasm32-wasip1-threads
WEB_FLAGS = -std=c23 -O2 -pthread -Wall -Wextra -Werror -Wno-unused-parameter -Wno-sign-compare -Wno-atomic-alignment -D_WASI_EMULATED_GETPID
WEB_LINK = -Wl,--import-memory,--export-memory,--shared-memory,--initial-memory=33554432,--max-memory=1073741824 -lwasi-emulated-getpid
WEB_REPLACED = $(addprefix std/,file.c host.c machine.c net.c process.c readiness.c stack.c)
WEB_FILES = $(filter-out $(WEB_REPLACED),$(wildcard std/*.c)) $(wildcard std/web/*.c)

WEB_STRIP = import { stripTypeScriptTypes } from "node:module"; import { readFileSync, writeFileSync } from "node:fs"; \
	const source = readFileSync(process.argv[1], "utf8").replace(/^import .* from "\.\/(ui|access|media)\.ts";$$/gm, (_, name) => readFileSync("std/web/" + name + ".ts", "utf8")); \
	writeFileSync(process.argv[2], stripTypeScriptTypes(source).replace(/[ \t]+$$/gm, "").replace(/\n{3,}/g, "\n\n"));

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

.PHONY: test-browser-graphics
ifeq ($(GRAPHICS_TARGET),macos-arm64)
test-browser-graphics: graphics-runtime
endif
test-browser-graphics:
	node tests/web/portable.ts "$(WEB_HL)" $(WEB_BROWSER) --graphics
	node tests/web/portable.ts "$(WEB_HL)" $(WEB_BROWSER) --gpu
	node tests/web/portable.ts "$(WEB_HL)" $(WEB_BROWSER) --views

.PHONY: test-browser-media
test-browser-media:
	node libraries/formats/node_modules/playwright-core/cli.js install chromium --no-shell
	node tests/web/portable.ts "$(WEB_HL)" chromium --media

.PHONY: test-browser
test-browser:
	node tests/web/browser.ts "$(WEB_HL)" $(WEB_BROWSER) $(WEB_PROGRAMS)
	node tests/web/portable.ts "$(WEB_HL)" $(WEB_BROWSER)
	node tests/web/server.ts "$(WEB_HL)" $(WEB_BROWSER)

.PHONY: view-tests
view-tests:
	hl -Itests/registry/views tests/registry/views

.PHONY: regex xml
include libraries/xml/native/inputs.mk libraries/regex/native/inputs.mk

WAYLAND_XML ?= $(shell pkg-config --variable=pkgdatadir wayland-scanner)/wayland.xml
WAYLAND_HL ?= hl

.PHONY: wayland-bindings test-wayland
wayland-bindings: xml
	$(CC) -std=c23 -Istd -include libraries/xml/native/hilen_xml.h -c libraries/xml/native/engine.c -o target/wayland_xml.o
	$(AR) rcs target/libwayland_xml.a target/wayland_xml.o
	"$(WAYLAND_HL)" tools/wayland

test-wayland: wayland-bindings
	hl test tools/wayland
	hl test tests/sources/wayland
	@set -eu; for side in client server; do \
		out="target/protocol-$$side"; mkdir -p "$$out"; \
		cp tests/sources/wayland/generated-$$side/* "$$out"; \
		tools/wayland/target/wayland_bindings "$(WAYLAND_XML)" "$$side" "wayland-$$side.h" "$$out/protocol.hl"; \
		hl test "$$out"; \
	done

.PHONY: package-scripts test-scripts
package-scripts: regex xml

test-scripts: regex xml tls crypto
	@set -eu; for name in process system time net toml; do \
		"$(HL_BUILD)/hl" run tests/sources/shorts_$$name.hl; \
	done
	"$(HL_BUILD)/hl" run -Ilibraries/tls/native -Ltarget/native tests/sources/shorts_web
	"$(HL_BUILD)/hl" run -Ilibraries/crypto/native -Ilibraries/regex/native -Ilibraries/xml/native -Ltarget/native tests/sources/shorts_packages

.PHONY: formats install-formats
formats:
	mkdir -p target
	cd libraries/formats && npm ci --no-audit --no-fund
	cd libraries/formats && bun build --compile --loader .ttf:file main.ts --outfile ../../target/hilen-formats
	cp libraries/formats/node_modules/dejavu-fonts-ttf/LICENSE target/hilen-formats-font-license.txt

install-formats: formats
	cd libraries/formats && node node_modules/playwright-core/cli.js install chromium --only-shell
	mkdir -p "$(HOME)/.local/bin"
	install -m 755 target/hilen-formats "$(HOME)/.local/bin/hilen-formats"
	mkdir -p "$(HOME)/.local/share/hilen-formats"
	install -m 644 target/hilen-formats-font-license.txt "$(HOME)/.local/share/hilen-formats/font-license.txt"

.PHONY: test-portable test-formats
test-portable: tls crypto
	"$(HL_BUILD)/hl" run tests/sources/portable.hl
	"$(HL_BUILD)/hl" run -Ilibraries/crypto/native -Ltarget/native tests/sources/extensions
	"$(HL_BUILD)/hl" run -Ilibraries/tls/native -Ltarget/native tests/sources/session

test-formats: archive formats
	HILEN_FORMATS="$(CURDIR)/target/hilen-formats" "$(HL_BUILD)/hl" run -Ilibraries/archive/native tests/sources/documents

include tests/sources/secure/packages.mk
include std/data/inputs.mk
include libraries/archive/native/inputs.mk
include tests/sources/documents/packages.mk
include tests/sources/graphics/packages.mk
