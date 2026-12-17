.DEFAULT_GOAL := standalone

.PHONY: check install
check: test-standalone
	typos

HL_INSTALL ?= $(shell command -v hl || echo "$HOME/.local/bin/hl")

install: standalone
	mkdir -p "$(dir $(HL_INSTALL))"
	install -m 755 "$(HL_BUILD)/hl" "$(HL_INSTALL)"

OPENSSL_PREFIX ?= /opt/homebrew/opt/openssl@3
TLS_DIR = libraries/tls/native

.PHONY: tls
tls: target/native/libhilen_tls.a

target/native/libhilen_tls.a: $(TLS_DIR)/tls.c $(TLS_DIR)/hilen_tls.h $(OPENSSL_PREFIX)/lib/libssl.a $(OPENSSL_PREFIX)/lib/libcrypto.a
	mkdir -p $(@D)
	$(CC) -std=c23 -O2 -I$(OPENSSL_PREFIX)/include -c $< -o $(@D)/tls.o
	/usr/bin/libtool -static -o $@ $(@D)/tls.o $(OPENSSL_PREFIX)/lib/libssl.a $(OPENSSL_PREFIX)/lib/libcrypto.a

HL_BUILD = target/self-host
HL_PACKAGES = tests/compiler standalone tests/driver tests/sources/typed tests/sources/lifetimes tests/sources/emission tests/c tests/server tests/integration tests/self_host

.PHONY: standalone test-standalone
standalone: $(HL_BUILD)/seed/hl
	$(eval work := $(shell mktemp -d "$(CURDIR)/$(HL_BUILD)/build.XXXXXXXX"))
	test -n "$(work)"
	mkdir "$(work)/tools" "$(work)/home-a" "$(work)/home-b" "$(work)/home-c"
	ln -s /usr/bin/cc /usr/bin/as /usr/bin/ld /bin/cat "$(work)/tools/"
	env -i HOME="$(work)/home-a" PATH="$(work)/tools" "$(HL_BUILD)/seed/hl" standalone "$(work)/a"
	env -i HOME="$(work)/home-b" PATH="$(work)/tools" "$(work)/a/program" standalone "$(work)/b"
	env -i HOME="$(work)/home-c" PATH="$(work)/tools" "$(work)/b/program" standalone "$(work)/c"
	cd "$(work)/b" && find . \( -name '*.c' -o -name '*.h' \) -type f | LC_ALL=C sort > ../first
	cd "$(work)/c" && find . \( -name '*.c' -o -name '*.h' \) -type f | LC_ALL=C sort > ../second
	cmp "$(work)/first" "$(work)/second"
	test -s "$(work)/c/program.c" && test -s "$(work)/c/program.h"
	cd "$(work)" && while read -r file; do cmp "b/$$file" "c/$$file" || exit 1; done < first
	wc -l "$(work)/first"
	cp "$(work)/c/program" "$(work)/hl"
	mv "$(work)/hl" "$(HL_BUILD)/hl"

$(HL_BUILD)/seed/hl: bootstrap/compiler.tar.gz
	mkdir -p "$(@D)"
	tar -xzf "$<" -C "$(@D)"
	cd "$(@D)" && $(CC) -std=c23 -pthread -ffunction-sections -fdata-sections -Wl,-dead_strip program.c std/*.c -lm -o hl

test-standalone: standalone tls
	export HILEN_TEST_COMPILER="$(CURDIR)/$(HL_BUILD)/hl"; unset HILEN_COMPARE_RUNTIME; \
	for package in $(HL_PACKAGES); do "$$HILEN_TEST_COMPILER" test "$$package" || exit 1; done
