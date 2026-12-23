# Architecture

## Vue d'ensemble

CrustEngine est un **workspace Cargo** : plusieurs petits projets (crates) qui partagent le même dépôt.

| Crate | Rôle | État |
|---|---|---|
| `crust-core` | Bibliothèque : **toute** la logique (processus, régions, valeurs, scan…). Ne dépend jamais de Rune. | Phase 1 faite |
| `crust-cli` | Outil en ligne de commande `crust`, pour déboguer, tester et automatiser. | Phase 1 faite (`ps`, `modules`, `regions`, `read`, `write`) |
| `test-target` | Petit programme cible pour les tests manuels. | Fait |
| `crust-gui` | Application principale, interface Rune. C'est le produit. | Phase 2 |

## Schéma

```mermaid
flowchart TD
    GUI["crust-gui (Rune)<br/>vues, widgets, thème"] --> CORE
    CLI["crust-cli<br/>commande crust"] --> CORE
    subgraph CORE["crust-core (bibliothèque)"]
        PROC["process.rs<br/>processus, modules"]
        REG["region.rs<br/>régions, filtres"]
        VAL["value.rs<br/>types, saisie, octets"]
        PLAT["platform/mod.rs<br/>trait ProcessMemory"]
        WIN["platform/windows.rs<br/>unsafe + API Windows"]
        PROC --> PLAT
        REG --> PLAT
        VAL --> PROC
        PLAT --> WIN
    end
    WIN --> OS[("Windows<br/>kernel32 / psapi")]
    OS --> TARGET["Processus cible<br/>(ex. test-target)"]
```

Version texte :

```
crust-gui ─┐
           ├─> crust-core ─> platform::windows ─> API Windows ─> processus cible
crust-cli ─┘     (logique)      (seul unsafe)
```

## Le trait `ProcessMemory`

Toute la logique passe par ce trait (défini dans `crust-core/src/platform/mod.rs`) :

```rust
pub trait ProcessMemory: Send + Sync {
    fn regions(&self) -> Result<Vec<MemoryRegion>>;
    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize>;
    fn write(&self, address: usize, data: &[u8]) -> Result<()>;
}
```

Pourquoi ? Parce que la logique (scan, pointeurs…) ne sait pas si elle parle à un vrai processus ou à une **fausse mémoire en RAM**. Cela permet :

- de **tester** sans Windows ni processus réel (`MockMemory`, utilisée dans les tests) ;
- d'afficher des **scènes de démonstration** dans l'interface sans processus attaché ;
- de remplacer l'implémentation Windows plus tard si besoin.

`Send + Sync` signifie que l'objet peut être partagé entre threads, indispensable pour scanner en parallèle et geler des valeurs en fond.

## Séparation logique / interface

- `crust-core` ignore tout de l'interface. Il ne dépend pas de Rune.
- `crust-gui` ne fait qu'**appeler** `crust-core` et afficher le résultat : aucune logique de scan dans les vues.
- `crust-cli` est un second « client » de la même bibliothèque ; il prouve que la logique est utilisable sans interface.

Avantage : on peut tester le cœur sans fenêtre, et changer d'interface sans réécrire la logique.

## La règle `unsafe`

Rust garantit la sûreté de la mémoire, sauf dans les blocs `unsafe`. Appeler l'API Windows (`ReadProcessMemory`, `VirtualQueryEx`…) en demande obligatoirement.

Règle du projet : **`unsafe` uniquement dans `crates/crust-core/src/platform/windows.rs`.** Chaque bloc a un commentaire `// SAFETY:` qui explique pourquoi il est correct. Tout le reste du code est du Rust sûr.

(Exception notable : `test-target` utilise `read_volatile` pour forcer la relecture en mémoire ; c'est un programme de test, pas la bibliothèque.)

## Flux de données

Exemple : « lire la vie du programme cible ».

1. L'utilisateur donne un PID (ou un nom) et une adresse, via la CLI (puis via l'interface en phase 2).
2. `process.rs` ouvre le processus (`open_by_pid` / `open_by_name`) et obtient un `Process` qui possède le **handle** ; il est fermé automatiquement à la fin (`Drop`).
3. `value.rs` analyse la saisie (`parse_address`, `ValueType::parse`).
4. `read_value` demande à `ProcessMemory::read` de lire `ValueType::size()` octets.
5. `platform/windows.rs` appelle `ReadProcessMemory`.
6. `Value::from_bytes` transforme les octets en valeur typée, affichée à l'écran.

Pour l'écriture, le chemin est le même en sens inverse (`Value::to_bytes` puis `ProcessMemory::write`).

À partir de la phase 3, les opérations longues (scan, recherche de pointeurs) tourneront dans des **threads de fond** et enverront leur progression à l'interface par messages ; l'interface ne bloque jamais.

## Gestion des erreurs

- `crust-core` : `thiserror` (type `Error`, `Result` dans `error.rs`).
- Binaires (`crust-cli`, `crust-gui`) : `anyhow`, avec du contexte lisible en français.
- Pas de `unwrap()` hors des tests.

## Modules de `crust-core`

| Module | Contenu | Phase |
|---|---|---|
| `platform/mod.rs` | Trait `ProcessMemory`, `MemoryRegion`, `Protection` | 1 |
| `platform/windows.rs` | Implémentation Windows (processus, modules, lecture/écriture) | 1 |
| `process.rs` | Liste des processus, ouverture, modules, `read_value` / `write_value` | 1 |
| `region.rs` | `RegionFilter` et `filter_regions` | 1 |
| `value.rs` | `ValueType`, `Value`, `parse_address` | 1 |
| `error.rs` | Type `Error` | 1 |
| `scan.rs`, `freeze.rs`, `table.rs` | Scanner, gel, sauvegarde | 3 |
| `pointer.rs` | Chaînes de pointeurs | 5 |
| `aob.rs` | Motifs d'octets | 6 |
