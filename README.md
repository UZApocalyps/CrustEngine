<p align="center"><img src="assets/brand/banner.svg" alt="CrustEngine" width="100%"></p>

<h1 align="center">CrustEngine</h1>

<p align="center">Un scanner de mémoire moderne pour Windows, écrit en Rust, avec une interface soignée.</p>

<p align="center">
  <b>Langage :</b> Rust stable &nbsp;·&nbsp;
  <b>Plateforme :</b> Windows 10/11 x64 &nbsp;·&nbsp;
  <b>Licence :</b> à définir
</p>

---

## Présentation

CrustEngine est un outil qui permet de :

- s'attacher à un programme en cours d'exécution ;
- chercher des valeurs dans sa mémoire et affiner les résultats scan après scan ;
- lire, modifier et « geler » (bloquer) des valeurs ;
- plus tard : suivre des pointeurs, chercher des motifs d'octets et désassembler du code.

C'est l'équivalent de Cheat Engine, mais avec une interface moderne, fluide et agréable, construite avec [Rune](https://github.com/anomalyco/rune), un framework d'interface natif en Rust.

### Pour qui ?

Pour toute personne qui veut **apprendre** : Rust, les API Windows, le fonctionnement de la mémoire des programmes, la rétro-ingénierie et la conception d'interface. L'outil sert à modifier des **jeux solo** ou **ses propres programmes**.

### Hors périmètre

Ces choses ne seront **pas** faites :

- contourner ou cacher l'outil face à un anti-triche (pas de driver noyau, pas d'évasion de détection) ;
- toute fonctionnalité réseau ou multijoueur ;
- l'injection de DLL dans des processus tiers.

N'utilisez CrustEngine que sur des programmes qui vous appartiennent ou des jeux solo sans anti-triche.

## État d'avancement

Le projet avance **phase par phase**. On ne passe à la suivante qu'après validation.

| Phase | Contenu | Statut | Documentation |
|---|---|---|---|
| 1 | Accès au processus (bibliothèque + CLI) | ✅ Terminée, en attente de validation | [phase 1](docs/roadmap/phase-1-acces-processus.md) |
| 2 | Fondations de l'interface (Rune) | ⏳ À faire | [phase 2](docs/roadmap/phase-2-interface.md) |
| 3 | Scanner | ⏳ À faire | [phase 3](docs/roadmap/phase-3-scanner.md) |
| 4 | Visionneuse mémoire | ⏳ À faire | [phase 4](docs/roadmap/phase-4-visionneuse-memoire.md) |
| 5 | Pointeurs | ⏳ À faire | [phase 5](docs/roadmap/phase-5-pointeurs.md) |
| 6 | Outils avancés (AOB, désassembleur, débogage, patch) | ⏳ À faire | [phase 6](docs/roadmap/phase-6-outils-avances.md) |
| 7 | Scripts (optionnel) | ⏳ À faire | [phase 7](docs/roadmap/phase-7-scripts.md) |

## Démarrage rapide

### Prérequis

- Windows 10 ou 11, 64 bits.
- [Rust stable](https://rustup.rs/) (cible `x86_64-pc-windows-msvc`).
- Les **Build Tools de Visual Studio** (composant « Développement Desktop en C++ »), nécessaires à l'éditeur de liens MSVC.

### Compiler

```powershell
cargo build
```

### Lancer le programme cible de test

`test-target` est un petit programme qui contient des valeurs connues (vie, vitesse, or, nom). Il sert à tester sans toucher à un vrai jeu.

```powershell
cargo run -p test-target
```

Il affiche son PID et l'adresse de chaque valeur. Il lit ses commandes ligne par ligne (tapez la commande puis Entrée) : `1` perd 7 PV, `2` gagne 250 or, `3` double la vitesse, `p` réaffiche tout, `q` quitte.

### Utiliser la CLI `crust`

Dans un **autre** terminal (le premier reste occupé par `test-target`) :

```powershell
# Lister les processus (avec un filtre optionnel sur le nom)
cargo run -p crust-cli -- ps
cargo run -p crust-cli -- ps --filter test-target

# Modules chargés (le processus peut être donné par PID ou par nom)
cargo run -p crust-cli -- modules 12345
cargo run -p crust-cli -- modules test-target

# Régions mémoire (inscriptibles par défaut)
cargo run -p crust-cli -- regions test-target
cargo run -p crust-cli -- regions test-target --all-protections --exec --no-image

# Lire la vie (adresse affichée par `p` dans test-target)
cargo run -p crust-cli -- read test-target 0x1F2A3B4C i32

# La mettre à 999
cargo run -p crust-cli -- write test-target 0x1F2A3B4C i32 999
```

Types acceptés : `u8 i8 u16 i16 u32 i32 u64 i64 f32 f64`. Le binaire s'appelle `crust` ; avec `cargo build`, il se trouve dans `target\debug\crust.exe`.

### Droits administrateur et antivirus

- Pour s'attacher à certains programmes, il faut lancer le terminal **en administrateur**. Sinon, `OpenProcess` répond « accès refusé » (l'outil affiche alors une erreur claire).
- **Windows Defender** peut signaler les binaires produits, car ils lisent et écrivent la mémoire d'autres programmes. Si c'est le cas, ajoutez une exclusion pour le dossier `target\` du projet.

## Structure du dépôt

```
CrustEngine/
├── Cargo.toml          # workspace
├── SPEC.md             # spécification complète (fait foi)
├── CONTRIBUTING.md     # conventions de contribution
├── assets/brand/       # logo et bannière
├── docs/               # documentation (voir ci-dessous)
└── crates/
    ├── crust-core/     # bibliothèque : toute la logique, sans dépendance à Rune
    ├── crust-cli/      # outil en ligne de commande `crust`
    ├── test-target/    # programme cible pour les tests manuels
    └── crust-gui/      # (à venir, phase 2) interface Rune
```

## Développement

```powershell
cargo test
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Voir [CONTRIBUTING.md](CONTRIBUTING.md) pour les conventions.

## Documentation

- [Index de la documentation](docs/README.md)
- [Architecture](docs/architecture.md)
- [Guide d'interface](docs/interface.md)
- [Feuille de route](docs/roadmap/phase-1-acces-processus.md) (une page par phase)
- [Glossaire](docs/glossaire.md)
- [Spécification](SPEC.md)
