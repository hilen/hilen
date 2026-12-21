GRAPHICS_REGISTRY ?= target/graphics-registry
GRAPHICS_ROOT ?= ..
GRAPHICS_TARGET ?= linux-x86_64
GRAPHICS_APPS = windows render panel frames surface input
GRAPHICS_IMAGE = hilen-clean-graphics

.PHONY: clean-graphics-images build-clean-graphics test-clean-graphics
clean-graphics-images:
	docker build --target consumer -t $(GRAPHICS_IMAGE):consumer -f tests/install/graphics.Dockerfile .
	docker build --target desktop -t $(GRAPHICS_IMAGE):desktop -f tests/install/graphics.Dockerfile .

build-clean-graphics: clean-graphics-images
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/clean-apps.XXXXXXXX"); \
	mkdir -p "$$work/target" "$$work/tests/sources" "$$work/gpu/examples/triangle" "$$work/bin"; \
	cp -R tests/sources/graphics "$$work/tests/sources/"; \
	cp tests/sources/graphics/packages.mk "$$work/Makefile"; \
	cp -R "$(GRAPHICS_REGISTRY)" "$$work/registry"; \
	cp "$(GRAPHICS_ROOT)/gpu/examples/triangle/triangle.wgsl" "$$work/gpu/examples/triangle/"; \
	cp "target/hilen-$(GRAPHICS_TARGET).tar.gz" "$$work/target/"; \
	docker run --rm --network none -v "$$work:/work" $(GRAPHICS_IMAGE):consumer \
		make build-installed-graphics GRAPHICS_ROOT=/work GRAPHICS_REGISTRY=/work/registry \
		GRAPHICS_TARGET="$(GRAPHICS_TARGET)" GRAPHICS_APPS="$(GRAPHICS_APPS)"; \
	for app in geometry roundtrip; do \
		dir=$$(basename "$$(cat "$$work/target/geometry-apps")"); \
		cp "$$work/target/$$dir/$$app/target/$$app" "$$work/bin/"; \
	done; \
	for app in $(GRAPHICS_APPS); do \
		dir=$$(cat "$$work/target/graphics-$$app"); \
		cp "$$work/$${dir#/work/}/target/$$app" "$$work/bin/"; \
	done; \
	cp "$$work/gpu/examples/triangle/triangle.wgsl" "$$work/bin/"; \
	echo "$$work" > target/clean-app-root

test-clean-graphics:
	@set -eu; work=$$(cat target/clean-app-root); \
	docker run --rm --network none -v "$$work:/work" $(GRAPHICS_IMAGE):consumer make test-installed-graphics; \
	docker run --rm --network none --read-only --tmpfs /tmp:exec -v "$$work/bin:/work:ro" \
		-e HILEN_LISTS=1 -e XDG_RUNTIME_DIR=/tmp -e XDG_CACHE_HOME=/tmp/cache \
		$(GRAPHICS_IMAGE):desktop sh -ec '\
			test ! -e /nix; \
			for app in geometry roundtrip windows panel frames render surface input; do \
				case "$$app" in \
					surface|input) SDL_VIDEO_DRIVER=x11 timeout 35 xvfb-run -a "./$$app" ;; \
					*) SDL_VIDEO_DRIVER=dummy timeout 25 "./$$app" ;; \
				esac 2>/tmp/log || { cat /tmp/log; exit 1; }; \
				grep -Fx "lists left: 0" /tmp/log; \
			done'
