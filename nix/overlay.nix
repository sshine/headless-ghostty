{ ... }:
{
  flake.overlays.default = final: _prev: {
    headless-ghostty = final.callPackage ./_package.nix { };
  };
}
