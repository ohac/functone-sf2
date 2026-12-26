{ pkgs, sf2Compiler, mkSoundFontPlugin, mkPluginRegistry
, soundfont, programs ? [ ], drums ? [ ], melodicBank ? 0, drumBank ? 128, drumPreset ? 0
, approximate ? false, ignoreLoop ? false, allZones ? false, downmixStereo ? false
, name ? "functone-sf2-gm-set"
}:
let
  normalize = label: values:
    if !(builtins.all (n: builtins.isInt n && n >= 0 && n <= 127) values)
    then throw "mkSoundFontGMSet: ${label} must contain integers in 0..=127"
    else builtins.sort builtins.lessThan (pkgs.lib.unique values);
  ps = normalize "programs" programs;
  ds = normalize "drums" drums;
  selections = map (n: { kind = "melodic"; number = n; }) ps ++ map (n: { kind = "drum"; number = n; }) ds;
  key = x: "${x.kind}-${toString x.number}";
  plugins = map (x: mkSoundFontPlugin ({
    inherit soundfont approximate ignoreLoop allZones downmixStereo;
    name = "${name}-${key x}";
  } // (if x.kind == "melodic" then { programs = [ x.number ]; melodicBank = melodicBank; }
       else { drums = [ x.number ]; drumBank = drumBank; drumPreset = drumPreset; }))) selections;
  catalogArgs = builtins.concatLists (builtins.genList (index:
    let
      selection = builtins.elemAt selections index;
      bundle = builtins.elemAt plugins index;
      selectionKind = if selection.kind == "melodic" then "melodic_program" else "percussion_note";
      sourceBank = if selection.kind == "melodic" then melodicBank else drumBank;
      sourceProgram = if selection.kind == "melodic" then selection.number else drumPreset;
    in [ selectionKind (toString selection.number) (toString sourceBank) (toString sourceProgram) "${bundle}/bundle"
    ]) (builtins.length selections));
  registry = mkPluginRegistry { bundles = plugins; name = "${name}-registry-v1.json"; };
  inputFile = if builtins.isPath soundfont then builtins.path { path = soundfont; name = "source.sf2"; } else toString soundfont;
  catalogs = pkgs.runCommand "${name}-catalog-v1" { nativeBuildInputs = [ pkgs.python3 ]; } ''
    set -euo pipefail
    export LC_ALL=C.UTF-8 LANG=C.UTF-8 TZ=UTC
    mkdir -p "$out"
    python3 ${../scripts/build-gm-catalog.py} "$out/deployment.json" "$out/portable.json" "$(sha256sum ${pkgs.lib.escapeShellArg inputFile} | cut -d' ' -f1)" ${toString (builtins.length selections)} ${pkgs.lib.escapeShellArgs catalogArgs}
  '';
  catalog = "${catalogs}/deployment.json";
  portableCatalog = "${catalogs}/portable.json";
in
if ps == [ ] && ds == [ ] then throw "mkSoundFontGMSet: select at least one Program or Drum Note"
else if builtins.length selections > 256 then throw "mkSoundFontGMSet: maximum 256 Catalog entries"
else {
  inherit plugins registry catalog portableCatalog;
  bundles = plugins;
  report = pkgs.writeText "${name}-selection-report.json" (builtins.toJSON { selections = map (x: { inherit (x) kind number; }) selections; skipped = [ ]; });
  passthru = { inherit ps ds; };
}
