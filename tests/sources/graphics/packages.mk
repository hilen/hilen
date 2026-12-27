GRAPHICS_COMPILER ?= hl
GRAPHICS_BUILD ?= "$(GRAPHICS_COMPILER)" build
GRAPHICS_ROOT ?= ..
GRAPHICS_REGISTRY ?= target/graphics-registry
GRAPHICS_TEST = tests/sources/graphics

.PHONY: publish-graphics build-geometry test-geometry
publish-graphics:
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/graphics.XXXXXXXX"); \
	export HILEN_REGISTRY="$(abspath $(GRAPHICS_REGISTRY))" XDG_CACHE_HOME="$$work/cache"; \
	for lib in libs/gm window gpu; do \
		"$(GRAPHICS_COMPILER)" publish --binary-only "$(GRAPHICS_ROOT)/$$lib"; \
	done; \
	mkdir "$$work/ui"; \
	cp -R "$(GRAPHICS_ROOT)/ui/src" "$(GRAPHICS_ROOT)/ui/icons" "$(GRAPHICS_ROOT)/ui/native" "$(GRAPHICS_ROOT)/ui/export.hl" "$$work/ui/"; \
	version=$$(awk -F'"' '/^version =/ {print $$2}' "$(GRAPHICS_ROOT)/libs/gm/hilen.toml"); \
	sed "s/^gm = .*/gm = \"$$version\"/" "$(GRAPHICS_ROOT)/ui/hilen.toml" > "$$work/ui/hilen.toml"; \
	"$(GRAPHICS_COMPILER)" publish --binary-only "$$work/ui"; \
	cp -R "$(GRAPHICS_TEST)/relay" "$$work/relay"; \
	"$(GRAPHICS_COMPILER)" publish --binary-only "$$work/relay"

build-geometry:
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/geometry.XXXXXXXX"); \
	cp -R "$(GRAPHICS_REGISTRY)" "$$work/registry"; \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/cache"; \
	test -z "$$(find "$$HILEN_REGISTRY" -type f ! -name index ! -name hilen.toml ! -name hilen.lock ! -name universal.hllib -print)"; \
	for app in geometry roundtrip; do \
		dir="$$work/$$app"; mkdir "$$dir"; \
		cp "$(GRAPHICS_TEST)/$$app.hl" "$$dir/main.hl"; \
		printf '%s\n' '[package]' "name = \"$$app\"" '[dependencies]' 'gm = "0.2.0"' > "$$dir/hilen.toml"; \
		if test "$$app" = roundtrip; then echo 'relay = "1.0.0"' >> "$$dir/hilen.toml"; fi; \
		$(GRAPHICS_BUILD) "$$dir"; \
	done; \
	mv "$$HILEN_REGISTRY" "$$work/offline"; \
	sed 's/print("geometry")/print("offline")/' "$(GRAPHICS_TEST)/geometry.hl" > "$$work/geometry/main.hl"; \
	$(GRAPHICS_BUILD) "$$work/geometry"; \
	echo "$$work" > target/geometry-apps

test-geometry:
	@set -eu; work=$$(cat target/geometry-apps); \
	for app in geometry roundtrip; do \
		dir="$$work/$$app"; expected=roundtrip; if test "$$app" = geometry; then expected=offline; fi; \
		for workers in 1 2 4 8; do \
			HILEN_WORKERS=$$workers HILEN_LISTS=1 "$$dir/target/$$app" > "$$dir/output" 2> "$$dir/log"; \
			grep -Fx "$$expected" "$$dir/output"; grep -Fx 'lists left: 0' "$$dir/log"; \
		done; \
	done

GRAPHICS_APPS ?= windows render panel frames
.PHONY: build-installed-graphics
build-installed-graphics:
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/installed-graphics.XXXXXXXX"); \
	mkdir -p "$$work/prefix" "$$work/home"; \
	tar -xzf "target/hilen-$(GRAPHICS_TARGET).tar.gz" -C "$$work/prefix"; \
	mv "$$work/prefix" "$$work/installed"; \
	unset HILEN_GRAPHICS_RUNTIME LIBRARY_PATH LD_LIBRARY_PATH CPATH C_INCLUDE_PATH; \
	export HOME="$$work/home" PATH="$$work/installed/bin:$$PATH"; \
	$(MAKE) build-geometry build-graphics GRAPHICS_COMPILER=hl GRAPHICS_BUILD='hl build'; \
	dir=$$(cat target/graphics-windows); \
	export HILEN_REGISTRY="$$(dirname "$$dir")/registry" XDG_CACHE_HOME="$$(dirname "$$dir")/cache"; \
	mv "$$HILEN_REGISTRY" "$$work/removed"; \
	lib="$$work/installed/lib/hilen/graphics/libhilen_window.a"; \
	grep -Fq "$$lib" "$$dir/link.map"; \
	mv "$$lib" "$$work/window.a"; \
	if hl build "$$dir" 2>"$$work/error"; then exit 1; fi; \
	grep -Fq "graphics runtime: $$lib" "$$work/error"; \
	cp "$$work/window.a" "$$lib"; \
	hl build "$$dir"; \
	image=$$(readlink "$$dir/target/windows"); \
	hl build "$$dir"; \
	test "$$image" = "$$(readlink "$$dir/target/windows")"; \
	echo 'int extra;' | cc -x c -c -o "$$work/extra.o" -; \
	ar rcs "$$lib" "$$work/extra.o"; \
	hl build "$$dir"; \
	test "$$image" != "$$(readlink "$$dir/target/windows")"; \
	mv "$$work/window.a" "$$lib"; \
	echo "$$work/installed" > target/graphics-prefix

