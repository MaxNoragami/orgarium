{
  description = "Orgarium, an editor for Org notes";

  # Unstable, for the Rust that CI builds with.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      forAll =
        f:
        nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (
          system: f nixpkgs.legacyPackages.${system}
        );
    in
    {
      packages = forAll (pkgs: rec {
        orgarium = pkgs.callPackage ./packaging/nix/package.nix { };
        default = orgarium;
      });

      overlays.default = final: _: {
        orgarium = final.callPackage ./packaging/nix/package.nix { };
      };

      devShells = forAll (
        pkgs:
        let
          orgarium = self.packages.${pkgs.stdenv.hostPlatform.system}.orgarium;
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [ orgarium ];
            packages = with pkgs; [
              clippy
              rustfmt
            ];
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath orgarium.runtimeLibs;
          };
        }
      );
    };
}
