#!/usr/bin/env bash
# Essai réel de l'interface du scanner contre test-target (Windows, Git Bash).
#
# test-target est piloté par son entrée standard (commandes envoyées avec des `sleep`) et
# crust-gui par un script Rune joué en temps réel (`--script … --realtime`), sans fenêtre :
# attacher, scan i32 exact 100, (test-target perd 7 PV), scan suivant « A diminué », garder
# l'adresse affichée par `p`, remettre 100, geler, renommer, (test-target perd 7 PV), puis `p`
# doit afficher 100. Capture finale : target/essai-reel/final.png.
#
#   cargo build -p crust-gui -p test-target && bash scripts/essai-reel-gui.sh
set -u
cd "$(dirname "$0")/.."
DIR=target/essai-reel
mkdir -p "$DIR"
OUT="$DIR/test-target.txt"
# Horloge de test-target (s) ≈ horloge du script Rune + 1,5 s.
( sleep 14; echo 1; sleep 14; echo 1; sleep 3; echo p; sleep 10; echo q ) \
    | ./target/debug/test-target.exe > "$OUT" &
sleep 1.5
ADDR=$(grep "^vie" "$OUT" | head -1 | sed 's/.*@ 0x//')
echo "adresse de la vie (p) : 0x$ADDR"
cat > "$DIR/script.json" <<JSON
[
 {"t":0.5,"type":"key","name":"o","cmd":true},
 {"t":1.5,"type":"type","text":"test-target"},
 {"t":3.0,"type":"key","name":"Enter"},
 {"t":4.5,"type":"tap","key":"scan-value","wait_s":6},
 {"t":5.0,"type":"type","text":"100"},
 {"t":6.0,"type":"key","name":"Enter"},
 {"t":15.0,"type":"tap","key":"scan-mode-trigger"},
 {"t":15.8,"type":"tap","key":"scan-mode-option-decreased"},
 {"t":16.5,"type":"tap","key":"scan-next","wait_s":8},
 {"t":19.0,"type":"double-click","key":"res-$ADDR","wait_s":8},
 {"t":21.0,"type":"double-click","key":"saved-value-1","wait_s":5},
 {"t":21.8,"type":"type","text":"100"},
 {"t":22.6,"type":"key","name":"Enter"},
 {"t":23.5,"type":"tap","key":"freeze-1","wait_s":3},
 {"t":24.5,"type":"double-click","key":"desc-1","wait_s":3},
 {"t":25.3,"type":"type","text":"Vie du joueur"},
 {"t":26.5,"type":"key","name":"Enter"},
 {"t":33.0,"type":"move","x":10,"y":10}
]
JSON
./target/debug/crust-gui.exe --script "$DIR/script.json" --realtime --snap "$DIR/final.png" > "$DIR/gui.txt" 2>&1
echo "crust-gui terminé (code $?)"
wait
echo "---- test-target ----"
grep "^vie" "$OUT"
LAST=$(grep "^vie" "$OUT" | tail -1 | sed 's/.*= \([0-9-]*\) .*/\1/')
if [ "$LAST" = "100" ]; then echo "RÉUSSI : la vie gelée reste à 100"; else echo "ÉCHEC : vie = $LAST"; exit 1; fi
