{
  description = "jiv: a keyboard-driven image viewer and non-destructive editor, in the spirit of xv";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      each = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      # Opened at run time rather than linked, so the program has to be told where they are.
      libs = pkgs: with pkgs; lib.optionals stdenv.hostPlatform.isLinux [
        fontconfig libGL libxkbcommon wayland libx11 libxcursor libxi libxrandr
      ];
    in {
      packages = each (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "jiv";
          version = (nixpkgs.lib.importTOML ./Cargo.toml).package.version;
          src = self;
          cargoLock.lockFile = ./Cargo.lock;
          # CI runs the tests on every push; repeating them here only doubles the build for users.
          doCheck = false;
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postInstall = ''
            install -Dm644 jiv.desktop -t $out/share/applications
          '' + pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
            wrapProgram $out/bin/jiv --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath (libs pkgs)}
          '';
        };
      });
      devShells = each (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc clippy rustfmt ];
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (libs pkgs);
        };
      });
    };
}
