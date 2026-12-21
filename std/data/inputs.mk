TEXT_DATA = target/text-data
UCD_HASH = 2066d1909b2ea93916ce092da1c0ee4808ea3ef8407c94b4f14f5b7eb263d28e
ZONE_HASH = 0a10eec6e13ef16b627fabed9a5f2ba61a62b1c67f327305f4e7e412a70b4aec

$(TEXT_DATA)/ucd.zip:
	mkdir -p $(@D)
	curl -fsSL https://www.unicode.org/Public/17.0.0/ucd/UCD.zip -o $@.part
	printf '%s  %s\n' $(UCD_HASH) $@.part | shasum -a 256 -c -
	mv $@.part $@

$(TEXT_DATA)/zones.zip:
	mkdir -p $(@D)
	curl -fsSL https://files.pythonhosted.org/packages/0a/66/9a06c2227fedfd4919f0eaaa8b94377d9730882a7e4f95823c9a331ab5e1/tzdata-2026.6-py2.py3-none-any.whl -o $@.part
	printf '%s  %s\n' $(ZONE_HASH) $@.part | shasum -a 256 -c -
	mv $@.part $@

.PHONY: text-data
text-data: $(TEXT_DATA)/ucd.zip $(TEXT_DATA)/zones.zip
	unzip -qo $(TEXT_DATA)/ucd.zip UnicodeData.txt DerivedNormalizationProps.txt EastAsianWidth.txt NormalizationTest.txt -d $(TEXT_DATA)
	unzip -qo $(TEXT_DATA)/zones.zip 'tzdata/*' -d $(TEXT_DATA)
	node std/data/tables.ts
