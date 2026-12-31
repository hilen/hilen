.DEFAULT_GOAL := driver

.PHONY: fmt smoke check check-full install
fmt:
	hl fmt

.PHONY: clang-format-config
clang-format-config:
	git submodule update --init -- tooling
	$(MAKE) -f tooling/clang-format.mk clang-format-config

smoke:
	hl build -O0 driver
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

ifeq ($(shell uname -sm),Darwin arm64)
HL_EDIT_HOOK ?= $(if $(wildcard ../thing/shell/hilen/edit-hook/hilen.lock),$(abspath ../thing/shell/hilen/edit-hook),$(HOME)/dev/thing/shell/hilen/edit-hook)
export HL_EDIT_HOOK
.PHONY: stage rollback
stage install: driver graphics-runtime
	@set -eu; stage=$$(mktemp -d "$(CURDIR)/target/stage.XXXXXXXX"); \
	sh bootstrap/install.sh install "$(HL_BUILD)/hl" "$$stage/bin/hl" "$(HL_TOOLS)" "$(GRAPHICS_RUNTIME)"; \
	echo "Staged $$stage/bin/hl"; \
	sh bootstrap/rollout.sh $(if $(filter stage,$@),check,install) "$$stage/bin/hl" "$(HL_INSTALL)"

rollback:
	sh bootstrap/rollout.sh rollback "$(HL_INSTALL)"
else
install: driver graphics-runtime
	sh bootstrap/install.sh install "$(HL_BUILD)/hl" "$(HL_INSTALL)" "$(HL_TOOLS)" "$(GRAPHICS_RUNTIME)"
	"$(HL_INSTALL)" prepare-std

endif

.PHONY: tools test-install
tools:
	sh bootstrap/install.sh tools "$(HL_TOOLS)"

test-install:
	sh tests/install/run.sh

LIBS = ../libs
ifneq ($(filter-out driver install stage rollback tools test-install fmt smoke check graphics-runtime,$(MAKECMDGOALS)),)
-include $(LIBS)/tooling/packages.mk
endif

HL_BUILD = target/self-host
HL_BUILD_ENV = env -i $(if $(MACOSX_DEPLOYMENT_TARGET),MACOSX_DEPLOYMENT_TARGET="$(MACOSX_DEPLOYMENT_TARGET)")
HL_PACKAGES = tests/compiler driver tests/driver tests/sources/typed tests/sources/lifetimes tests/sources/emission tests/c tests/server tests/integration tests/self_host

.PHONY: driver test-driver
driver: $(HL_BUILD)/seed/hl
	$(eval work := $(shell mktemp -d "$(CURDIR)/$(HL_BUILD)/build.XXXXXXXX"))
	test -n "$(work)"
	mkdir "$(work)/home-a" "$(work)/home-b" "$(work)/home-c"
	$(HL_BUILD_ENV) HOME="$(work)/home-a" PATH="$(CURDIR)/$(HL_TOOLS)" "$(HL_BUILD)/seed/hl" build driver "$(work)/a"
	$(HL_BUILD_ENV) HOME="$(work)/home-b" PATH="$(CURDIR)/$(HL_TOOLS)" "$(work)/a/program" build driver "$(work)/b"
	$(HL_BUILD_ENV) HOME="$(work)/home-c" PATH="$(CURDIR)/$(HL_TOOLS)" "$(work)/b/program" build driver "$(work)/c"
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
		if [ "$$supported" = true ]; then $(MAKE) wayland-bindings WAYLAND_BUILD='"$(CURDIR)/$(HL_BUILD)/hl" build'; fi
	export HILEN_TEST_COMPILER="$(CURDIR)/$(HL_BUILD)/hl"; unset HILEN_COMPARE_RUNTIME; \
	for package in $(HL_PACKAGES); do "$$HILEN_TEST_COMPILER" test "$$package" || exit 1; done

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
	WASI_SDK="$(abspath $(WASI_SDK))" "$(WEB_HL)" build --target web tests/web/page
	node tests/web/host.ts tests/web/page/target/web/page.wasm | diff tests/web/page/expected.txt -

WEB_BROWSER ?= chromium
WEB_PROGRAMS = tests/web/page $(wildcard tests/web/programs/*.hl examples/memory/*.hl examples/threads/*.hl) \
	$(shell find examples/basics -name '*.hl' | sort) examples/projects/import_c.hl examples/projects/multiple_files \
	examples/system/arguments.hl examples/system/input.hl examples/system/time.hl \
	"examples/system/cli.hl -- demo -r src" "examples/system/subcommands.hl -- flash disk2"

.PHONY: browser-deps
browser-deps:
	npm ci --prefix tests/web --no-audit --no-fund
	node tests/web/node_modules/playwright-core/cli.js install $(WEB_BROWSER)

test-browser test-browser-media test-browser-graphics: browser-deps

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
	node tests/web/node_modules/playwright-core/cli.js install chromium --no-shell
	node tests/web/portable.ts "$(WEB_HL)" chromium --media

.PHONY: test-browser
test-browser:
	node tests/web/browser.ts "$(WEB_HL)" $(WEB_BROWSER) $(WEB_PROGRAMS)
	node tests/web/portable.ts "$(WEB_HL)" $(WEB_BROWSER)
	node tests/web/server.ts "$(WEB_HL)" $(WEB_BROWSER)

.PHONY: view-tests
view-tests:
	hl -Itests/registry/views tests/registry/views

WAYLAND_XML ?= $(shell pkg-config --variable=pkgdatadir wayland-scanner)/wayland.xml
WAYLAND_HL ?= hl
WAYLAND_BUILD ?= "$(WAYLAND_HL)"

.PHONY: wayland-bindings test-wayland
wayland-bindings: xml
	$(CC) -std=c23 -Istd -include $(LIBS)/xml/native/hilen_xml.h -c $(LIBS)/xml/native/engine.c -o target/wayland_xml.o
	$(AR) rcs target/libwayland_xml.a target/wayland_xml.o
	$(WAYLAND_BUILD) tools/wayland

test-wayland: wayland-bindings
	hl test tools/wayland
	hl test tests/sources/wayland
	@set -eu; for side in client server; do \
		out="target/protocol-$$side"; mkdir -p "$$out"; \
		cp tests/sources/wayland/generated-$$side/* "$$out"; \
		tools/wayland/target/wayland_bindings "$(WAYLAND_XML)" "$$side" "wayland-$$side.h" "$$out/protocol.hl"; \
		hl test "$$out"; \
	done

.PHONY: test-scripts
test-scripts:
	@set -eu; for name in process system time net toml; do \
		"$(HL_BUILD)/hl" run tests/sources/shorts_$$name.hl; \
	done

.PHONY: test-portable
test-portable:
	"$(HL_BUILD)/hl" run tests/sources/portable.hl


include std/data/inputs.mk
include tests/sources/graphics/packages.mk
