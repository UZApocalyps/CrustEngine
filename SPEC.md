# CrustEngine — Scanner de mémoire en Rust (équivalent de Cheat Engine)

## 1. Objectif

Écrire en Rust, pour Windows 10/11 x64, un outil qui permet de :
- s'attacher à un programme en cours d'exécution,
- rechercher des valeurs dans sa mémoire et affiner les résultats par scans successifs,
- lire, modifier et « geler » (bloquer) des valeurs,
- puis, dans les phases avancées, retrouver des pointeurs stables, chercher des motifs d'octets et désassembler.

Le projet sert à **apprendre** (Rust, API Windows, mémoire des programmes, rétro-ingénierie) et à modifier **des jeux solo ou ses propres programmes**.

### Hors périmètre (à ne pas implémenter)
- Contournement ou masquage vis-à-vis des anti-triche (pas de driver noyau, pas d'évasion de détection, pas de dissimulation du processus).
- Toute fonctionnalité réseau ou multijoueur.
- Injection de DLL dans des processus tiers (on pourra en reparler plus tard si besoin, pour un usage local et explicite).

---

## 2. Contraintes techniques

- **Langage** : Rust stable, édition 2021 ou plus récente.
- **Cible** : `x86_64-pc-windows-msvc`. L'outil doit pouvoir lire des processus 64 bits. Le support 32 bits (WOW64) est un bonus.
- **Droits** : l'outil peut demander à être lancé en administrateur. Afficher une erreur claire si `OpenProcess` échoue (accès refusé).
- **`unsafe`** : uniquement dans le module d'accès Windows (`core::platform::windows`). Chaque bloc `unsafe` a un commentaire `// SAFETY:` qui justifie son utilisation. Le reste du code n'a aucun `unsafe`.
- **Qualité** : `cargo clippy -- -D warnings` et `cargo fmt --check` passent. Tests unitaires sur toute la logique qui ne dépend pas de Windows (comparaisons, filtres, analyse des valeurs saisies).
- **Gestion des erreurs** : `thiserror` dans la bibliothèque, `anyhow` dans les binaires. Pas de `unwrap()` hors tests.

### Bibliothèques (crates) recommandées

| Besoin | Crate |
|---|---|
| API Windows | `windows` (Microsoft) — features : `Win32_System_Threading`, `Win32_System_Memory`, `Win32_System_Diagnostics_Debug`, `Win32_System_Diagnostics_ToolHelp`, `Win32_System_ProcessStatus`, `Win32_Foundation`, `Win32_Security` |
| Ligne de commande | `clap` (derive) + `rustyline` pour le mode interactif |
| Parallélisme du scan | `rayon` |
| Interface graphique | `eframe` / `egui` |
| Désassembleur (phase 5) | `iced-x86` |
| Sérialisation des tables sauvegardées | `serde` + `serde_json` |
| Scripts (phase 6, optionnel) | `rune` |

---

## 3. Architecture (workspace Cargo)

```
CrustEngine/
├── Cargo.toml            # workspace
├── SPEC.md               # ce fichier
├── crates/
│   ├── crust-core/       # bibliothèque : toute la logique
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── platform/
│   │       │   ├── mod.rs        # trait ProcessMemory (abstraction)
│   │       │   └── windows.rs    # implémentation Windows (seul endroit avec unsafe)
│   │       ├── process.rs        # liste des processus, ouverture, modules
│   │       ├── region.rs         # énumération des régions mémoire
│   │       ├── value.rs          # types de valeurs, analyse de la saisie, comparaisons
│   │       ├── scan.rs           # premier scan + scans suivants
│   │       ├── freeze.rs         # gel des valeurs (thread de fond)
│   │       ├── pointer.rs        # phase 4
│   │       ├── aob.rs            # phase 5
│   │       └── table.rs          # sauvegarde/chargement des adresses gardées
│   ├── crust-cli/        # binaire en ligne de commande
│   ├── crust-gui/        # binaire interface egui (phase 3)
│   └── test-target/      # petit programme cible pour les tests manuels
```

### Le trait d'abstraction

Toute la logique de scan passe par un trait, pour pouvoir la tester sans Windows avec une fausse mémoire en RAM :

```rust
pub trait ProcessMemory: Send + Sync {
    fn regions(&self) -> Result<Vec<MemoryRegion>>;
    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize>;
    fn write(&self, address: usize, data: &[u8]) -> Result<()>;
}
```

Prévoir une implémentation `MockMemory` (dans les tests) qui simule plusieurs régions avec des valeurs connues.

---

## 4. Le programme cible de test (`test-target`)

Petit programme console à faire **en premier**. Il sert à tester l'outil sans toucher à un vrai jeu.

- Affiche son PID au démarrage.
- Contient plusieurs valeurs allouées sur le tas (`Box`) : un `i32` « vie » (100), un `f32` « vitesse » (1.5), un `i64` « or » (5000), une `String` « nom ».
- Une structure `Player` accessible via une chaîne de pointeurs (`Box<Game>` → `Box<Player>` → champs), pour tester la phase 4.
- Menu clavier : `1` = perdre 7 PV, `2` = gagner 250 or, `3` = multiplier la vitesse, `p` = afficher toutes les valeurs **et leurs adresses**, `q` = quitter.

---

## 5. Phases de développement

Travailler **phase par phase**. À la fin de chaque phase : le code compile, les tests passent, et on s'arrête pour que je valide avant de passer à la suite.

### Phase 1 — Accès au processus
- Lister les processus (PID, nom, architecture 32/64 bits si possible).
- Ouvrir un processus par PID ou par nom (`PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION`). Le handle est fermé automatiquement (`Drop`).
- Lister les modules chargés (nom, adresse de base, taille).
- Lire et écrire une valeur typée à une adresse donnée.
- Énumérer les régions avec `VirtualQueryEx` en ne gardant que `MEM_COMMIT`, avec une protection lisible et sans `PAGE_GUARD` ni `PAGE_NOACCESS`. Options de filtre : inscriptibles seulement (par défaut), inclure les régions exécutables, inclure `MEM_IMAGE` / `MEM_MAPPED` / `MEM_PRIVATE`.

**Critère d'acceptation** : avec la CLI, j'ouvre `test-target`, je lis la vie à l'adresse affichée par `p`, je la mets à 999, et `test-target` affiche bien 999.

### Phase 2 — Scanner (CLI)
- **Types de valeurs** : `u8, i8, u16, i16, u32, i32, u64, i64, f32, f64`, chaîne (UTF-8 et UTF-16), suite d'octets. Option « tous les entiers ».
- **Premier scan** : valeur exacte, entre deux valeurs (inclus), plus grand que / plus petit que, valeur inconnue.
- **Scans suivants** : valeur exacte, a augmenté, a diminué, a augmenté de N, a diminué de N, a changé, inchangée, entre deux valeurs.
- **Flottants** : comparaison avec tolérance (par défaut, arrondi au nombre de décimales saisies, comme Cheat Engine).
- **Alignement** : aligné sur la taille du type par défaut, option « non aligné ».
- **Performance** :
  - lecture par blocs (par exemple 64 Kio), en gérant les valeurs à cheval sur deux blocs,
  - régions scannées en parallèle avec `rayon`,
  - une région illisible ou qui disparaît pendant le scan est ignorée sans faire planter le scan,
  - le scan « valeur inconnue » ne garde pas les adresses une par une : il fait une copie (snapshot) des régions, et ce sont les scans suivants qui créent la liste d'adresses,
  - au-delà d'un seuil (par exemple 50 millions de résultats), stocker les résultats dans un fichier temporaire plutôt qu'en RAM.
- **Résultats** : nombre total, affichage paginé (adresse, valeur actuelle, valeur précédente), rafraîchissement.
- **Liste d'adresses gardées** : ajouter un résultat, le renommer, le modifier, le **geler** (un thread réécrit la valeur toutes les 100 ms, avec un intervalle réglable), l'arrêter.
- Sauvegarde/chargement de cette liste en JSON. Les adresses sont enregistrées en `module+offset` quand c'est possible.
- **Mode interactif** (REPL) avec des commandes courtes : `attach`, `ps`, `scan`, `next`, `results`, `add`, `set`, `freeze`, `unfreeze`, `list`, `save`, `load`, `undo` (revenir au scan précédent), `reset`.

**Critère d'acceptation** : sur `test-target`, je retrouve la vie en 2 à 3 scans (valeur exacte puis « a diminué »), je la gèle à 100, je perds des PV dans `test-target` et la valeur revient à 100. Même chose avec la vitesse (`f32`) en partant d'un scan « valeur inconnue ».

### Phase 3 — Interface graphique (egui)
- Fenêtre de choix du processus (avec filtre par nom).
- Panneau de scan : valeur, type, type de scan, boutons « Premier scan », « Scan suivant », « Nouveau scan », barre de progression, scan dans un thread séparé (l'interface ne doit pas se bloquer) avec un bouton pour l'annuler.
- Tableau des résultats (rendu virtualisé pour les grandes listes), rafraîchi régulièrement.
- Tableau des adresses gardées : case « geler », description, adresse, type, valeur modifiable par double-clic.
- Visionneuse mémoire hexadécimale simple autour d'une adresse.

**Critère d'acceptation** : les mêmes scénarios qu'en phase 2 fonctionnent entièrement à la souris, et l'interface reste fluide pendant un scan.

### Phase 4 — Pointeurs
- Ajouter une adresse « pointeur » : base (`module.exe+0x1234` ou adresse brute) + liste de décalages. L'adresse finale est recalculée à chaque lecture.
- **Recherche de pointeurs** : pour une adresse cible, trouver les chaînes `module+offset → [+off1] → [+off2] … → cible` avec une profondeur maximale (par défaut 5) et un décalage maximal (par défaut 0x1000). Approche : construire une fois la carte inverse « valeur pointeur → adresses qui la contiennent », puis remonter depuis la cible (BFS/DFS avec limites). Ne garder que les chaînes qui partent d'un module statique.
- **Filtrer** les résultats après redémarrage du programme cible (garder les chaînes qui pointent encore vers la bonne valeur).

**Critère d'acceptation** : je trouve une chaîne de pointeurs vers la vie de `test-target`, je relance `test-target`, et la chaîne pointe toujours vers la vie.

### Phase 5 — Outils avancés
- **Scan AOB** : recherche d'un motif d'octets avec jokers (`48 8B ?? ?? 89 05`), limitée à un module ou non.
- **Désassembleur** (`iced-x86`, syntaxe Intel) : affichage autour d'une adresse dans la GUI.
- **« Qu'est-ce qui écrit à cette adresse ? »** : via les registres de débogage matériels (DR0–DR3), en s'attachant comme débogueur (`DebugActiveProcess`, `WaitForDebugEvent`, `GetThreadContext`/`SetThreadContext` sur tous les threads). Lister les instructions qui ont accédé à l'adresse, avec le nombre d'accès. Se détacher proprement (`DebugActiveProcessStop`) sans faire planter la cible.
- **Patch de code** : remplacer des instructions par des NOP (avec `VirtualProtectEx`) et pouvoir restaurer les octets d'origine.

### Phase 6 — Scripts (optionnel)
- Intégrer **Rune** pour automatiser : fonctions exposées `read_i32(addr)`, `write_i32(addr, v)`, `aob_scan(pattern)`, `module_base(name)`, `sleep(ms)`, etc.
- Une table sauvegardée peut contenir des scripts activables/désactivables.

---

## 6. Instructions pour Claude Code

1. Commencer par créer le workspace, `test-target` et la **phase 1** uniquement.
2. Avant chaque phase, présenter un court plan (fichiers créés, choix importants) puis l'implémenter.
3. Écrire les tests unitaires en même temps que le code (surtout `value.rs` et `scan.rs` avec `MockMemory`).
4. À la fin de chaque phase : lancer `cargo build`, `cargo test`, `cargo clippy -- -D warnings`, puis me donner la procédure exacte de test manuel (commandes à taper).
5. Expliquer simplement les notions Windows nouvelles au moment où elles apparaissent (handle, régions mémoire, protections, registres de débogage…). Je suis là pour apprendre.
6. Ne pas passer à la phase suivante sans ma validation.
7. Ne jamais signer les commits au nom de Claude.

## 7. Notes pratiques

- L'antivirus (Windows Defender) peut signaler les binaires produits, car ils lisent et écrivent la mémoire d'autres programmes. Si c'est le cas, ajouter une exclusion pour le dossier `target/` du projet.
- Tester d'abord sur `test-target`, puis sur des jeux solo sans anti-triche.
