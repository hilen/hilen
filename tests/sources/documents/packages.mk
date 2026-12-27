DOCUMENT_COMPILER ?= driver/target/driver
DOCUMENT_REGISTRY ?= $(shell cat target/document-registry)
.PHONY: publish-document-packages build-document-packages test-document-packages
publish-document-packages: archive xml regex
	@set -eu; \
	work=$$(mktemp -d "$(CURDIR)/target/doc-release.XXXXXXXX"); \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/cache"; \
	for lib in xml regex archive diff formats log; do \
		"$(DOCUMENT_COMPILER)" publish --binary-only libraries/$$lib; \
	done; \
	version=$$(awk -F'"' '/^version =/ {print $$2}' libraries/formats/hilen.toml); \
	for lib in html pdf mail plist; do \
		mkdir "$$work/$$lib"; cp libraries/$$lib/*.hl "$$work/$$lib/"; \
		sed "s/^formats = .*/formats = \"$$version\"/" libraries/$$lib/hilen.toml > "$$work/$$lib/hilen.toml"; \
		"$(DOCUMENT_COMPILER)" publish --binary-only "$$work/$$lib"; \
	done; \
	echo "$$HILEN_REGISTRY" | tee target/document-registry

build-document-packages:
	@set -eu; \
	registry="$(abspath $(DOCUMENT_REGISTRY))"; test -d "$$registry/archive"; \
	test -z "$$(find "$$registry" -type f ! -name index ! -name hilen.toml ! -name hilen.lock ! -name universal.hllib -print)"; \
	shasum -a 256 "$$registry"/*/*/universal.hllib; \
	mkdir -p target; work=$$(mktemp -d "$(CURDIR)/target/doc-apps.XXXXXXXX"); \
	cp -R "$$registry" "$$work/registry"; \
	export HILEN_REGISTRY="$$work/registry" XDG_CACHE_HOME="$$work/cache"; \
	for app in parsers files service documents log_features; do \
		dir="$$work/$$app"; mkdir "$$dir"; source="tests/sources/$$app/main.hl"; \
		case $$app in \
			parsers) libs="xml regex" ;; \
			files) libs="archive diff"; source="tests/sources/format_checks/files.hl" ;; \
			service) libs="formats html pdf plist"; source="tests/sources/format_checks/service.hl" ;; \
			documents) libs="archive diff mail plist pdf html" ;; \
			log_features) libs=log ;; \
		esac; \
		cp "$$source" "$$dir/main.hl"; \
		printf '%s\n' '[package]' "name = \"$$app\"" '[dependencies]' > "$$dir/hilen.toml"; \
		for lib in $$libs; do \
			version=$$(awk -F'"' '/^version =/ {print $$2}' "$$registry/$$lib"/*/hilen.toml); \
			echo "$$lib = \"$$version\"" >> "$$dir/hilen.toml"; \
		done; \
		"$(DOCUMENT_COMPILER)" build "$$dir"; \
		if test "$$(uname -s)" = Darwin; then otool -L "$$dir/target/$$app" > "$$dir/imports"; \
		else readelf -d "$$dir/target/$$app" > "$$dir/imports"; fi; \
		if grep -E 'lib(expat|icu|regex|zip|hilen_xml|hilen_regex)' "$$dir/imports"; then exit 1; fi; \
	done; \
	mv "$$work/registry" "$$work/offline"; \
	echo ' ' >> "$$work/files/main.hl"; \
	"$(DOCUMENT_COMPILER)" build "$$work/files"; \
	echo "$$work" > target/document-apps

test-document-packages:
	@set -eu; \
	work=$$(cat target/document-apps); \
	export HILEN_FORMATS="$(CURDIR)/target/hilen-formats" HILEN_LISTS=1; \
	if test "$$(uname -s)" = Linux && test -z "$${HILEN_CHROMIUM:-}"; then export HILEN_CHROMIUM=$$(command -v chromium); fi; \
	for app in parsers files service documents log_features; do \
		(cd "$$work/$$app"; \
		if test "$$app" = parsers || test "$$app" = files; then export PATH=/missing TMPDIR=/missing HILEN_FORMATS=/missing; fi; \
		./target/$$app) 2>"$$work/$$app/log" || { cat "$$work/$$app/log"; exit 1; }; \
		grep -Fx 'lists left: 0' "$$work/$$app/log"; \
	done; \
	pdftotext "$$work/service/after.pdf" - | grep -Fx Replaced; \
	gzip -t "$$work/files/data.gz"; \
	tar -tf "$$work/files/sample.tar.gz" | grep -Fx empty; \
	unzip -t "$$work/files/sample.zip" >/dev/null
