CRYPTO_INPUT = target/crypto-input
MBED = mbedtls-3.6.8
MONO = monocypher-4.0.3
MBED_HASH = bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b
MONO_HASH = 40904ada5c7ee4f7741733e38b69a30a4b0561cbffba5ffe7c2dce16136d540251ec0d9056ff606510d3b5b708fb8a40db7e0870d4a0b2dc17ba2bfb880f8965
MBED_UNITS = constant_time platform_util bignum_core bignum bignum_mod_raw bignum_mod asn1parse asn1write base64 des sha1 md oid pem ecp_curves ecp ecdsa pk_ecc pk_wrap pk pkparse
$(CRYPTO_INPUT)/$(MBED).tar.bz2:
	mkdir -p $(@D)
	curl --proto '=https' --proto-redir '=https' -fLsS https://github.com/Mbed-TLS/mbedtls/releases/download/$(MBED)/$(@F) -o $@.part
	printf '%s  %s\n' $(MBED_HASH) $@.part | shasum -a 256 -c -
	mv $@.part $@
$(CRYPTO_INPUT)/$(MONO).tar.gz:
	mkdir -p $(@D)
	curl --proto '=https' --proto-redir '=https' -fLsS https://monocypher.org/download/$(@F) -o $@.part
	printf '%s  %s\n' $(MONO_HASH) $@.part | shasum -a 512 -c -
	mv $@.part $@

$(CRYPTO_DIR)/engine.c: libraries/portable.mk $(CRYPTO_DIR)/inputs.mk $(CRYPTO_DIR)/tail.h $(CRYPTO_DIR)/prefix.h $(CRYPTO_DIR)/config.h $(CRYPTO_DIR)/crypto.c $(CRYPTO_INPUT)/$(MBED).tar.bz2 $(CRYPTO_INPUT)/$(MONO).tar.gz
	tar -xjf $(CRYPTO_INPUT)/$(MBED).tar.bz2 -C $(CRYPTO_INPUT)
	tar -xzf $(CRYPTO_INPUT)/$(MONO).tar.gz -C $(CRYPTO_INPUT)
	mkdir -p $(CRYPTO_INPUT)/headers
	cd $(CRYPTO_INPUT)/headers && touch assert.h stdlib.h stdio.h string.h stdint.h stddef.h limits.h inttypes.h stdarg.h stdbool.h
	cp $(CRYPTO_DIR)/config.h $(CRYPTO_INPUT)/$(MBED)/include/mbedtls/mbedtls_config.h
	cd $(CRYPTO_INPUT) && printf '#include "%s.c"\n' $(addprefix $(MBED)/library/,$(MBED_UNITS)) $(MONO)/src/monocypher > inputs.c
	echo '#include "tail.h"' >> $(CRYPTO_INPUT)/inputs.c
	$(call portable_source,$(CRYPTO_INPUT),-I$(MBED)/library -I$(MBED)/include -I../../$(CRYPTO_DIR) -I$(MONO)/src)
	cat $(CRYPTO_DIR)/prefix.h $(CRYPTO_INPUT)/library.c > $(CRYPTO_INPUT)/engine.c
	echo '#pragma clang diagnostic pop' >> $(CRYPTO_INPUT)/engine.c
	mv $(CRYPTO_INPUT)/engine.c $@

.PHONY: crypto
crypto: $(CRYPTO_DIR)/engine.c
	mkdir -p target/package-crypto
	cp $(CRYPTO_INPUT)/$(MBED)/LICENSE target/package-crypto/mbedtls.txt
	cp $(CRYPTO_INPUT)/$(MONO)/LICENCE.md target/package-crypto/monocypher.txt
