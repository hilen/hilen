MINIZ = miniz-3.1.2
MINIZ_HASH = f0446d863f9c19926ad9483c523fdc42e42b8d4a6a431d27e09d49c79a140d9a
ARCHIVE_INPUT = target/archive-input
ARCHIVE_DIR = libraries/archive/native
$(ARCHIVE_INPUT)/$(MINIZ).zip:
	mkdir -p $(@D)
	curl --proto '=https' --proto-redir '=https' -fsSL https://github.com/richgel999/miniz/releases/download/3.1.2/$(@F) -o $@.part
	printf '%s  %s\n' $(MINIZ_HASH) $@.part | shasum -a 256 -c -
	mv $@.part $@

$(ARCHIVE_DIR)/engine.c: libraries/portable.mk $(ARCHIVE_DIR)/inputs.mk $(ARCHIVE_DIR)/config.h $(ARCHIVE_DIR)/archive.c $(ARCHIVE_INPUT)/$(MINIZ).zip
	unzip -qo $(ARCHIVE_INPUT)/$(MINIZ).zip miniz.h miniz.c LICENSE -d $(ARCHIVE_INPUT)
	mkdir -p $(ARCHIVE_INPUT)/headers
	cd $(ARCHIVE_INPUT)/headers && touch assert.h stdlib.h stdio.h string.h stdint.h stddef.h limits.h
	cat $(ARCHIVE_DIR)/config.h $(ARCHIVE_INPUT)/miniz.c $(ARCHIVE_DIR)/archive.c > $(ARCHIVE_INPUT)/inputs.c
	$(call portable_source,$(ARCHIVE_INPUT))
	printf '%s\n' '#include "../std/core.h"' '#include <limits.h>' > $(ARCHIVE_INPUT)/engine.c
	cat $(ARCHIVE_INPUT)/library.c >> $(ARCHIVE_INPUT)/engine.c
	mv $(ARCHIVE_INPUT)/engine.c $@

.PHONY: archive
archive: $(ARCHIVE_DIR)/engine.c
	mkdir -p target/package-archive
	cp $(ARCHIVE_INPUT)/LICENSE target/package-archive/miniz.txt
