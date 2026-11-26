let
  pkgs = (builtins.getFlake "github:NixOS/nixpkgs/8ce4ef6cb6f871616146b9fe26d2a5ae594e94fe").legacyPackages.${builtins.currentSystem};
  gfx = with pkgs; [ wayland libxkbcommon vulkan-loader fontconfig freetype libx11 libxcb libxcb-util ];
in pkgs.mkShell {
  packages = with pkgs; [ cargo clippy rustc rustfmt pkg-config ];
  buildInputs = gfx;
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath gfx;
}
