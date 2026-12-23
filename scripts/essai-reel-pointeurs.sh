#!/usr/bin/env bash
# Essai réel des pointeurs contre test-target (Windows, Git Bash), via le moteur (CLI `crust`).
#
# 1. Lancer test-target, lire l'adresse de la vie (`p`), chercher les chaînes de pointeurs vers
#    elle (`crust ptrscan`) et les enregistrer en JSON.
# 2. Tuer test-target puis le relancer : ASLR et nouveau tas, la vie est ailleurs.
# 3. Recharger le fichier et filtrer (`crust ptrfilter`) par la nouvelle adresse puis par la
#    valeur 100 : il doit rester au moins une chaîne qui part de test-target.exe.
# 4. Résoudre cette chaîne (`crust ptrread`) : elle doit donner la nouvelle adresse de la vie ;
#    après « 1 » (-7 PV) elle doit lire 93, comme `p`.
#
#   cargo build -p crust-cli -p test-target && bash scripts/essai-reel-pointeurs.sh
set -u
cd "$(dirname "$0")/.."
DIR=target/essai-reel
mkdir -p "$DIR"
CRUST=./target/debug/crust.exe
TT=./target/debug/test-target.exe
PIDS=()
cleanup() {
    for p in "${PIDS[@]}"; do taskkill //PID "$p" //F > /dev/null 2>&1; done
    # Les sous-shells « sleep » qui alimentent test-target.
    kill $(jobs -p) 2> /dev/null
}
trap cleanup EXIT

wait_for() { # fichier motif
    for _ in $(seq 1 50); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.2; done
    echo "ÉCHEC : « $2 » absent de $1"; exit 1
}

echo "== 1er lancement =="
OUT1="$DIR/pointeurs-run1.txt"
( sleep 120; echo q ) 2> /dev/null | $TT > "$OUT1" &
wait_for "$OUT1" "^vie"
PID1=$(grep "^PID" "$OUT1" | sed 's/PID = //' | tr -d '\r')
PIDS+=("$PID1")
ADDR1=$(grep "^vie" "$OUT1" | head -1 | sed 's/.*@ 0x//' | tr -d '\r')
echo "PID $PID1, vie @ 0x$ADDR1"
$CRUST ptrscan "$PID1" "0x$ADDR1" --depth 5 --max-offset 0x1000 -o "$DIR/pointeurs.json" || exit 1

echo "== redémarrage =="
taskkill //PID "$PID1" //F > /dev/null 2>&1
sleep 1
OUT2="$DIR/pointeurs-run2.txt"
( sleep 8; echo 1; sleep 120; echo q ) 2> /dev/null | $TT > "$OUT2" &
wait_for "$OUT2" "^vie"
PID2=$(grep "^PID" "$OUT2" | sed 's/PID = //' | tr -d '\r')
PIDS+=("$PID2")
ADDR2=$(grep "^vie" "$OUT2" | head -1 | sed 's/.*@ 0x//' | tr -d '\r')
echo "PID $PID2, vie @ 0x$ADDR2 (avant : 0x$ADDR1)"

echo "== filtrage =="
$CRUST ptrfilter "$PID2" "$DIR/pointeurs.json" --address "0x$ADDR2" -o "$DIR/pointeurs-filtre.json" || exit 1
$CRUST ptrfilter "$PID2" "$DIR/pointeurs-filtre.json" --value 100 --type i32 || exit 1
CHAIN=$(grep -o '"\\"test-target.exe\\"[^,]*"' "$DIR/pointeurs-filtre.json" | head -1 | sed 's/^"//; s/"$//; s/\\"/"/g')
if [ -z "$CHAIN" ]; then echo "ÉCHEC : aucune chaîne depuis test-target.exe"; exit 1; fi
echo "chaîne retenue : $CHAIN"

echo "== vérification =="
R1=$($CRUST ptrread "$PID2" "$CHAIN" --type i32) || exit 1
echo "$R1"
echo "$R1" | tail -1 | grep -qi "= 100 @ 0x$ADDR2" || { echo "ÉCHEC : la chaîne ne mène pas à la vie"; exit 1; }
wait_for "$OUT2" "^vie.*= 93 "
R2=$($CRUST ptrread "$PID2" "$CHAIN" --type i32 | tail -1)
echo "après « 1 » : $R2"
echo "test-target (p) : $(grep '^vie' "$OUT2" | tail -1)"
echo "$R2" | grep -qi "= 93 @ 0x$ADDR2" || { echo "ÉCHEC : la chaîne ne suit pas la vie"; exit 1; }
echo "RÉUSSI : après redémarrage, la chaîne pointe toujours vers la vie"
