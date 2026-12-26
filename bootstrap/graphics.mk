GRAPHICS_ROOT ?= ..
GRAPHICS_HOST := $(shell uname -s)-$(shell uname -m)
ifeq ($(GRAPHICS_HOST),Darwin-arm64)
GRAPHICS_TARGET := macos-arm64
else ifeq ($(GRAPHICS_HOST),Linux-x86_64)
GRAPHICS_TARGET := linux-x86_64
else ifneq ($(filter Linux-aarch64 Linux-arm64,$(GRAPHICS_HOST)),)
GRAPHICS_TARGET := linux-arm64
endif
GRAPHICS_RUNTIME := $(if $(GRAPHICS_TARGET),target/graphics-$(GRAPHICS_TARGET))

.PHONY: graphics-runtime graphics-toolchain graphics-ios-simulator
graphics-ios-simulator:
	$(MAKE) -C "$(GRAPHICS_ROOT)/window" package-ios-simulator
	$(MAKE) -C "$(GRAPHICS_ROOT)/gpu" package-ios-simulator GPU_BACKEND=dawn
	$(MAKE) -C "$(GRAPHICS_ROOT)/ui" package-ios-simulator
	@set -eu; runtime=target/graphics-ios/ios-simulator; mkdir -p "$$runtime"; \
	for name in window gpu ui; do \
		src="$(GRAPHICS_ROOT)/$$name/target/ios-simulator"; \
		cp "$$src/libhilen_$$name.a" "$$runtime/"; \
		cp "$$src/LICENSE.txt" "$$runtime/$$name-LICENSE.txt"; \
	done

graphics-runtime:
ifneq ($(GRAPHICS_TARGET),)
ifeq ($(words $(wildcard $(addprefix $(GRAPHICS_ROOT)/,window/Makefile gpu/Makefile ui/Makefile))),3)
	$(MAKE) -C "$(GRAPHICS_ROOT)/window" package
	$(MAKE) -C "$(GRAPHICS_ROOT)/gpu" package WINDOW=../window/target/package
	$(MAKE) -C "$(GRAPHICS_ROOT)/ui" package WINDOW=../window/target/package GPU=../gpu/target/package
	@set -eu; mkdir -p "$(GRAPHICS_RUNTIME)"; \
	for name in window gpu ui; do \
		src="$(GRAPHICS_ROOT)/$$name/target/package"; \
		cp "$$src/libhilen_$$name.a" "$(GRAPHICS_RUNTIME)/"; \
		cp "$$src/LICENSE.txt" "$(GRAPHICS_RUNTIME)/$$name-LICENSE.txt"; \
	done
endif
endif

ifeq ($(GRAPHICS_TARGET),linux-x86_64)
ifneq ($(wildcard /nix/store),)
graphics-toolchain: linux-graphics-toolchain
endif
endif

.PHONY: linux-graphics-toolchain
linux-graphics-toolchain: graphics-runtime
	test "$(GRAPHICS_TARGET)" = linux-x86_64
	docker build --output type=local,dest=target -f bootstrap/graphics.Dockerfile .

ifeq ($(and $(filter linux-x86_64,$(GRAPHICS_TARGET)),$(wildcard /nix/store)),)
graphics-toolchain: driver graphics-runtime
	@set -eu; test -n "$(GRAPHICS_RUNTIME)" && test -d "$(GRAPHICS_RUNTIME)" || { echo "missing graphics runtime for $(GRAPHICS_HOST)" >&2; exit 1; }; \
	work=$$(mktemp -d "$(CURDIR)/target/toolchain.XXXXXXXX"); \
	sh bootstrap/install.sh install "$(HL_BUILD)/hl" "$$work/bin/hl" "$(HL_TOOLS)" "$(GRAPHICS_RUNTIME)"; \
	tar -czf "target/hilen-$(GRAPHICS_TARGET).tar.gz" -C "$$work" bin lib
endif
