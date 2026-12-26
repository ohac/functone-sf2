{ pkgs
, sf2Compiler
, soundfont
, programs ? [ ]
, drums ? [ ]
, melodicBank ? 0
, drumBank ? 128
, drumPreset ? 0
, approximate ? false
, ignoreLoop ? false
, selectionIndex ? null
, zoneIndex ? null
, allZones ? false
, downmixStereo ? false
, name ? null
}:

let
  lib = pkgs.lib;
  normalize = label: values:
    let
      valid = builtins.all (n: builtins.isInt n && n >= 0 && n <= 127) values;
    in if !valid then throw "mkSoundFontPlugin: ${label} must contain only integers in 0..=127"
       else builtins.sort builtins.lessThan (lib.unique values);
  normalizedPrograms = normalize "programs" programs;
  normalizedDrums = normalize "drums" drums;
  selection =
    (lib.optional (normalizedPrograms != [ ]) "--programs ${lib.concatStringsSep "," (map toString normalizedPrograms)}")
    ++ (lib.optional (normalizedDrums != [ ]) "--drums ${lib.concatStringsSep "," (map toString normalizedDrums)}")
    ++ [ "--melodic-bank ${toString melodicBank}" "--drum-bank ${toString drumBank}" "--drum-preset ${toString drumPreset}" ];
  selectionFlags = lib.concatStringsSep " " selection;
  indexFlags = lib.concatStringsSep " " (
    (lib.optional (selectionIndex != null) "--selection-index ${toString selectionIndex}")
    ++ (lib.optional (zoneIndex != null) "--zone-index ${toString zoneIndex}")
    ++ (lib.optional allZones "--all-zones")
    ++ (lib.optional downmixStereo "--downmix-stereo")
  );
  approximationFlags = lib.concatStringsSep " " (
    (lib.optional approximate "--approximate")
    ++ (lib.optional ignoreLoop "--ignore-loop")
  );
  # A Nix path literal is copied into the Store at evaluation; a derivation or
  # Store string remains a normal derivation dependency and is not read here.
  inputFile = if builtins.isPath soundfont
    then builtins.path { path = soundfont; name = "source.sf2"; }
    else toString soundfont;
  outputName = if name != null then lib.strings.sanitizeDerivationName name
    else "sf2-plugin-${if normalizedDrums != [ ] then "drums" else "programs"}-${builtins.substring 0 12 (builtins.hashString "sha256" (builtins.toJSON [ normalizedPrograms normalizedDrums melodicBank drumBank drumPreset selectionIndex zoneIndex allZones downmixStereo approximate ignoreLoop ]))}";
in
if normalizedPrograms == [ ] && normalizedDrums == [ ] then
  throw "mkSoundFontPlugin: select at least one item with programs or drums"
else if ignoreLoop && !approximate then
  throw "mkSoundFontPlugin: ignoreLoop requires approximate = true"
else if !builtins.isInt melodicBank || melodicBank < 0 || melodicBank > 16383
     || !builtins.isInt drumBank || drumBank < 0 || drumBank > 16383
     || !builtins.isInt drumPreset || drumPreset < 0 || drumPreset > 127 then
  throw "mkSoundFontPlugin: bank and preset values are outside the supported MIDI/SF2 range"
else if selectionIndex != null && (!builtins.isInt selectionIndex || selectionIndex < 0)
     || zoneIndex != null && (!builtins.isInt zoneIndex || zoneIndex < 0)
     || allZones && zoneIndex != null then
  throw "mkSoundFontPlugin: selectionIndex/zoneIndex must be non-negative integers and allZones conflicts with zoneIndex"
else
  pkgs.runCommand outputName {
    nativeBuildInputs = [ pkgs.python3 ];
  } ''
    set -euo pipefail
    export HOME="$TMPDIR/home"
    export CARGO_HOME="$TMPDIR/cargo-home"
    export RUSTUP_HOME="$TMPDIR/rustup-home"
    export TMPDIR="$NIX_BUILD_TOP/tmp"
    export LC_ALL=C.UTF-8
    export LANG=C.UTF-8
    export TZ=UTC
    export SOURCE_DATE_EPOCH=1
    umask 022
    mkdir -p "$HOME" "$CARGO_HOME" "$RUSTUP_HOME" "$TMPDIR"

    compiler=${lib.escapeShellArg "${sf2Compiler}/bin/functone-sf2"}
    registry_tool=${lib.escapeShellArg "${../scripts/build-plugin-registry.py}"}
    source=${lib.escapeShellArg "${inputFile}"}
    work="$TMPDIR/sf2-build"
    mkdir -p "$work"

    "$compiler" inspect "$source" --json > "$work/source-inspect.json"
    "$compiler" extract "$source" ${selectionFlags} --output "$work/ir"
    "$compiler" compile "$work/ir" ${indexFlags} --plan --json > "$work/plan.json"
    "$compiler" compile "$work/ir" ${indexFlags} ${approximationFlags} --output "$work/bundle" --json > "$work/compile.json"
    python3 "$registry_tool" validate-bundle "$work/bundle"

    mkdir -p "$out"
    mv "$work/bundle" "$out/bundle"
    install -m 0444 "$work/plan.json" "$out/selection-plan.json"
  ''
