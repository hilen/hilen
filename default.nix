{ lib, stdenv, makeWrapper, icu, coreutils, binutils }:

stdenv.mkDerivation {
  pname = "hilen";
  version = "unstable";
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [ ./bootstrap ./compiler ./standalone ./std ];
  };
  nativeBuildInputs = [ makeWrapper ];
  postPatch = ''
    substituteInPlace standalone/runtime.hl standalone/archive.hl \
      --replace-fail /usr/bin/ar "${binutils}/bin/ar"
  '';
  buildPhase = ''
    export HOME="$TMPDIR"
    $CC -O0 -std=c23 -pthread -ffunction-sections -fdata-sections -Wl,--gc-sections \
      bootstrap/compiler/program.c bootstrap/compiler/std/*.c -lm -latomic -o seed-hl
    export NIX_CFLAGS_COMPILE="$NIX_CFLAGS_COMPILE -O0"
    ./seed-hl standalone target
  '';
  installPhase = ''
    install -Dm755 target/program "$out/bin/hl"
    wrapProgram "$out/bin/hl" \
      --prefix PATH : ${lib.makeBinPath [ stdenv.cc binutils coreutils ]} \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ icu ]}
  '';
  meta.platforms = lib.platforms.linux;
}
