let
  source = builtins.fetchTarball {
    url = "https://releases.nixos.org/nixpkgs/nixpkgs-27.05pre1144026.1e69be93f906/nixexprs.tar.zst";
    sha256 = "sha256-TqYGLvvevR9E1EF4SG3Juq2yTNZ3bhzbSDR5BchNoX4=";
  };
  pkgs = import source {};
  compiler = pkgs.callPackage ../default.nix {};
in
pkgs.mkShellNoCC {
  packages = with pkgs; [
    clang
    go
    rustup
    dotnetCorePackages.sdk_10_0-bin
    zlib.dev
    pcre2.dev
    pcre2
    uv
  ];
  HILEN_TEST_COMPILER = "${compiler}/bin/hl";
  NIX_ENFORCE_NO_NATIVE = "0";
  PYTHONDONTWRITEBYTECODE = "1";
}
