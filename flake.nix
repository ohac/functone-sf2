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
      gmSetBuilderFor = system: args:
        let pkgs = pkgsFor.${system};
        in import ./nix/mk-soundfont-gm-set.nix (args // {
          inherit pkgs;
          sf2Compiler = packageFor system;
          mkSoundFontPlugin = pluginBuilderFor system;
          mkPluginRegistry = registryBuilderFor system;
        });
      syntheticSoundFontFor = system: variant: multizone: stereo:
        let pkgs = pkgsFor.${system};
        in pkgs.runCommand "sf3-synthetic-drum.sf2" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./scripts/generate-synthetic-sf2.py} "$out" ${if variant then "--variant" else ""} ${if multizone then "--multizone" else ""} ${if stereo then "--stereo" else ""}
        '';
      reproducibilityCheckFor = system:
        let
          pkgs = pkgsFor.${system};
          soundfont = syntheticSoundFontFor system false false false;
          changedSoundfont = syntheticSoundFontFor system true false false;
          multiZoneSoundfont = syntheticSoundFontFor system false true false;
          stereoSoundfont = syntheticSoundFontFor system false true true;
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
          changedDownmixSetting = pluginBuilderFor system {
            inherit soundfont;
            drums = [ 51 ];
            approximate = true;
            downmixStereo = true;
            name = "sf4-fixture-downmix-option-change";
          };
          multiZone = pluginBuilderFor system {
            soundfont = multiZoneSoundfont;
            drums = [ 51 ];
            approximate = true;
            allZones = true;
            name = "sf4-fixture-multizone";
          };
          stereoDownmix = pluginBuilderFor system {
            soundfont = stereoSoundfont;
            drums = [ 51 ];
            approximate = true;
            allZones = true;
            downmixStereo = true;
            name = "sf4-fixture-stereo-downmix";
          };
          registry = registryBuilderFor system {
            bundles = [ first ];
            name = "sf3-fixture-registry.json";
          };
          multiZoneRegistry = registryBuilderFor system {
            bundles = [ multiZone ];
            name = "sf4-fixture-registry.json";
          };
          stereoRegistry = registryBuilderFor system {
            bundles = [ stereoDownmix ];
            name = "sf4-stereo-registry.json";
          };
          gmSoundFont = syntheticSoundFontFor system false true true;
          gmSet = gmSetBuilderFor system {
            soundfont = gmSoundFont;
            programs = [ 26 0 26 ];
            drums = [ 52 51 52 ];
            approximate = true;
            allZones = true;
            downmixStereo = true;
            name = "sf5-synthetic-gm-set";
          };
          gmSetAlt = gmSetBuilderFor system {
            soundfont = gmSoundFont;
            programs = [ 0 26 ];
            drums = [ 51 52 ];
            approximate = true;
            allZones = true;
            downmixStereo = true;
            name = "sf5-synthetic-gm-set-different-store-names";
          };
          gmSetCompareCommands = pkgs.lib.concatMapStringsSep "\n" (pair: ''
            for file in plugin.json module.wasm provenance.json; do
              cmp --silent "${pair.fst}/bundle/$file" "${pair.snd}/bundle/$file"
            done
          '') (pkgs.lib.zipLists gmSet.plugins gmSetAlt.plugins);
          unsupportedSelection = pkgs.runCommand "sf5-unsupported-selection-fails" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            if ${packageFor system}/bin/functone-sf2 extract ${gmSoundFont} --programs 27 --output "$TMPDIR/unsupported-ir" > "$TMPDIR/out.log" 2>&1; then
              echo 'Unsupported Program was accepted' >&2; exit 1
            fi
            touch "$out"
          '';
          mixedSoundFontCatalog = pkgs.runCommand "sf5-mixed-soundfont-rejected" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            if python3 ${./scripts/build-gm-catalog.py} "$TMPDIR/deployment.json" "$TMPDIR/portable.json" "$(sha256sum ${gmSoundFont} | cut -d' ' -f1)" 1 percussion_note 51 128 0 "${changedPcm}/bundle" > "$TMPDIR/out.log" 2>&1; then
              echo 'Bundle built from another SoundFont was accepted into the Catalog' >&2
              exit 1
            fi
            grep -q 'Source SoundFont SHA-256 differs' "$TMPDIR/out.log"
            touch "$out"
          '';
        in {
          inherit first second changedNote changedPcm changedSetting changedDownmixSetting multiZone registry multiZoneRegistry stereoDownmix stereoRegistry gmSet gmSetAlt gmSetCompareCommands unsupportedSelection mixedSoundFontCatalog;
          reproducibility = pkgs.runCommand "sf3-plugin-reproducibility" { nativeBuildInputs = [ pkgs.coreutils pkgs.python3 ]; } ''
            for file in plugin.json module.wasm provenance.json; do
              cmp --silent "${first}/bundle/$file" "${second}/bundle/$file"
              sha256sum "${first}/bundle/$file" >> "$out"
            done
            python3 -c 'import hashlib,json,sys; basep=sys.argv[1]; base=json.load(open(basep)); baseh=hashlib.sha256(open(basep,"rb").read()).hexdigest(); others=[(p,json.load(open(p))) for p in sys.argv[2:]]; assert all(x["plugin_id"] != base["plugin_id"] and hashlib.sha256(open(p,"rb").read()).hexdigest() != baseh for p,x in others)' \
              "${first}/bundle/plugin.json" "${changedNote}/bundle/plugin.json" "${changedPcm}/bundle/plugin.json" "${changedSetting}/bundle/plugin.json" "${changedDownmixSetting}/bundle/plugin.json"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["registry_version"] == 1 and len(d["plugins"]) == 1 and d["plugins"][0]["bundle"] == sys.argv[2]' \
              ${registry} "${first}/bundle"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["all_zones"] is True and d["zone_count"] == 3 and d["embedded_unique_samples"] == 1 and d["max_simultaneous_layers"] == 2 and d["embedded_pcm_bytes"] == 32' \
              "${multiZone}/selection-plan.json"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["all_zones"] is True and d["zone_count"] == 2 and d["available_zone_count"] == 3 and d["stereo_pair_count"] == 1 and d["mono_sample_count"] == 1 and d["unique_pcm_sample_count"] == 3 and d["logical_layer_count"] == 2 and d["max_simultaneous_layers"] == 2 and d["embedded_unique_samples"] == 2 and d["embedded_pcm_bytes"] == 96 and d["downmix_method"] == "q4_28_left_plus_right_divided_by_two_ties_even"' \
              "${stereoDownmix}/selection-plan.json"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["registry_version"] == 1 and d["plugins"][0]["bundle"] == sys.argv[2]' \
              "${stereoRegistry}" "${stereoDownmix}/bundle"
            ${packageFor system}/bin/functone-sf2 extract "${stereoSoundfont}" --drums 51 --output "$TMPDIR/stereo-no-downmix-ir"
            if ${packageFor system}/bin/functone-sf2 compile "$TMPDIR/stereo-no-downmix-ir" --all-zones --approximate --plan --json > /dev/null 2>&1; then
              echo 'Stereo plan unexpectedly succeeded without --downmix-stereo' >&2
              exit 1
            fi
          '';
        };
    in {
      lib = forSystems (system: {
        mkSoundFontPlugin = pluginBuilderFor system;
        mkPluginRegistry = registryBuilderFor system;
        mkSoundFontGMSet = gmSetBuilderFor system;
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
          stereo-downmix-plugin-builder = test.stereoDownmix;
          stereo-downmix-registry-builder = test.stereoRegistry;
          gm-set-builder = pkgs.runCommand "sf5-gm-plugin-builds" { buildInputs = test.gmSet.plugins; } '' touch "$out" '';
          gm-set-registry = test.gmSet.registry;
          gm-set-catalog = pkgs.runCommand "sf5-catalog-validation" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            ${packageFor system}/bin/functone-sf2 catalog verify ${test.gmSet.catalog} --json > "$TMPDIR/deployment-status.json"
            ${packageFor system}/bin/functone-sf2 catalog verify ${test.gmSet.portableCatalog} --json > "$TMPDIR/portable-status.json"
            cp ${test.gmSet.catalog} "$out"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); e=d["entries"]; assert d["catalog_schema_version"] == 1 and len(e) == 4 and [x["kind"] for x in e] == ["melodic_program", "melodic_program", "percussion_note", "percussion_note"] and [x["program_number"] for x in e[:2]] == [0,26] and [x["percussion_note"] for x in e[2:]] == [51,52] and all(x["zone_count"] >= 2 and x["maximum_simultaneous_layers"] == 2 and x["stereo_downmixed"] for x in e) and any("continuous_loop" in x["loop_modes"] for x in e)' "$out"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["valid"] and d["schema_validated"] and d["catalog_integrity_validated"] and d["bundle_hashes_verified"] and d["manifest_provenance_verified"] and not d["host_execution_verified"]' "$TMPDIR/deployment-status.json"
            python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["valid"] and d["schema_validated"] and d["catalog_integrity_validated"] and not d["bundle_hashes_verified"] and not d["manifest_provenance_verified"] and not d["host_execution_verified"]' "$TMPDIR/portable-status.json"
          '';
          gm-template = pkgs.runCommand "sf5-playable-project-template" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            ${packageFor system}/bin/functone-sf2 project template --catalog ${test.gmSet.catalog} --program 26 --output "$TMPDIR/template.json"
            python3 -c 'import json,sys; p=json.load(open(sys.argv[1])); c=json.load(open(sys.argv[2])); e=next(x for x in c["entries"] if x["program_number"]==26); n=p["sequences"]["plugin_notes"]["notes"][0]; key=int(n["pitch"]["value"]); velocity=round(n["amplitude"]*127); plan=json.load(open(e["bundle_ref"].removeprefix("nix-store:").rsplit("/bundle",1)[0]+"/selection-plan.json")); assert any(z["key_range"][0]<=key<=z["key_range"][1] and z["velocity_range"][0]<=velocity<=z["velocity_range"][1] for z in plan["zone_ranges"]); assert p["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]["module_sha256"]["value"]==e["module_sha256"]; assert n["duration"]==n["gate"]' "$TMPDIR/template.json" ${test.gmSet.catalog}
            cp "$TMPDIR/template.json" "$out"
          '';
          gm-set-reproducibility = pkgs.runCommand "sf5-gm-set-reproducibility" { nativeBuildInputs = [ pkgs.coreutils ]; } ''
            cmp --silent ${test.gmSet.portableCatalog} ${test.gmSetAlt.portableCatalog}
            ${test.gmSetCompareCommands}
            touch "$out"
          '';
          gm-set-unsupported-selection = test.unsupportedSelection;
          gm-catalog-names = pkgs.runCommand "sf5-gm-catalog-name-tests" {
            nativeBuildInputs = [ pkgs.python3 ];
            SF2_GM_CATALOG_SCRIPT = ./scripts/build-gm-catalog.py;
          } ''
            python3 ${./tests/test_gm_catalog.py}
            touch "$out"
          '';
          gm-catalog-mixed-source-rejected = test.mixedSoundFontCatalog;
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
