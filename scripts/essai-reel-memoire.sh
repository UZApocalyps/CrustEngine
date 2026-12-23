#!/usr/bin/env bash
# Essai réel de la vue Mémoire contre test-target (Windows, Git Bash).
#
# test-target est piloté par son entrée standard, crust-gui par un script Rune joué en temps
# réel (`--script … --realtime`), sans fenêtre : attacher, onglet Mémoire, aller à l'adresse
# de la vie (affichée par `p`), on doit lire 64 00 00 00 ; taper « e7 03 » écrit 0x03E7 = 999
# octet par octet, puis `p` dans test-target doit afficher 999.
# Capture finale : target/essai-reel/memoire.png.
#
#   cargo build -p crust-gui -p test-target && bash scripts/essai-reel-memoire.sh
set -u
cd "$(dirname "$0")/.."
DIR=target/essai-reel
mkdir -p "$DIR"
OUT="$DIR/test-target-memoire.txt"
( echo p; sleep 24; echo p; sleep 6; echo q ) | ./target/debug/test-target.exe > "$OUT" &
sleep 1.5
ADDR=$(grep "^vie" "$OUT" | head -1 | sed 's/.*@ 0x//')
echo "adresse de la vie (p) : 0x$ADDR"
# PID Windows de ce test-target (un autre peut tourner) : on filtre la liste par PID.
WPID=$(powershell -NoProfile -Command "(Get-Process test-target | Sort-Object StartTime | Select-Object -Last 1).Id" | tr -d '')
echo "PID de test-target : $WPID"
cat > "$DIR/script-memoire.json" <<JSON
[
 {"t":0.5,"type":"key","name":"o","cmd":true},
 {"t":1.5,"type":"type","text":"$WPID"},
 {"t":3.0,"type":"key","name":"Enter"},
 {"t":5.0,"type":"tap","key":"nav-hex","wait_s":5},
 {"t":5.5,"type":"tap","key":"hex-goto","wait_s":5},
 {"t":6.0,"type":"type","text":"0x$ADDR"},
 {"t":7.0,"type":"key","name":"Enter"},
 {"t":9.0,"type":"type","text":"e"},
 {"t":9.5,"type":"type","text":"7"},
 {"t":10.0,"type":"type","text":"0"},
 {"t":10.5,"type":"type","text":"3"},
 {"t":12.0,"type":"key","name":"Left"},
 {"t":12.3,"type":"key","name":"Left"},
 {"t":13.5,"type":"move","x":10,"y":10}
]
JSON
./target/debug/crust-gui.exe --script "$DIR/script-memoire.json" --realtime --snap "$DIR/memoire.png" > "$DIR/gui-memoire.txt" 2>&1
echo "crust-gui terminé (code $?)"
wait
echo "---- test-target ----"
grep "^vie" "$OUT"
LAST=$(grep "^vie" "$OUT" | tail -1 | sed 's/.*= \([0-9-]*\) .*/\1/')
if [ "$LAST" = "999" ]; then echo "RÉUSSI : la vie vaut 999"; else echo "ÉCHEC : vie = $LAST"; exit 1; fi
