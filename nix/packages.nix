{ ... }:
{
  perSystem =
    {
      system,
      pkgs,
      lib,
      ...
    }:
    let
      base = rec {
        checks.headless-ghostty = packages.default;

        packages = {
          default = pkgs.callPackage ./_package.nix { };

          # Exposed so release recipes can inspect the static library without
          # running the whole Nix build.
          libghostty-vt-dev = pkgs.libghostty-vt.dev;
        };

        apps.default = {
          type = "app";
          program = lib.getExe packages.default;
        };
      };
    in
    base
    // lib.optionalAttrs (lib.hasSuffix "-linux" system) {
      packages = base.packages // {
        # A musl-linked static archive for release binaries; exposed as the
        # dev output (headers + libghostty-vt.a) so scripts can build it.
        libghostty-vt-musl-dev =
          (pkgs.callPackage ../pkgs/libghostty-vt-musl.nix {
            target = "${system}-musl";
          }).dev;
      };
    };
}
