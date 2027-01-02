GRAPHICS_ROOT ?= $(if $(wildcard ../libs/speech/native/build.sh),../libs,..)
GRAPHICS_HOST := $(shell uname -s)-$(shell uname -m)
ifeq ($(GRAPHICS_HOST),Darwin-arm64)
GRAPHICS_TARGET := macos-arm64
else ifeq ($(GRAPHICS_HOST),Linux-x86_64)
GRAPHICS_TARGET := linux-x86_64
else ifneq ($(filter Linux-aarch64 Linux-arm64,$(GRAPHICS_HOST)),)
GRAPHICS_TARGET := linux-arm64
endif
GRAPHICS_RUNTIME := $(if $(GRAPHICS_TARGET),target/graphics-$(GRAPHICS_TARGET))

.PHONY: graphics-runtime graphics-toolchain graphics-ios graphics-ios-simulator
graphics-ios graphics-ios-simulator: graphics-%:
	$(MAKE) -C "$(GRAPHICS_ROOT)/window" package-$*
	$(MAKE) -C "$(GRAPHICS_ROOT)/gpu" package-$* GPU_BACKEND=dawn
	$(MAKE) -C "$(GRAPHICS_ROOT)/ui" package-$*
	@set -eu; runtime=target/graphics-ios/$*; mkdir -p "$$runtime"; \
	for name in window gpu ui; do \
		src="$(GRAPHICS_ROOT)/$$name/target/$*"; \
		cp "$$src/libhilen_$$name.a" "$$runtime/"; \
		cp "$$src/LICENSE.txt" "$$runtime/$$name-LICENSE.txt"; \
	done

graphics-runtime:
ifeq ($(GRAPHICS_TARGET),macos-arm64)
ifneq ($(wildcard $(GRAPHICS_ROOT)/speech/native/build.sh),)
	$(MAKE) -C "$(GRAPHICS_ROOT)/speech" media
	mkdir -p "$(GRAPHICS_RUNTIME)"
	cp "$(GRAPHICS_ROOT)/speech/target/package/libhilen_media.a" "$(GRAPHICS_RUNTIME)/"
	cp "$(GRAPHICS_ROOT)/speech/target/package/LICENSE.txt" "$(GRAPHICS_RUNTIME)/media-LICENSE.txt"
endif
endif
ifneq ($(GRAPHICS_TARGET),)
ifeq ($(words $(wildcard $(addprefix $(GRAPHICS_ROOT)/,window/Makefile gpu/Makefile ui/Makefile))),3)
	$(MAKE) -C "$(GRAPHICS_ROOT)/window" package
	$(MAKE) -C "$(GRAPHICS_ROOT)/gpu" package WINDOW=../window/target/package
ifneq ($(wildcard $(GRAPHICS_ROOT)/ui/native/hilen_ui.h),)
	$(MAKE) -C "$(GRAPHICS_ROOT)/ui" package WINDOW=../window/target/package GPU=../gpu/target/package
endif
	@set -eu; mkdir -p "$(GRAPHICS_RUNTIME)"; \
	for name in window gpu $(if $(wildcard $(GRAPHICS_ROOT)/ui/native/hilen_ui.h),ui); do \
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
