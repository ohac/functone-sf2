{ pkgs
, bundles
, name ? "functone-plugin-registry-v1.json"
}:
let
  script = ../scripts/build-plugin-registry.py;
  bundlePaths = map (bundle: "${bundle}/bundle") bundles;
in pkgs.runCommand name {
  nativeBuildInputs = [ pkgs.python3 ];
  passthru.bundlePaths = bundlePaths;
} ''
  set -euo pipefail
  export LC_ALL=C.UTF-8
  export LANG=C.UTF-8
  export TZ=UTC
  python3 ${script} build "$out" ${pkgs.lib.escapeShellArgs bundlePaths}
''
