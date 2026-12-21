PORTABLE_CLANG ?= $(if $(HILEN_CLANG),$(HILEN_CLANG),clang)
define portable_source
	set -eu; cd $(1); \
	for width in 32 64; do \
		if test "$$width" = 32; then max=0xffffffffU; else max=0xffffffffffffffffULL; fi; \
		$(PORTABLE_CLANG) -E -P -undef -nostdinc -Iheaders $(2) \
			-DSIZE_MAX=$$max -DUINTPTR_MAX=$$max -DUINT_MAX=0xffffffffU -DUINT32_MAX=0xffffffffU \
			-DINT_MAX=2147483647 -DINT32_MAX=2147483647 -DUINT16_MAX=65535 -DCHAR_BIT=8 \
			-DNDEBUG '-Dassert(x)=((void)0)' inputs.c -o library$$width.c; \
	done; \
	{ echo '#if SIZE_MAX == UINT32_MAX'; cat library32.c; echo '#else'; cat library64.c; echo '#endif'; } > library.c
endef