.PHONY: test-installed-graphics
test-installed-graphics:
	@set -eu; \
	prefix=$$(cat target/graphics-prefix); dir=$$(cat target/graphics-panel); \
	unset HILEN_GRAPHICS_RUNTIME LIBRARY_PATH CPATH C_INCLUDE_PATH; \
	export HILEN_REGISTRY="$$(dirname "$$dir")/registry" XDG_CACHE_HOME="$$(dirname "$$dir")/cache"; \
	"$$prefix/bin/hl" test "$$dir" --filter panel_uses_installed_graphics

.PHONY: build-graphics test-graphics
build-graphics:
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/graphics-apps.XXXXXXXX"); \
	cp -R "$(GRAPHICS_REGISTRY)" "$$work/registry"; \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/cache"; \
	test -z "$$(find "$$HILEN_REGISTRY" -type f ! -name index ! -name hilen.toml ! -name hilen.lock ! -name universal.hllib -print)"; \
	for app in $(GRAPHICS_APPS); do \
		dir="$$work/$$app"; mkdir "$$dir"; \
		cp "$(GRAPHICS_TEST)/$$app.hl" "$$dir/main.hl"; \
		case $$app in windows|input) libs=window ;; render|surface) libs='window gpu' ;; panel|frames) libs='gm window gpu ui' ;; *) exit 1 ;; esac; \
		case $$app in render|surface) cp "$(GRAPHICS_ROOT)/gpu/examples/triangle/triangle.wgsl" "$$dir/" ;; esac; \
		printf '%s\n' '[package]' "name = \"$$app\"" '[dependencies]' > "$$dir/hilen.toml"; \
		for lib in $$libs; do \
			version=$$(awk -F'"' '/^version =/ {print $$2}' "$$HILEN_REGISTRY/$$lib"/*/hilen.toml); \
			echo "$$lib = \"$$version\"" >> "$$dir/hilen.toml"; \
		done; \
		echo "$$dir"; \
		if test "$$(uname -s)" = Darwin; then map="-Wl,-map,$$dir/link.map"; else map="-Wl,-Map,$$dir/link.map"; fi; \
		"$(GRAPHICS_COMPILER)" "$$map" "$$dir"; \
		mv "$$HILEN_REGISTRY" "$$work/offline"; \
		sed 's/print("/print("offline /' "$(GRAPHICS_TEST)/$$app.hl" > "$$dir/main.hl"; \
		"$(GRAPHICS_COMPILER)" "$$map" "$$dir"; \
		mv "$$work/offline" "$$HILEN_REGISTRY"; \
		for lib in $$libs; do \
			set -- "$$dir/target/.c/$$app"/[0-9]*/"$$lib.o"; \
			test "$$#" = 2; cmp "$$1" "$$2"; \
			if test "$$lib" != gm; then grep -Fq "/graphics/libhilen_$$lib.a" "$$dir/link.map"; fi; \
		done; \
		if test "$$(uname -s)" = Darwin; then otool -L "$$dir/target/$$app" > "$$dir/imports"; \
		else readelf -d "$$dir/target/$$app" > "$$dir/imports"; fi; \
		if grep -E 'lib(hilen_|SDL3|wgpu_native)' "$$dir/imports"; then exit 1; fi; \
		echo "$$dir" > target/graphics-$$app; \
	done

test-graphics:
	@set -eu; export HILEN_LISTS=1 SDL_VIDEO_DRIVER=$${SDL_VIDEO_DRIVER:-dummy}; \
	for app in $(GRAPHICS_APPS); do \
		dir=$$(cat target/graphics-$$app); \
		(cd "$$dir"; "./target/$$app") >"$$dir/output" 2>"$$dir/log" || { cat "$$dir/log"; exit 1; }; \
		grep '^offline ' "$$dir/output"; \
		grep -Fx 'lists left: 0' "$$dir/log"; \
	done
