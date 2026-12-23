# Phase 1 — Accès au processus

**Statut :** ✅ Implémentée — en attente de validation (procédure de test manuel ci-dessous).

## Objectif

Poser les fondations : lister les processus, s'attacher à l'un d'eux, lire et écrire sa mémoire, énumérer ses modules et ses régions. Le tout dans la bibliothèque `crust-core`, avec une CLI minimale pour vérifier.

## Tâches

### Workspace et cible de test
- [x] Créer le workspace Cargo (`Cargo.toml`, `crates/`), édition 2021.
- [x] Créer `test-target` : valeurs `vie` (i32, 100), `vitesse` (f32, 1.5), `or` (i64, 5000), `nom` (String), chaîne `Game` → `Player` → champs, menu `1` / `2` / `3` / `p` / `q`.
- [x] Faire afficher le PID et l'adresse de chaque valeur.

### Bibliothèque `crust-core`
- [x] `error.rs` : type `Error` avec `thiserror` (dont `AccessDenied { pid }`).
- [x] `platform/mod.rs` : trait `ProcessMemory`, `MemoryRegion`, `Protection` (décodage de `PAGE_*`), `RegionKind`, `RegionState`.
- [x] `platform/windows.rs` : seul fichier avec `unsafe`, chaque bloc commenté `// SAFETY:`.
- [x] Handle fermé automatiquement (`Drop` sur `OwnedHandle`).
- [x] `process.rs` : `list_processes` (PID, nom, architecture 32/64 bits).
- [x] Ouverture par PID (`open_by_pid`) et par nom (`open_by_name`) avec `PROCESS_VM_READ | VM_WRITE | VM_OPERATION | QUERY_INFORMATION`.
- [x] Liste des modules (`modules()` : nom, base, taille, chemin).
- [x] `value.rs` : `ValueType` (`u8` … `f64`), `Value`, `parse_address`, conversion octets <-> valeur.
- [x] Lecture et écriture typées (`read_value`, `write_value`).
- [x] `region.rs` : `RegionFilter` et `filter_regions` (inscriptibles par défaut, option exécutables, filtres `Image` / `Mapped` / `Private`, exclusion de `PAGE_GUARD` et `PAGE_NOACCESS`, `MEM_COMMIT` seulement).
- [x] Énumération des régions avec `VirtualQueryEx`.
- [x] `MockMemory` (tests) pour simuler plusieurs régions.

### CLI `crust`
- [x] `crust ps [--filter TEXTE]`
- [x] `crust modules <PID|NOM>`
- [x] `crust regions <PID|NOM> [--all-protections] [--exec] [--no-image] [--no-mapped] [--no-private]`
- [x] `crust read <PID|NOM> <ADRESSE> <TYPE>`
- [x] `crust write <PID|NOM> <ADRESSE> <TYPE> <VALEUR>`
- [x] Message d'erreur clair en français, code de sortie 1.

### Tests et qualité
- [x] Tests unitaires : décodage des protections, filtres de régions, analyse des valeurs, lecture/écriture avec `MockMemory`.
- [ ] Validation manuelle par l'auteur (voir ci-dessous).

## Critère d'acceptation

Avec la CLI, j'ouvre `test-target`, je lis la vie à l'adresse affichée par `p`, je la mets à 999, et `test-target` affiche bien 999.

## Procédure de test manuel

1. Terminal A :
   ```powershell
   cargo run -p test-target
   ```
   Notez le PID et l'adresse de la ligne `vie (i32) = 100 @ 0x...`.
2. Terminal B (en administrateur si « accès refusé ») :
   ```powershell
   cargo run -p crust-cli -- ps --filter test-target
   cargo run -p crust-cli -- modules test-target
   cargo run -p crust-cli -- regions test-target
   cargo run -p crust-cli -- read test-target <ADRESSE_VIE> i32
   cargo run -p crust-cli -- write test-target <ADRESSE_VIE> i32 999
   cargo run -p crust-cli -- read test-target <ADRESSE_VIE> i32
   ```
   La première lecture doit afficher `= 100`, la seconde `= 999`.
3. Dans le terminal A, tapez `p` puis Entrée : la vie affichée doit être **999**.
4. Essayez aussi `f32` pour la vitesse et `i64` pour l'or. Tapez `1` : la vie passe à 992.
5. Cas d'erreur : `crust read test-target 0x10 i32` doit répondre par une erreur claire, sans planter.

## Notions à apprendre

- **Handle** : numéro fourni par Windows pour désigner un processus ouvert ; il faut le fermer (`CloseHandle`).
- **`OpenProcess`** : demande à Windows un handle avec des droits précis sur un processus.
- **`ReadProcessMemory` / `WriteProcessMemory`** : lire / écrire dans la mémoire d'un autre processus.
- **`VirtualQueryEx`** : décrit une région mémoire (taille, protection, état, type).
- **Protection de page** : droits R/W/X d'une région ; `GUARD` et `NOACCESS` sont à éviter.
- **Toolhelp** (instantané) : API qui liste les processus et modules.
- **`Drop`** (Rust) : code exécuté automatiquement quand un objet disparaît, idéal pour fermer un handle.

## Risques et points d'attention

- Accès refusé sur certains processus (système, protégés) : normal, message clair attendu.
- Windows Defender peut signaler les binaires : exclure `target\`.
- Les adresses du tas changent à chaque lancement de `test-target`.
- Processus 32 bits (WOW64) : l'architecture est détectée, mais le support complet est un bonus.
- Une région peut disparaître entre l'énumération et la lecture : une lecture échouée ne doit pas faire planter l'outil.
