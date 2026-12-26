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
            mkdir -p "$compiler_data/guest/src" "$compiler_data/vendor/functone-plugin-api/src" "$compiler_data/vendor/functone-plugin-sdk/src"
            install -m 0444 ${self}/guest/Cargo.toml "$compiler_data/guest/Cargo.toml"
            install -m 0444 ${self}/guest/Cargo.lock "$compiler_data/guest/Cargo.lock"
            install -m 0444 ${self}/guest/src/lib.rs "$compiler_data/guest/src/lib.rs"
            install -m 0444 ${self}/guest/src/embedded.rs "$compiler_data/guest/src/embedded.rs"
            install -m 0444 ${self}/vendor/functone-plugin-api/Cargo.toml "$compiler_data/vendor/functone-plugin-api/Cargo.toml"
            install -m 0444 ${self}/vendor/functone-plugin-api/src/lib.rs "$compiler_data/vendor/functone-plugin-api/src/lib.rs"
            install -m 0444 ${self}/vendor/functone-plugin-sdk/Cargo.toml "$compiler_data/vendor/functone-plugin-sdk/Cargo.toml"
            install -m 0444 ${self}/vendor/functone-plugin-sdk/src/lib.rs "$compiler_data/vendor/functone-plugin-sdk/src/lib.rs"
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
      pluginBuilderFor = system: args:
        let pkgs = pkgsFor.${system};
        in import ./nix/mk-soundfont-plugin.nix (args // {
          inherit pkgs;
          sf2Compiler = packageFor system;
        });
      registryBuilderFor = system: args:
        let pkgs = pkgsFor.${system};
        in import ./nix/mk-plugin-registry.nix (args // { inherit pkgs; });
      syntheticSoundFontFor = system: variant: multizone:
        let pkgs = pkgsFor.${system};
        in pkgs.runCommand "sf3-synthetic-drum.sf2" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./scripts/generate-synthetic-sf2.py} "$out" ${if variant then "--variant" else ""} ${if multizone then "--multizone" else ""}
        '';
      reproducibilityCheckFor = system:
        let
          pkgs = pkgsFor.${system};
          soundfont = syntheticSoundFontFor system false false;
          changedSoundfont = syntheticSoundFontFor system true false;
          multiZoneSoundfont = syntheticSoundFontFor system false true;
          first = pluginBuilderFor system {
            inherit soundfont;
            drums = [ 51 51 ];
            approximate = true;
            name = "sf3-fixture-plugin-first";
          };
          second = pluginBuilderFor system {
            inherit soundfont;
            drums = [ 51 ];
            approximate = true;
            name = "sf3-fixture-plugin-second";
          };
          changedNote = pluginBuilderFor system {
            inherit soundfont;
            drums = [ 52 ];
            approximate = true;
            name = "sf3-fixture-plugin-note-52";
          };
          changedPcm = pluginBuilderFor system {
            soundfont = changedSoundfont;
            drums = [ 51 ];
            approximate = true;
            name = "sf3-fixture-plugin-pcm-change";
          };
          changedSetting = pluginBuilderFor system {
            inherit soundfont;
            drums = [ 51 ];
            approximate = true;
            ignoreLoop = true;
            name = "sf3-fixture-plugin-setting-change";
          };
          multiZone = pluginBuilderFor system {
            soundfont = multiZoneSoundfont;
            drums = [ 51 ];
            approximate = true;
            allZones = true;
            name = "sf4-fixture-multizone";
          };
          registry = registryBuilderFor system {
            bundles = [ first ];
            name = "sf3-fixture-registry.json";
          };
          multiZoneRegistry = registryBuilderFor system {
            bundles = [ multiZone ];
            name = "sf4-fixture-registry.json";
          };
        in {
          inherit first second changedNote changedPcm changedSetting multiZone registry multiZoneRegistry;
          reproducibility = pkgs.runCommand "sf3-plugin-reproducibility" { nativeBuildInputs = [ pkgs.coreutils pkgs.python3 ]; } ''
            for file in plugin.json module.wasm provenance.json; do
              cmp --silent "${first}/bundle/$file" "${second}/bundle/$file"
              sha256sum "${first}/bundle/$file" >> "$out"
            done
            python3 -c 'import hashlib,json,sys; basep=sys.argv[1]; base=json.load(open(basep)); baseh=hashlib.sha256(open(basep,"rb").read()).hexdigest(); others=[(p,json.load(open(p))) for p in sys.argv[2:]]; assert all(x["plugin_id"] != base["plugin_id"] and hashlib.sha256(open(p,"rb").read()).hexdigest() != baseh for p,x in others); assert json.load(open(sys.argv[3]))["sha256"] != base["sha256"]' \
              "${first}/bundle/plugin.json" "${changedNote}/bundle/plugin.json" "${changedPcm}/bundle/plugin.json" "${changedSetting}/bundle/plugin.json"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["registry_version"] == 1 and len(d["plugins"]) == 1 and d["plugins"][0]["bundle"] == sys.argv[2]' \
              ${registry} "${first}/bundle"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["all_zones"] is True and d["zone_count"] == 3 and d["embedded_unique_samples"] == 1 and d["max_simultaneous_layers"] == 2 and d["embedded_pcm_bytes"] == 32' \
              "${multiZone}/selection-plan.json"
          '';
        };
    in {
      lib = forSystems (system: {
        mkSoundFontPlugin = pluginBuilderFor system;
        mkPluginRegistry = registryBuilderFor system;
      });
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
      checks = forSystems (system:
        let
          test = reproducibilityCheckFor system;
          pkgs = pkgsFor.${system};
        in {
          plugin-builder = test.first;
          plugin-builder-reproducibility = test.reproducibility;
          plugin-registry-builder = test.registry;
          multizone-plugin-builder = test.multiZone;
          multizone-registry-builder = test.multiZoneRegistry;
          registry-builder-tests = pkgs.runCommand "sf3-registry-builder-tests" {
            nativeBuildInputs = [ pkgs.python3 ];
          } ''
            SF3_REGISTRY_BUILDER_SCRIPT=${./scripts/build-plugin-registry.py} \
              python3 ${./scripts/test-registry-builder.py}
            touch "$out"
          '';
        });
    };
}
