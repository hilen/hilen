{ callPackage, lib, stdenv, makeWrapper, hilen ? callPackage ./default.nix {} }:

{ pname, version, src, entry ? "main.hl", runtimeInputs ? [], buildInputs ? [], flags ? [] }:
stdenv.mkDerivation {
  inherit pname version src buildInputs;
  nativeBuildInputs = [ makeWrapper hilen ];
  unpackPhase = ''
    mkdir source
    if test -d "$src"; then
      cp -R "$src"/. source/
    else
      cp "$src" source/main.hl
    fi
    chmod -R u+w source
    cd source
  '';
  buildPhase = ''
    export HOME="$TMPDIR"
    hl build ${lib.escapeShellArgs flags} ${lib.escapeShellArg entry} "$TMPDIR/compiled"
  '';
  installPhase = ''
    install -Dm755 "$TMPDIR/compiled/program" "$out/bin/$pname"
    wrapProgram "$out/bin/$pname" \
      ${lib.optionalString (runtimeInputs != []) "--prefix PATH : ${lib.makeBinPath runtimeInputs}"}
  '';
}
