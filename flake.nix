{
  description = "JUI — Svelte-inspired fine-grained reactive Java GUI framework backed by GPUI";

  inputs = {
    nixpkgs.url = "nixpkgs";
  };

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      gpuiRuntimeLibs = with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
        fontconfig
        freetype
        libxcb
        xorg.libX11
        xorg.libXcursor
        xorg.libXi
        xorg.libXrandr
        openssl
        zlib
      ];
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [
          pkg-config
          cmake
          openjdk25
          tree-sitter
          nodejs
          gcc
        ];

        buildInputs = gpuiRuntimeLibs ++ (with pkgs; [
          libxkbcommon.dev
          fontconfig.dev
          freetype.dev
          wayland.dev
          libxcb.dev
          openssl.dev
          sqlite
          alsa-lib
        ]);

        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath gpuiRuntimeLibs;
        JAVA_HOME = "${pkgs.openjdk25}";
      };
    };
}
