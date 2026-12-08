{
  lib,
  rustPlatform,
  pkg-config,
  librsvg,
  wayland,
  libxkbcommon,
  vulkan-loader,
  fontconfig,
  freetype,
  libx11,
  libxcb,
  libxcb-util,
}:

let
  root = ../..;
  runtimeLibs = [
    wayland
    libxkbcommon
    vulkan-loader
    fontconfig
    freetype
    libx11
    libxcb
    libxcb-util
  ];
in
rustPlatform.buildRustPackage {
  pname = "orgarium";
  version = (lib.importTOML (root + "/Cargo.toml")).workspace.package.version;

  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (root + "/Cargo.toml")
      (root + "/Cargo.lock")
      (root + "/LICENSE")
      (root + "/crates")
      (root + "/assets/logo")
      (root + "/packaging/icons.sh")
      (root + "/packaging/linux")
    ];
  };
  cargoLock.lockFile = root + "/Cargo.lock";
  cargoBuildFlags = [
    "-p"
    "app"
    "--bin"
    "orgarium"
  ];
  # Tests need a display; check.yml runs them.
  doCheck = false;

  nativeBuildInputs = [
    pkg-config
    librsvg
  ];
  buildInputs = runtimeLibs;

  postInstall = ''
    install -Dm644 packaging/linux/orgarium.desktop -t $out/share/applications
    install -Dm644 packaging/linux/orgarium-mime.xml $out/share/mime/packages/orgarium.xml
    sh packaging/icons.sh hicolor $out/share
  '';

  # An rpath, not an LD_LIBRARY_PATH wrapper that programs the app starts would inherit.
  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath runtimeLibs} $out/bin/orgarium
  '';

  passthru = { inherit runtimeLibs; };

  meta = {
    description = "An editor for Org notes";
    homepage = "https://github.com/andyp1xe1/orgarium";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
    mainProgram = "orgarium";
  };
}
