# Prebuilt release binaries, for consumers who want headless-ghostty without
# a Rust/Zig toolchain entering their build closure.
#
# The pinned version deliberately trails Cargo.toml: it names the last tag
# whose artifacts are published. Bump it after a tag's Release workflow has
# finished, with `just release-hashes` for the values.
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
      release = {
        version = "0.1.0";
        hashes = {
          "x86_64-linux" = "sha256-DxpGQYHiGsjHc1lBzG2br3N6V2DZd2oM8tVIwXToXjA=";
          "aarch64-linux" = "sha256-xSSzBSkF4U5xYuBmUITDJTygyO+SVoyi0GRUrqmfpJc=";
          "aarch64-darwin" = "sha256-G1Mw9ohmwmKo84vBR6UAsBG4uqDNK99XXITQ1ipaC+M=";
        };
      };

      triple = {
        "x86_64-linux" = "x86_64-unknown-linux-musl";
        "aarch64-linux" = "aarch64-unknown-linux-musl";
        "aarch64-darwin" = "aarch64-apple-darwin";
      };

      tag = "v${release.version}";

      tarball = pkgs.fetchurl {
        url = "https://github.com/sshine/headless-ghostty/releases/download/${tag}/headless-ghostty-${tag}-${triple.${system}}.tar.gz";
        hash = release.hashes.${system};
      };
    in
    lib.optionalAttrs (release.hashes ? ${system}) {
      packages.headless-ghostty-bin =
        pkgs.runCommand "headless-ghostty-bin-${release.version}"
          {
            meta = {
              description = "Headless Ghostty VT runner and screenshot tool (prebuilt)";
              mainProgram = "headless-ghostty";
              license = with lib.licenses; [
                mit
                asl20
              ];
              platforms = lib.attrNames release.hashes;
              sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
            };
          }
          ''
            tar -xzf ${tarball}
            install -Dm755 headless-ghostty $out/bin/headless-ghostty
          '';
    };
}
