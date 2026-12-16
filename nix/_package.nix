# The build definition, shared by this flake's packages and by the overlay.
#
# Taking `pkgs` as an argument (rather than closing over this flake's own) is what
# lets the overlay build against the consumer's nixpkgs, so downstream can override
# and cross-compile it. That requires a committed Cargo.nix: crate2nix's
# appliedCargoNix generates at evaluation time, which would force IFD on consumers.
{ pkgs, ... }:
let
  cargoNix = import ../Cargo.nix { inherit pkgs; };
  ghosttyVt = pkgs.libghostty-vt;
in
cargoNix.workspaceMembers.headless-ghostty.build.overrideAttrs (prev: {
  # build.rs links the static libghostty-vt archive from the dev output. The
  # archive is already static; consumers get a single self-contained binary.
  LIBGHOSTTY_VT_DEV = "${ghosttyVt.dev}";
  buildInputs =
    (prev.buildInputs or [ ])
    ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isDarwin [
      pkgs.libiconv
    ];
  meta = (prev.meta or { }) // {
    description = "Headless Ghostty VT runner and screenshot tool";
    mainProgram = "headless-ghostty";
  };
})
