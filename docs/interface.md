# Guide d'interface

L'interface est le **cœur du produit** : moderne, fluide, agréable, à l'opposé de l'aspect « années 2000 » de Cheat Engine. Elle est construite avec [Rune](https://github.com/anomalyco/rune) (rendu par la carte graphique) et ses composants `rune-kit`. Ce guide reformule les principes de la section 4 de la [spécification](../SPEC.md).

## 1. Disposition

```
┌───────────┬──────────────────────────────────────┐
│ Barre     │                                      │
│ latérale  │        Zone principale               │
│           │        (outil actif)                 │
│ Processus │                                      │
│ + outils  ├──────────────────────────────────────┤
│           │  Panneau du bas : adresses gardées   │
├───────────┴──────────────────────────────────────┤
│ Barre d'état                                     │
└──────────────────────────────────────────────────┘
```

- **Barre latérale gauche** : le processus attaché (nom, icône, PID, 32/64 bits) avec un bouton pour en changer, puis la navigation entre outils (Scanner, Adresses, Mémoire, Pointeurs, Désassembleur…). Un outil non développé **n'apparaît pas**.
- **Zone principale** : l'outil actif. Pour le scanner : formulaire en haut, tableau des résultats au centre.
- **Panneau du bas, redimensionnable** : la liste des adresses gardées, visible quel que soit l'outil.
- **Barre d'état** : état de l'attachement, nombre de résultats, durée du dernier scan.

## 2. Style

- Thème **sombre par défaut**, thème clair disponible, **une seule couleur d'accent**.
- **Monospace** pour tout ce qui est technique (adresses, valeurs, octets), police normale ailleurs.
- **Animations courtes et discrètes** (apparition des panneaux, changement de valeur, case « geler ») avec les ressorts (`motion`) de Rune. On respecte le réglage système « réduire les animations ».
- **Surlignage des changements** : une valeur qui change est brièvement mise en évidence, comme un clignotement doux, pour voir d'un coup d'œil ce qui bouge.
- **Erreurs en notifications** (`Toast`), en français, claires, avec une action quand c'est possible (« Relancer en administrateur »). Jamais de message technique brut.
- **États vides soignés** : « Aucun processus attaché — choisissez-en un », « Lancez un premier scan »… Un écran vide ne doit jamais sembler cassé.

## 3. Réactivité

- **Rien de long ne bloque l'interface** : scan, recherche de pointeurs, énumération des régions tournent dans un thread de fond, avec barre de progression et bouton « Annuler ».
- **Rafraîchissement ≈ 10 fois par seconde** des valeurs visibles (résultats, adresses gardées) grâce aux valeurs « live » de Rune, sans reconstruire toute la vue.
- **Tableaux virtualisés** : seules les lignes visibles sont dessinées, même avec des millions de résultats.

## 4. Clavier

Tout est accessible au clavier, avec un **focus visible**.

| Raccourci | Action |
|---|---|
| `Ctrl+O` | Choisir un processus |
| `Entrée` | Lancer le scan / scan suivant |
| `Ctrl+N` | Nouveau scan |
| `Ctrl+Z` | Revenir au scan précédent |
| `Espace` | Geler / dégeler l'adresse sélectionnée |
| `Suppr` | Retirer l'adresse |
| `F2` | Renommer |

## 5. Vérification visuelle

Chaque écran important a une **scène** Rune alimentée par des données de démonstration (via `MockMemory`). Une scène se rend en image PNG **sans ouvrir de fenêtre**, avec les options `--snap` et `--scene` (et `--tree` pour voir l'arbre des composants). Cela permet de vérifier et de relire l'interface rapidement.

À la fin de chaque phase qui touche l'interface, on dépose les captures dans `docs/screens/` pour validation.

## 6. Check-list avant de livrer un écran

- [ ] Rendu correct en thème sombre **et** clair.
- [ ] État vide, état de chargement et état d'erreur conçus.
- [ ] Aucune opération longue sur le thread de l'interface.
- [ ] Navigable entièrement au clavier, focus visible.
- [ ] Animations discrètes, désactivables.
- [ ] Une scène de démonstration et une capture dans `docs/screens/`.
- [ ] Aucune logique métier dans la vue (elle est dans `crust-core`).
