# libghostty-vt built for the musl target with the host Zig compiler.
# Nixpkgs' libghostty-vt is built for the host libc; linking that archive into
# a musl Rust binary fails on glibc-only *_64 symbols. This reuses the same
# upstream source, Zig cache and flags with -Dtarget added.
{
  lib,
  stdenv,
  callPackage,
  fetchFromGitHub,
  gitMinimal,
  ncurses,
  pkg-config,
  zig_0_17,
  target,
}:
stdenv.mkDerivation (finalAttrs: {
  pname = "libghostty-vt-musl";
  version = "1.0.2";

  src = fetchFromGitHub {
    owner = "ghostty-org";
    repo = "ghostty";
    tag = "vt-${finalAttrs.version}";
    hash = "sha256-/l6pAeGSLe2+ttGl/GvJJzXdHP8rg6wPhuKeyQ42QAo=";
  };

  deps = callPackage ./ghostty-deps.nix {
    name = "${finalAttrs.pname}-cache-${finalAttrs.version}";
  };

  __structuredAttrs = true;
  strictDeps = true;

  nativeBuildInputs = [
    gitMinimal
    ncurses
    pkg-config
    zig_0_17
  ];

  dontSetZigDefaultFlags = true;

  zigBuildFlags = [
    "--system"
    "${finalAttrs.deps}"
    "-Dlib-version-string=${finalAttrs.version}"
    "-Dtarget=${target}"
    "-Dcpu=baseline"
    "-Doptimize=ReleaseFast"
    "-Dapp-runtime=none"
    "-Demit-lib-vt=true"
    "-Dsimd=true"
  ];

  doCheck = false;

  outputs = [
    "out"
    "dev"
  ];

  postInstall = ''
    mkdir -p "$dev/lib"
    mv "$out/lib/libghostty-vt.a" "$dev/lib/"
  '';

  postFixup = ''
    substituteInPlace "$dev/share/pkgconfig/libghostty-vt-static.pc" \
      --replace-fail "$out" "$dev" || true
    substituteInPlace "$dev/lib/pkgconfig/libghostty-vt-static.pc" \
      --replace-fail "$out" "$dev" || true
  '';
})
