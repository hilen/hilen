MUSL = musl-1.2.5
MUSL_HASH = a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4
REGEX_INPUT = target/regex-input
REGEX_DIR = libraries/regex/native
TRE_CLASSES = digit alpha alnum blank cntrl lower upper print space graph punct xdigit ctype
$(REGEX_INPUT)/$(MUSL).tar.gz:
	mkdir -p $(@D)
	curl --proto '=https' --proto-redir '=https' -fsSL https://distfiles.alpinelinux.org/distfiles/v3.21/$(@F) -o $@.part
	printf '%s  %s\n' $(MUSL_HASH) $@.part | shasum -a 256 -c -
	mv $@.part $@

$(REGEX_DIR)/engine.c: libraries/portable.mk $(REGEX_DIR)/inputs.mk $(REGEX_DIR)/config.h $(REGEX_DIR)/regex.c $(REGEX_INPUT)/$(MUSL).tar.gz
	tar -xzf $(REGEX_INPUT)/$(MUSL).tar.gz -C $(REGEX_INPUT)
	mkdir -p $(REGEX_INPUT)/headers
	cd $(REGEX_INPUT)/headers && touch assert.h stdlib.h stdio.h string.h stdint.h limits.h ctype.h wchar.h wctype.h regex.h
	cp $(REGEX_DIR)/config.h $(REGEX_INPUT)/inputs.c
	cd $(REGEX_INPUT) && sed '/^#include/d' $(MUSL)/include/regex.h >> inputs.c
	cd $(REGEX_INPUT) && sed '/^wint_t __/,$$d' $(MUSL)/src/ctype/towctrans.c >> inputs.c
	cd $(REGEX_INPUT) && for name in $(TRE_CLASSES); do sed -e '/^int __/,$$d' -e "s/table/tre_table_$$name/g" $(MUSL)/src/ctype/isw$$name.c; done >> inputs.c
	cd $(REGEX_INPUT) && sed '/^#include/d; /^#define NDEBUG/d' $(MUSL)/src/regex/tre.h >> inputs.c
	cd $(REGEX_INPUT) && for unit in tre-mem regcomp regexec; do sed '/^#include/d' $(MUSL)/src/regex/$$unit.c; done >> inputs.c
	sed -n '/^static const char messages/,/^};/p' $(REGEX_INPUT)/$(MUSL)/src/regex/regerror.c >> $(REGEX_INPUT)/inputs.c
	cat $(REGEX_DIR)/regex.c >> $(REGEX_INPUT)/inputs.c
	$(call portable_source,$(REGEX_INPUT),-I$(MUSL)/src/ctype)
	printf '%s\n' '#include "../std/core.h"' '#include "../std/hilen_sync.h"' '#include <stdatomic.h>' '#include <limits.h>' > $(REGEX_INPUT)/engine.c
	sed -E 's/(^|[^a-zA-Z0-9_])(isw[a-z]+|wcschr|wctype|mbtowc|messages)([^a-zA-Z0-9_])/\1hl_tre_\2\3/g' $(REGEX_INPUT)/library.c >> $(REGEX_INPUT)/engine.c
	mv $(REGEX_INPUT)/engine.c $@

regex: $(REGEX_DIR)/engine.c
	mkdir -p target/package-regex
	cp $(REGEX_INPUT)/$(MUSL)/COPYRIGHT target/package-regex/musl.txt
	cp $(REGEX_INPUT)/$(MUSL)/src/regex/tre.h target/package-regex/tre.txt
