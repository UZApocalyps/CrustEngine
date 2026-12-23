# Contribuer à CrustEngine

Projet d'apprentissage : la clarté prime sur la cérémonie. Merci de respecter ces quelques règles.

## Avant de proposer un changement

Lancez ces trois commandes ; elles doivent toutes passer :

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test
```

## Conventions de code

- **Format** : `cargo fmt` (réglages par défaut).
- **Clippy** : zéro avertissement (`-D warnings`).
- **Tests** : toute logique qui ne dépend pas de Windows (comparaisons, filtres, analyse des saisies) a des tests unitaires, en s'appuyant sur `MockMemory` quand il faut une mémoire.
- **Pas d'`unwrap()` ni d'`expect()`** hors des tests. Utiliser `?` et des erreurs claires.
- **Erreurs** : `thiserror` dans `crust-core`, `anyhow` dans les binaires.
- **`unsafe`** : uniquement dans `crates/crust-core/src/platform/windows.rs`. Chaque bloc porte un commentaire `// SAFETY:` qui explique pourquoi il est correct.
- **Séparation** : `crust-core` ne dépend jamais de Rune ; l'interface ne contient aucune logique de scan.
- **Langue** : code (noms) au choix cohérent avec l'existant ; commentaires, messages d'erreur et documentation en français.

## Commits

- Messages **en français**, à l'impératif ou au présent, courts et précis (ex. « Ajoute la commande `regions` à la CLI »).
- **Ne jamais signer un commit au nom d'une IA** (pas de `Co-Authored-By` d'un assistant, pas de mention de génération automatique).
- Un commit = un changement cohérent.

## Phases

On travaille phase par phase. On ne commence pas la suivante sans validation de la précédente (voir [la feuille de route](docs/README.md)).

## Périmètre

Les propositions hors périmètre (contournement d'anti-triche, réseau/multijoueur, injection de DLL) seront refusées. Voir la section « Hors périmètre » de [SPEC.md](SPEC.md).
