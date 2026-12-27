HL ?= hl
seed = target/win-driver
parts = array callbacks core date dictionary file function heap memory net number path print random shortest system tasks text thread time
sources = $(addprefix std/,$(addsuffix .c,$(parts)))
windows = $(addprefix std/windows/,$(addsuffix .c,host process readiness stack))

.PHONY: prepare windows linux
prepare:
	$(HL) test driver --filter portable_libraries_link_on_the_host
	$(HL) -O0 driver $(seed)

$(seed)/hl.exe: $(seed)/program.c $(seed)/program.h $(sources) $(windows) $(wildcard std/*.h) std/windows/sys/file.h
	clang -std=gnu23 -O1 -DHILEN_NATIVE_DRIVER -iquote std -Istd/windows -ffunction-sections -fdata-sections -Wl,--gc-sections,--stack,67108864 $< $(sources) $(windows) -static -lws2_32 -liphlpapi -lshlwapi -lwinpthread -lm -o $@

windows: $(seed)/hl.exe
	$(seed)/hl.exe build tests/sources/portable
	$(seed)/hl.exe run tests/sources/x64
	$(seed)/hl.exe run --release tests/sources/portable
	$(seed)/hl.exe --target windows-arm64 --release tests/sources/portable

linux:
	$(HL) run tests/sources/portable
