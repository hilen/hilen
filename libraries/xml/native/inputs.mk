EXPAT = expat-2.11.0
EXPAT_HASH = 61e7614b602201c28a189dafee78f5bceaee192bbde46a930752ff09cf5542fa
XML_INPUT = target/xml-input
XML_DIR = libraries/xml/native

$(XML_INPUT)/$(EXPAT).tar.xz:
	mkdir -p $(@D)
	curl --proto '=https' --proto-redir '=https' -fsSL https://github.com/libexpat/libexpat/releases/download/R_2_11_0/$(@F) -o $@.part
	printf '%s  %s\n' $(EXPAT_HASH) $@.part | shasum -a 256 -c -
	mv $@.part $@

$(XML_DIR)/engine.c: libraries/portable.mk $(XML_DIR)/portable.sed $(XML_DIR)/inputs.mk $(XML_DIR)/config.h $(XML_DIR)/xml.c $(XML_INPUT)/$(EXPAT).tar.xz
	tar -xJf $(XML_INPUT)/$(EXPAT).tar.xz -C $(XML_INPUT)
	mkdir -p $(XML_INPUT)/headers/sys
	cd $(XML_INPUT)/headers && touch assert.h stdlib.h stdio.h string.h stdint.h stddef.h limits.h stdbool.h math.h errno.h wchar.h sys/time.h sys/types.h unistd.h fcntl.h
	cp $(XML_DIR)/config.h $(XML_INPUT)/headers/expat_config.h
	sed -f $(XML_DIR)/portable.sed $(XML_INPUT)/$(EXPAT)/lib/xmlparse.c > $(XML_INPUT)/parser.c
	printf '%s\n' '#include "parser.c"' '#include "xcs.c"' '#include "xmlrole.c"' '#include "xmltok.c"' '#include "../../$(XML_DIR)/xml.c"' > $(XML_INPUT)/inputs.c
	$(call portable_source,$(XML_INPUT),-I$(EXPAT)/lib)
	printf '%s\n' '#include "../std/core.h"' '#include "../std/storage.h"' '#include <limits.h>' > $(XML_INPUT)/engine.c
	cat $(XML_INPUT)/library.c >> $(XML_INPUT)/engine.c
	mv $(XML_INPUT)/engine.c $@

xml: $(XML_DIR)/engine.c
	mkdir -p target/package-xml
	cp $(XML_INPUT)/$(EXPAT)/COPYING target/package-xml/expat.txt
