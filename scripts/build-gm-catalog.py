#!/usr/bin/env python3
"""Build deterministic GM Catalog v1 from already-built SF2 Plugin Bundles."""
import hashlib, json, math, pathlib, re, sys

NAMES = [
"Acoustic Grand Piano","Bright Acoustic Piano","Electric Grand Piano","Honky-tonk Piano","Electric Piano 1","Electric Piano 2","Harpsichord","Clavinet","Celesta","Glockenspiel","Music Box","Vibraphone","Marimba","Xylophone","Tubular Bells","Dulcimer","Drawbar Organ","Percussive Organ","Rock Organ","Church Organ","Reed Organ","Accordion","Harmonica","Tango Accordion","Acoustic Guitar (nylon)","Acoustic Guitar (steel)","Electric Guitar (jazz)","Electric Guitar (clean)","Electric Guitar (muted)","Overdriven Guitar","Distortion Guitar","Guitar harmonics","Acoustic Bass","Electric Bass (finger)","Electric Bass (pick)","Fretless Bass","Slap Bass 1","Slap Bass 2","Synth Bass 1","Synth Bass 2","Violin","Viola","Cello","Contrabass","Tremolo Strings","Pizzicato Strings","Orchestral Harp","Timpani","String Ensemble 1","String Ensemble 2","SynthStrings 1","SynthStrings 2","Choir Aahs","Voice Oohs","Synth Voice","Orchestra Hit","Trumpet","Trombone","Tuba","Muted Trumpet","French Horn","Brass Section","SynthBrass 1","SynthBrass 2","Soprano Sax","Alto Sax","Tenor Sax","Baritone Sax","Oboe","English Horn","Bassoon","Clarinet","Piccolo","Flute","Recorder","Pan Flute","Blown Bottle","Shakuhachi","Whistle","Ocarina","Lead 1 (square)","Lead 2 (sawtooth)","Lead 3 (calliope)","Lead 4 (chiff)","Lead 5 (charang)","Lead 6 (voice)","Lead 7 (fifths)","Lead 8 (bass + lead)","Pad 1 (new age)","Pad 2 (warm)","Pad 3 (polysynth)","Pad 4 (choir)","Pad 5 (bowed)","Pad 6 (metallic)","Pad 7 (halo)","Pad 8 (sweep)","FX 1 (rain)","FX 2 (soundtrack)","FX 3 (crystal)","FX 4 (atmosphere)","FX 5 (brightness)","FX 6 (goblins)","FX 7 (echoes)","FX 8 (sci-fi)","Sitar","Banjo","Shamisen","Koto","Kalimba","Bag pipe","Fiddle","Shanai","Tinkle Bell","Agogo","Steel Drums","Woodblock","Taiko Drum","Melodic Tom","Synth Drum","Reverse Cymbal","Guitar Fret Noise","Breath Noise","Seashore","Bird Tweet","Telephone Ring","Helicopter","Applause","Gunshot"]
DRUMS = ["Acoustic Bass Drum","Bass Drum 1","Side Stick","Acoustic Snare","Hand Clap","Electric Snare","Low Floor Tom","Closed Hi-Hat","High Floor Tom","Pedal Hi-Hat","Low Tom","Open Hi-Hat","Low-Mid Tom","Hi-Mid Tom","Crash Cymbal 1","High Tom","Ride Cymbal 1","Chinese Cymbal","Ride Bell","Tambourine","Splash Cymbal","Cowbell","Crash Cymbal 2","Vibraslap","Ride Cymbal 2","Hi Bongo","Low Bongo","Mute High Conga","Open High Conga","Low Conga","High Timbale","Low Timbale","High Agogo","Low Agogo","Cabasa","Maracas","Short Whistle","Long Whistle","Short Guiro","Long Guiro","Claves","High Wood Block","Low Wood Block","Mute Cuica","Open Cuica","Mute Triangle","Open Triangle"]
def read(p): return pathlib.Path(p).read_bytes()
def sha(b): return hashlib.sha256(b).hexdigest()
def main():
    if len(sys.argv) < 5: raise SystemExit("usage: build-gm-catalog.py OUT PORTABLE SOURCE_SHA BUNDLE_DIR...")
    output, portable_output, source_hash, *bundles = sys.argv[1:]
    if not re.fullmatch(r"[0-9a-f]{64}", source_hash): raise ValueError("invalid source SoundFont hash")
    entries=[]
    for bundle_arg in bundles:
        bundle=pathlib.Path(bundle_arg)
        if bundle.is_symlink() or not bundle.is_dir(): raise ValueError(f"Bundle is not a real directory: {bundle}")
        for child in bundle.iterdir():
            if child.is_symlink(): raise ValueError(f"Bundle symlink rejected: {child}")
        manifest_bytes=read(bundle/"plugin.json"); manifest=json.loads(manifest_bytes)
        module_name=manifest.get("module")
        if module_name != "module.wasm": raise ValueError("Plugin Module path must be module.wasm")
        module_bytes=read(bundle/module_name); provenance_bytes=read(bundle/"provenance.json")
        if len(module_bytes)>32*1024*1024: raise ValueError("Plugin Module exceeds Host v1 size limit")
        plan_path=bundle.parent/"selection-plan.json"
        plan=json.loads(read(plan_path)); provenance=json.loads(provenance_bytes)
        if sha(module_bytes)!=manifest["sha256"] or sha(module_bytes)!=provenance["module_sha256"]: raise ValueError("Module Hash mismatch")
        if sha(manifest_bytes)!=provenance["manifest_sha256"]: raise ValueError("Manifest Hash mismatch")
        kind=provenance["selection_kind"]
        if kind not in ("melodic_program","percussion_note"): raise ValueError("unsupported selection kind")
        drum=provenance.get("selected_percussion_note")
        number=drum if kind=="percussion_note" else provenance["selection_program"]
        ranges=plan.get("zone_ranges",[])
        max_48k_frames=max((math.ceil(x["effective_frames"]*48000/x["sample_rate"]) for x in ranges),default=0)
        key_ranges=sorted({tuple(x["key_range"]) for x in ranges}) or [tuple(plan["selected_key_range"])]
        velocity_ranges=sorted({tuple(x["velocity_range"]) for x in ranges}) or [tuple(plan["selected_velocity_range"])]
        module_hash=sha(module_bytes); manifest_hash=sha(manifest_bytes); provenance_hash=sha(provenance_bytes)
        bundle_path=str(bundle.resolve()); prov_path=str((bundle/"provenance.json").resolve())
        gm_name = (NAMES[number] if kind=="melodic_program" else (DRUMS[number-35] if 35 <= number <= 81 else f"GM Percussion Note {number}"))
        common={"kind":kind,"gm_bank":128 if kind=="percussion_note" else 0,"program_number":None if kind=="percussion_note" else number,"program_number_1_based":None if kind=="percussion_note" else number+1,"percussion_note":number if kind=="percussion_note" else None,"display_name":gm_name,"soundfont_preset_name":provenance["selection_name"],"soundfont_bank":provenance["selection_bank"],"soundfont_program":provenance["selection_program"],"plugin_id":manifest["plugin_id"],"plugin_version":manifest["plugin_version"],"module_sha256":module_hash,"manifest_sha256":manifest_hash,"key_ranges":[list(x) for x in key_ranges],"velocity_ranges":[list(x) for x in velocity_ranges],"zone_count":plan["zone_count"],"maximum_simultaneous_layers":plan["max_simultaneous_layers"],"module_bytes":len(module_bytes),"maximum_sample_frames_at_48khz":max_48k_frames,"playback_engine_version":provenance["playback_engine_version"],"approximations":sorted(provenance["ignored_features"]),"unsupported_features":[f"generator:{x}" for x in plan.get("unsupported_generators",[])],"loop_modes":sorted(set(x["loop_mode"] for x in ranges)),"envelope_supported":all(x["envelope_enabled"] for x in ranges),"stereo_downmixed":plan.get("stereo_pair_count",0)>0,"plugin_source_usable":manifest.get("kind")=="source" and manifest.get("abi_version")==1,"required_host_features":["plugin-wasmtime","plugin_source","mono_source"],"build_identity_sha256":provenance["plugin_build_identity_sha256"],"provenance_sha256":provenance_hash}
        dep={**common,"bundle_ref":"nix-store:"+bundle_path,"provenance_ref":"nix-store:"+prov_path}
        port={**common,"bundle_ref":"content:sha256:"+sha(manifest_bytes+b"\0"+module_bytes),"provenance_ref":"content:sha256:"+provenance_hash}
        entries.append((dep,port))
    entries.sort(key=lambda pair:(0 if pair[0]["kind"]=="melodic_program" else 1,pair[0]["gm_bank"],pair[0]["program_number"] if pair[0]["program_number"] is not None else pair[0]["percussion_note"]))
    if len(entries)>256: raise ValueError("Registry/Catalog entry limit exceeded")
    assignments=set(); identities=set()
    for dep, _ in entries:
        assignment=(dep["kind"],dep["gm_bank"],dep["program_number"] if dep["kind"]=="melodic_program" else dep["percussion_note"])
        identity=(dep["plugin_id"],dep["plugin_version"])
        if assignment in assignments: raise ValueError("duplicate GM assignment")
        if identity in identities: raise ValueError("duplicate Plugin ID/Version identity")
        assignments.add(assignment); identities.add(identity)
    base={"catalog_schema_version":1,"source_soundfont_sha256":source_hash,"extraction_profile_version":1,"compiler_version":"0.1.0","entries":[],"skipped_selections":[]}
    for path,kind in ((output,"deployment"),(portable_output,"portable")):
        doc={**base,"catalog_kind":kind,"entries":[pair[0 if kind=="deployment" else 1] for pair in entries]}
        rendered=json.dumps(doc,sort_keys=True,indent=2,ensure_ascii=False)+"\n"
        if len(rendered.encode("utf-8"))>1024*1024: raise ValueError("GM Catalog exceeds 1 MiB limit")
        pathlib.Path(path).write_text(rendered,encoding="utf-8")
if __name__=="__main__":
    try: main()
    except Exception as e: print(f"GM Catalog build failed: {e}",file=sys.stderr); raise SystemExit(2)
