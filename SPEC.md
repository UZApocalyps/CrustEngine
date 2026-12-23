# CrustEngine — Scanner de mémoire en Rust (équivalent de Cheat Engine)

## 1. Objectif

Écrire en Rust, pour Windows 10/11 x64, un outil **pensé autour d'une belle interface graphique** qui permet de :
- s'attacher à un programme en cours d'exécution,
- rechercher des valeurs dans sa mémoire et affiner les résultats par scans successifs,
- lire, modifier et « geler » (bloquer) des valeurs,
- puis, dans les phases avancées, retrouver des pointeurs stables, chercher des motifs d'octets et désassembler.

L'interface est le cœur du produit : moderne, fluide, agréable à utiliser, à l'opposé de l'aspect « années 2000 » de Cheat Engine. Elle est construite avec **Rune** (https://github.com/anomalyco/rune), un framework d'interface natif en Rust rendu par la carte graphique.

Le projet sert à **apprendre** (Rust, API Windows, mémoire des programmes, rétro-ingénierie, conception d'interface) et à modifier **des jeux solo ou ses propres programmes**.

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
- **Séparation logique / interface** : `crust-core` ne dépend jamais de Rune. L'interface ne fait qu'appeler la bibliothèque ; aucune logique de scan dans le code de l'interface.

### Bibliothèques (crates) recommandées

| Besoin | Crate |
|---|---|
| API Windows | `windows` (Microsoft) — features : `Win32_System_Threading`, `Win32_System_Memory`, `Win32_System_Diagnostics_Debug`, `Win32_System_Diagnostics_ToolHelp`, `Win32_System_ProcessStatus`, `Win32_Foundation`, `Win32_Security` |
| Interface graphique | **Rune** (`rune`, dépendance git épinglée sur une révision de la branche `dev`, ex. `rev = "080b627"`) + **`rune-kit`** pour les composants (`Table` virtualisée, `Tree`, `Dialog`, `Toast`, `Select`, `TextInput`, `SegmentedControl`, graphiques…) |
| Ligne de commande (outil secondaire) | `clap` (derive) + `rustyline` pour le mode interactif |
| Parallélisme du scan | `rayon` |
| Désassembleur (phase 5) | `iced-x86` |
| Sérialisation des tables sauvegardées | `serde` + `serde_json` |
| Scripts (phase 6, optionnel) | `rhai` (et non le langage de script `rune`, qui porterait le même nom que le framework d'interface et créerait un conflit) |

**Rune est en pré-version** : on épingle une révision précise (`rev`) et on ne la change que volontairement. Toutes les dépendances Rune (`rune`, `rune-kit`, thème…) utilisent la même URL et la même `rev`.

---

## 3. Architecture (workspace Cargo)

```
CrustEngine/
├── Cargo.toml            # workspace
├── SPEC.md               # ce fichier
├── crates/
│   ├── crust-core/       # bibliothèque : toute la logique (aucune dépendance à Rune)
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
│   ├── crust-gui/        # application principale (Rune) — le produit
│   │   └── src/
│   │       ├── main.rs
│   │       ├── app.rs            # état global, messages, tâches de fond
│   │       ├── theme.rs          # couleurs, typographie, espacements, animations
│   │       ├── views/            # un fichier par écran / panneau
│   │       └── widgets/          # composants maison (visionneuse hexa, valeur éditable…)
│   ├── crust-cli/        # outil secondaire en ligne de commande (debug, tests, automatisation)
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

Prévoir une implémentation `MockMemory` (dans les tests) qui simule plusieurs régions avec des valeurs connues. Elle sert aussi à l'interface pour afficher des **scènes de démonstration** sans processus réel (voir section 4).

---

## 4. L'interface utilisateur (principes)

### Disposition générale
- **Barre latérale gauche** : processus attaché (nom, icône, PID, 32/64 bits) avec un bouton pour en changer, puis la navigation entre les outils (Scanner, Adresses, Mémoire, Pointeurs, Désassembleur…). Les outils pas encore développés n'apparaissent pas.
- **Zone principale** : l'outil actif. Pour le scanner : en haut le formulaire de scan, au centre le tableau des résultats.
- **Panneau du bas (redimensionnable)** : la liste des adresses gardées, toujours visible quel que soit l'outil.
- **Barre d'état** : état de l'attachement, nombre de résultats, durée du dernier scan.

### Style
- Thème **sombre par défaut**, thème clair disponible, une couleur d'accent.
- Typographie soignée : police à chasse fixe (monospace) pour les adresses, valeurs et octets ; police normale pour le reste.
- Animations courtes et discrètes (apparition des panneaux, changement de valeur, cases « geler ») grâce aux ressorts (`motion`) de Rune. Respecter le réglage « réduire les animations » du système.
- Une valeur qui change dans un tableau est **brièvement surlignée** (comme un clignotement doux), pour voir d'un coup d'œil ce qui bouge.
- Les erreurs (accès refusé, processus fermé…) s'affichent en **notifications** (`Toast`) claires, en français, avec une action proposée quand c'est possible (« Relancer en administrateur »).
- États vides soignés : « Aucun processus attaché — choisissez-en un », « Lancez un premier scan », etc.

### Réactivité
- Aucune opération longue (scan, recherche de pointeurs, énumération des régions) ne bloque l'interface : elle tourne dans un thread de fond, avec une barre de progression et un bouton « Annuler ».
- Les valeurs affichées (résultats visibles, adresses gardées) sont rafraîchies régulièrement (≈ 10 fois par seconde) via les valeurs « live » de Rune, sans reconstruire toute la vue.
- Tableaux **virtualisés** : seules les lignes visibles sont dessinées, même avec des millions de résultats.

### Clavier
- Raccourcis pour les actions courantes : `Ctrl+O` choisir un processus, `Entrée` lancer le scan / scan suivant, `Ctrl+N` nouveau scan, `Ctrl+Z` revenir au scan précédent, `Espace` geler/dégeler l'adresse sélectionnée, `Suppr` retirer, `F2` renommer.
- Tous les éléments sont accessibles au clavier (focus visible).

### Vérification visuelle
- Chaque écran important a une **scène** Rune (avec des données de démonstration via `MockMemory`), pour pouvoir le rendre en image PNG sans ouvrir de fenêtre (`--snap`, `--scene`).
- À la fin de chaque phase qui touche l'interface, produire les captures des écrans concernés dans `docs/screens/` pour validation.

---

## 5. Le programme cible de test (`test-target`)

Petit programme console à faire **en premier**. Il sert à tester l'outil sans toucher à un vrai jeu.

- Affiche son PID au démarrage.
- Contient plusieurs valeurs allouées sur le tas (`Box`) : un `i32` « vie » (100), un `f32` « vitesse » (1.5), un `i64` « or » (5000), une `String` « nom ».
- Une structure `Player` accessible via une chaîne de pointeurs (`Box<Game>` → `Box<Player>` → champs), pour tester la phase 5.
- Menu clavier : `1` = perdre 7 PV, `2` = gagner 250 or, `3` = multiplier la vitesse, `p` = afficher toutes les valeurs **et leurs adresses**, `q` = quitter.

---

## 6. Phases de développement

Travailler **phase par phase**. À la fin de chaque phase : le code compile, les tests passent, et on s'arrête pour que je valide avant de passer à la suite.

### Phase 1 — Accès au processus (bibliothèque + CLI minimale)
- Lister les processus (PID, nom, architecture 32/64 bits si possible).
- Ouvrir un processus par PID ou par nom (`PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION`). Le handle est fermé automatiquement (`Drop`).
- Lister les modules chargés (nom, adresse de base, taille).
- Lire et écrire une valeur typée à une adresse donnée.
- Énumérer les régions avec `VirtualQueryEx` en ne gardant que `MEM_COMMIT`, avec une protection lisible et sans `PAGE_GUARD` ni `PAGE_NOACCESS`. Options de filtre : inscriptibles seulement (par défaut), inclure les régions exécutables, inclure `MEM_IMAGE` / `MEM_MAPPED` / `MEM_PRIVATE`.
- CLI minimale pour vérifier : `ps`, `modules`, `regions`, `read`, `write`.

**Critère d'acceptation** : avec la CLI, j'ouvre `test-target`, je lis la vie à l'adresse affichée par `p`, je la mets à 999, et `test-target` affiche bien 999.

### Phase 2 — Fondations de l'interface (Rune)
- Mise en place de l'application Rune : fenêtre, thème (sombre/clair, accent), typographie, disposition générale (barre latérale, zone principale, panneau du bas, barre d'état).
- **Choix du processus** : fenêtre/dialogue avec la liste des processus, champ de recherche par nom (filtre instantané), icône et architecture, tri, rafraîchissement.
- **Vue Modules** et **vue Régions** (tableaux triables et filtrables).
- **Lire / écrire une adresse** : saisir une adresse et un type, voir la valeur se mettre à jour en direct, la modifier.
- Notifications d'erreur, états vides, raccourcis clavier de base.
- Scènes de démonstration et captures dans `docs/screens/`.

**Critère d'acceptation** : le scénario de la phase 1 fonctionne entièrement à la souris dans l'interface, et les captures des écrans me conviennent.

### Phase 3 — Scanner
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
- **Interface du scanner** :
  - formulaire : valeur, type, type de scan (choix adaptés au contexte : premier scan ou scan suivant), options repliables (alignement, régions, plage d'adresses),
  - boutons « Premier scan », « Scan suivant », « Nouveau scan », « Annuler », barre de progression animée,
  - historique des scans (fil d'Ariane cliquable : *Exact 100 → A diminué → …*) permettant de revenir en arrière (`undo`),
  - tableau des résultats virtualisé : adresse (en `module+offset` quand c'est possible), valeur actuelle, valeur précédente, surlignage des valeurs qui changent,
  - double-clic ou glisser-déposer d'un résultat vers la liste des adresses gardées.
- **Liste d'adresses gardées** (panneau du bas) : case « geler » animée, description (renommable avec `F2`), adresse, type, valeur modifiable par double-clic. Le gel réécrit la valeur toutes les 100 ms (intervalle réglable) dans un thread de fond.
- Sauvegarde/chargement de cette liste en JSON (adresses en `module+offset` quand c'est possible), avec les dialogues de fichier natifs.
- CLI : commandes équivalentes simples (`scan`, `next`, `results`, `add`, `set`, `freeze`, `unfreeze`, `list`, `save`, `load`, `undo`, `reset`) en mode interactif, pour le débogage et les tests automatisés.

**Critère d'acceptation** : à la souris, sur `test-target`, je retrouve la vie en 2 à 3 scans (valeur exacte puis « a diminué »), je la gèle à 100, je perds des PV dans `test-target` et la valeur revient à 100. Même chose avec la vitesse (`f32`) en partant d'un scan « valeur inconnue ». L'interface reste fluide pendant tout le scan.

### Phase 4 — Visionneuse mémoire
- Vue hexadécimale autour d'une adresse : colonnes adresse / octets / texte (ASCII), défilement fluide et virtualisé, octets modifiés surlignés en direct, édition au clavier.
- Panneau d'inspection : l'octet sélectionné interprété dans tous les types (`i8` … `f64`, chaîne), « Ajouter à la liste ».
- Accès depuis un clic droit sur n'importe quelle adresse (« Afficher en mémoire »).

### Phase 5 — Pointeurs
- Ajouter une adresse « pointeur » : base (`module.exe+0x1234` ou adresse brute) + liste de décalages. L'adresse finale est recalculée à chaque lecture. Éditeur visuel de la chaîne (chaque niveau affiché avec l'adresse intermédiaire calculée).
- **Recherche de pointeurs** : pour une adresse cible, trouver les chaînes `module+offset → [+off1] → [+off2] … → cible` avec une profondeur maximale (par défaut 5) et un décalage maximal (par défaut 0x1000). Approche : construire une fois la carte inverse « valeur pointeur → adresses qui la contiennent », puis remonter depuis la cible (BFS/DFS avec limites). Ne garder que les chaînes qui partent d'un module statique. Tourne en fond avec progression et annulation.
- **Filtrer** les résultats après redémarrage du programme cible (garder les chaînes qui pointent encore vers la bonne valeur).

**Critère d'acceptation** : je trouve une chaîne de pointeurs vers la vie de `test-target`, je relance `test-target`, et la chaîne pointe toujours vers la vie.

### Phase 6 — Outils avancés
- **Scan AOB** : recherche d'un motif d'octets avec jokers (`48 8B ?? ?? 89 05`), limitée à un module ou non.
- **Désassembleur** (`iced-x86`, syntaxe Intel) : vue avec coloration syntaxique, navigation (suivre un saut, revenir en arrière), autour d'une adresse.
- **« Qu'est-ce qui écrit à cette adresse ? »** : via les registres de débogage matériels (DR0–DR3), en s'attachant comme débogueur (`DebugActiveProcess`, `WaitForDebugEvent`, `GetThreadContext`/`SetThreadContext` sur tous les threads). Lister les instructions qui ont accédé à l'adresse, avec le nombre d'accès mis à jour en direct. Se détacher proprement (`DebugActiveProcessStop`) sans faire planter la cible.
- **Patch de code** : remplacer des instructions par des NOP (avec `VirtualProtectEx`) et pouvoir restaurer les octets d'origine.

### Phase 7 — Scripts (optionnel)
- Intégrer **Rhai** pour automatiser : fonctions exposées `read_i32(addr)`, `write_i32(addr, v)`, `aob_scan(pattern)`, `module_base(name)`, `sleep(ms)`, etc.
- Éditeur de script intégré à l'interface (composant éditeur de code de `rune-kit`).
- Une table sauvegardée peut contenir des scripts activables/désactivables.

---

## 7. Instructions pour Claude Code

1. Commencer par créer le workspace, `test-target` et la **phase 1** uniquement.
2. Avant chaque phase, présenter un court plan (fichiers créés, choix importants) puis l'implémenter.
3. Écrire les tests unitaires en même temps que le code (surtout `value.rs` et `scan.rs` avec `MockMemory`).
4. À la fin de chaque phase : lancer `cargo build`, `cargo test`, `cargo clippy -- -D warnings`, produire les captures d'écran si l'interface a changé, puis me donner la procédure exacte de test manuel (commandes à taper).
5. Expliquer simplement les notions Windows nouvelles au moment où elles apparaissent (handle, régions mémoire, protections, registres de débogage…), ainsi que les notions Rune (vue, état, scènes, valeurs live…). Je suis là pour apprendre.
6. Ne pas passer à la phase suivante sans ma validation.
7. Ne jamais signer les commits au nom de Claude.

## 8. Notes pratiques

- L'antivirus (Windows Defender) peut signaler les binaires produits, car ils lisent et écrivent la mémoire d'autres programmes. Si c'est le cas, ajouter une exclusion pour le dossier `target/` du projet.
- Tester d'abord sur `test-target`, puis sur des jeux solo sans anti-triche.
- Rune fournit un mode sans fenêtre (`--snap`, `--tree`, `--scene`) pratique pour vérifier l'interface et la faire relire.
