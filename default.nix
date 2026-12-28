{ lib, stdenv, makeWrapper, coreutils, binutils, llvmPackages }:

stdenv.mkDerivation {
  pname = "hilen";
  version = "unstable";
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [ ./bootstrap ./compiler ./driver ./std ];
  };
  nativeBuildInputs = [ makeWrapper ];
  buildPhase = ''
    export HOME="$TMPDIR"
    $CC -O0 -std=c23 -pthread -ffunction-sections -fdata-sections -Wl,--gc-sections \
      bootstrap/compiler/program.c bootstrap/compiler/std/*.c -lm -latomic -o seed-hl
    export NIX_CFLAGS_COMPILE="$NIX_CFLAGS_COMPILE -O0"
    ./seed-hl build driver target
  '';
  installPhase = ''
    install -Dm755 target/program "$out/bin/hl"
    wrapProgram "$out/bin/hl" \
      --prefix PATH : ${lib.makeBinPath [ stdenv.cc binutils coreutils ]} \
      --set-default HILEN_NATIVE_CLANG ${llvmPackages.clang}/bin/clang \
      --set-default HILEN_CLANG ${llvmPackages.clang-unwrapped}/bin/clang
  '';
  meta.platforms = lib.platforms.linux;
}
