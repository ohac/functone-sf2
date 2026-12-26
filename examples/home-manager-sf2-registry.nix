# Import this as a Home Manager module and pass `sf2Flake` plus `soundfontFile`
# through `extraSpecialArgs`. `soundfontFile` must be a single local `.sf2` file.
{ pkgs, sf2Flake, soundfontFile, ... }:
let
  system = pkgs.stdenv.hostPlatform.system;
  ride = sf2Flake.lib.${system}.mkSoundFontPlugin {
    inherit pkgs;
    soundfont = soundfontFile;
    drums = [ 51 ];
    # Explicit because SF2 default Modulators/full playback are not implemented.
    approximate = true;
  };
  registry = sf2Flake.lib.${system}.mkPluginRegistry {
    inherit pkgs;
    bundles = [ ride ];
  };
in {
  home.sessionVariables.FUNCTONE_PLUGIN_REGISTRY = toString registry;
}
