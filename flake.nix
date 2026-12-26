{
  description = "SoundFont 2 analysis and instrument extraction for Functone";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };
  outputs = { self, nixpkgs, rust-overlay }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forSystems = nixpkgs.lib.genAttrs systems;
      pkgsFor = forSystems (system: import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; });
      rustFor = pkgs: pkgs.rust-bin.stable."1.85.1".default.override {
        extensions = [ "rustfmt" "clippy" ];
        targets = [ "wasm32-unknown-unknown" ];
      };
      packageFor = system:
        let
          pkgs = pkgsFor.${system};
          rust = rustFor pkgs;
          rustPlatform = pkgs.makeRustPlatform { cargo = rust; rustc = rust; };
        in rustPlatform.buildRustPackage {
          pname = "functone-sf2";
          version = "0.1.0";
          src = self;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildType = "release";
          cargoTestType = "release";
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postInstall = ''
            compiler_data="$out/share/functone-sf2/compiler"
            mkdir -p "$compiler_data/vendor"
            cp -r ${self}/guest "$compiler_data/guest"
            cp -r ${self}/vendor/functone-plugin-api "$compiler_data/vendor/functone-plugin-api"
            cp -r ${self}/vendor/functone-plugin-sdk "$compiler_data/vendor/functone-plugin-sdk"
            rm -rf "$compiler_data/guest/target"
            wrapProgram "$out/bin/functone-sf2" \
              --prefix PATH : ${pkgs.lib.makeBinPath [ rust ]}
          '';
          meta = {
            description = "SoundFont 2 analysis and instrument extraction for Functone";
            homepage = "https://github.com/ohac/functone-sf2";
            license = pkgs.lib.licenses.mit;
            mainProgram = "functone-sf2";
          };
        };
    in {
      packages = forSystems (system: {
        default = packageFor system;
        functone-sf2 = packageFor system;
      });
      devShells = forSystems (system:
        let pkgs = pkgsFor.${system}; in {
          default = pkgs.mkShell {
            packages = [ (rustFor pkgs) pkgs.pkg-config ];
            RUST_BACKTRACE = "1";
          };
        });
      apps = forSystems (system: {
        default = { type = "app"; program = "${packageFor system}/bin/functone-sf2"; };
      });
    };
}
