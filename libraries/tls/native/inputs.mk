TLS_INPUT = target/tls-input
TLS_RENAMES = supported_init local_err_translation psa_global_data_t global_data psa_aead_setup psa_cipher_setup psa_mac_setup \
	ssl_parse_renegotiation_info ssl_parse_encrypt_then_mac_ext ssl_parse_extended_ms_ext ssl_write_encrypt_then_mac_ext \
	ssl_write_extended_ms_ext ssl_write_supported_point_formats_ext ssl_tls13_certificate_request_coordinate \
	ssl_tls13_handshake_wrapup ssl_tls13_parse_supported_versions_ext ssl_tls13_write_key_share_ext
TLS_UNITS = $(filter-out des,$(MBED_UNITS)) threading aes cipher cipher_wrap gcm ecdh rsa_alt_helpers rsa hkdf x509 x509_crt \
	psa_crypto psa_crypto_client psa_crypto_aead psa_crypto_cipher psa_crypto_driver_wrappers_no_static psa_crypto_ecp psa_crypto_hash \
	psa_crypto_mac psa_crypto_random psa_crypto_rsa psa_crypto_slot_management psa_util \
	ssl_ciphersuites ssl_client ssl_msg ssl_tls ssl_tls12_client ssl_tls12_server ssl_tls13_keys ssl_tls13_client ssl_tls13_server ssl_tls13_generic
$(TLS_INPUT)/library.c: libraries/portable.mk $(TLS_DIR)/tls.c $(CRYPTO_DIR)/tail.h $(CRYPTO_DIR)/inputs.mk $(TLS_DIR)/inputs.mk $(TLS_DIR)/config.h $(CRYPTO_DIR)/config.h $(CRYPTO_INPUT)/$(MBED).tar.bz2
	mkdir -p $(TLS_INPUT)/headers
	tar -xjf $(CRYPTO_INPUT)/$(MBED).tar.bz2 -C $(TLS_INPUT)
	cd $(TLS_INPUT)/headers && touch assert.h stdlib.h stdio.h string.h stdint.h stddef.h limits.h inttypes.h stdarg.h stdbool.h time.h
	echo 'typedef void *mbedtls_threading_mutex_t;' > $(TLS_INPUT)/headers/threading_alt.h
	sed '/MBEDTLS_DES_C/d' $(CRYPTO_DIR)/config.h $(TLS_DIR)/config.h > $(TLS_INPUT)/$(MBED)/include/mbedtls/mbedtls_config.h
	cd $(TLS_INPUT) && for unit in $(TLS_UNITS); do \
		for name in $(TLS_RENAMES); do echo "#define $$name $${unit}_$$name"; done; \
		printf '#include "%s.c"\n' "$$unit"; \
		for name in $(TLS_RENAMES); do echo "#undef $$name"; done; \
	done > inputs.c
	sed '/^#undef FOR/,$$d' $(CRYPTO_DIR)/tail.h >> $(TLS_INPUT)/inputs.c
	echo '#include "../../$(TLS_DIR)/tls.c"' >> $(TLS_INPUT)/inputs.c
	$(call portable_source,$(TLS_INPUT),-I$(MBED)/library -I$(MBED)/include)

$(TLS_DIR)/engine.c: $(TLS_INPUT)/library.c $(TLS_DIR)/prefix.h $(CRYPTO_DIR)/prefix.h
	cat $(CRYPTO_DIR)/prefix.h $(TLS_DIR)/prefix.h > $(TLS_INPUT)/engine.c
	sed -E 's/union rep /union tls_rep /g; s/struct tm([^a-zA-Z0-9_])/TlsCalendar\1/g; s/(^|[^a-zA-Z0-9_])(mbedtls_|MBEDTLS_|psa_|PSA_|secp256r1_|ecp_|ecdsa_|eckey_|eckeydh_|exp_mod_|asn1_|oid_|mpi_|pk_|md_name|hl_sha[25]|add_sub_mpi|derive_mpi|extract_carry|supported_digests)/\1hl_tls_\2/g' $< >> $(TLS_INPUT)/engine.c
	echo '#pragma clang diagnostic pop' >> $(TLS_INPUT)/engine.c
	mv $(TLS_INPUT)/engine.c $@
