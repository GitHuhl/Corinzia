#!/usr/bin/env bash
# Remakes the README's screenshots in docs/screenshots: public-domain scores
# from the music21 corpus (downloaded once into $CACHE) and the demo
# project, each shown by the app headless with a private PipeWire session.
# Run inside `nix develop`, after `cargo build -p corinzia-app`.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
cache=${CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/corinzia-screenshots}
out=$here/docs/screenshots
mkdir -p "$cache" "$out"
if [ ! -f "$cache/movement1.mxl" ]; then
    pip download --no-deps --quiet music21==10.5.2 -d "$cache"
    for f in beethoven/opus18no1/movement1.mxl handel/rinaldo/Lascia_chio_pianga.mxl leadSheet/fosterBrownHair.mxl; do
        unzip -o -j -q "$cache"/music21-*.whl "music21/corpus/$f" -d "$cache"
    done
fi
# A loop at 100 a minute, for the stretch markers.
if [ ! -f "$cache/loop100.wav" ]; then
    python3 - "$cache/loop100.wav" <<'PY'
import math, random, struct, sys, wave
sr = 48000; x = [0.0] * (sr * 10); random.seed(1)
for k in range(17):
    at = int((0.1 + 0.6 * k) * sr)
    for i in range(3000):
        if at + i < len(x):
            x[at + i] += 0.8 * math.exp(-i / 600) * math.sin(2 * math.pi * (80 if k % 2 == 0 else 180) * i / sr) + 0.2 * math.exp(-i / 300) * (random.random() * 2 - 1)
w = wave.open(sys.argv[1], "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(sr)
w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, v)) * 32000)) for v in x)); w.close()
PY
fi
shots() {
    # Engraving shown in ink (voice colours off), as it prints.
    # Each starts with the floating windows closed (they are remembered).
    shot() { local name=$1; shift; "$here/scripts/screenshot.sh" "$out/$name.png" --do 'voice colours off' --do 'keypad off' --do 'navigator off' "$@" | tail -n 1; }
    shot orchestra
    shot quartet --demo 6
    shot quartet-panorama --demo 6 --view panorama
    shot quartet-part --demo 6 --part 1
    shot aria "$cache/Lascia_chio_pianga.mxl"
    shot leadsheet "$cache/fosterBrownHair.mxl"
    shot mix --demo 6 --keys 'ctrl+2'
    shot room --keys 'ctrl+4'
    shot choir --demo 2
    shot jazz --demo 5
    shot keypad --demo 3 --do 'voice colours on' --do 'keypad on' --do 'keypad hover'
    shot stretch --demo 5 --do 'tab mix' --do 'audio track Recorded' --do 'audio track Stretched' --do 'select bar 1' --do "audio add Recorded $cache/loop100.wav" --do 'select bar 1' --do "audio add Stretched $cache/loop100.wav" --do 'audio stretch Stretched'
    shot byzantine --demo 7 --keys 'home right right right right right right right right right right right right'
    shot help --keys 'f1'
    shot new-score --keys 'ctrl+n'
    shot preferences --keys 'ctrl+,'
}
export -f shots
export here out cache
CORINZIA_PW_SESSION=1 "$here/scripts/run_with_pipewire.sh" bash -c shots
