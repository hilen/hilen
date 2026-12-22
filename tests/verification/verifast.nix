let
  packages = (builtins.getFlake "nixpkgs").legacyPackages;
  host = packages.${builtins.currentSystem};
  linux = packages.x86_64-linux;
  version = "26.10";
  archive = host.fetchurl {
    url = "https://github.com/verifast/verifast/releases/download/${version}/verifast-${version}-linux.tar.gz";
    hash = "sha256-WtKmWZdFf9WZaif5MQfvflLJDA0StjtuZ/esvHPpDv0=";
  };
  tools = host.runCommand "verifast-${version}" {} ''
    mkdir "$out"
    tar -xzf ${archive} -C "$out" --strip-components=1 verifast-${version}/bin
  '';
  loader = "${linux.glibc}/lib/ld-linux-x86-64.so.2";
  libraries = host.lib.makeLibraryPath [ linux.glibc linux.stdenv.cc.cc.lib linux.zlib ];
  emulate = host.lib.optionalString host.stdenv.hostPlatform.isAarch64 "${host.qemu-user}/bin/qemu-x86_64";
in
host.writeShellScriptBin "verifast" ''
  exec ${emulate} ${loader} --library-path "${tools}/bin:${libraries}" \
    ${tools}/bin/verifast -bindir ${tools}/bin "$@"
''
