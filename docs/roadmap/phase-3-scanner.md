# Phase 3 — Scanner

**Statut :** ⏳ À faire.

## Objectif

Le cœur de l'outil : trouver une valeur en plusieurs scans successifs, garder des adresses, les modifier et les geler. Logique dans `crust-core`, interface dans `crust-gui`, commandes équivalentes dans la CLI.

## Tâches

### Valeurs et comparaisons (`value.rs`)
- [ ] Étendre `ValueType` : chaîne UTF-8, chaîne UTF-16, suite d'octets, option « tous les entiers ».
- [ ] Analyse de la saisie pour ces nouveaux types (avec tests).
- [ ] Comparaison des flottants avec tolérance (arrondi au nombre de décimales saisies).
- [ ] Types de comparaison : exact, entre deux valeurs (inclus), plus grand / plus petit que, inconnue, a augmenté, a diminué, a augmenté de N, a diminué de N, a changé, inchangée.

### Moteur de scan (`scan.rs`)
- [ ] Structures : `ScanOptions` (type, alignement, régions, plage d'adresses), `ScanResults`, `ScanSession`.
- [ ] Premier scan : lecture par blocs de 64 Kio avec chevauchement pour les valeurs à cheval sur deux blocs.
- [ ] Parallélisme par région avec `rayon`.
- [ ] Ignorer sans planter une région illisible ou disparue.
- [ ] Alignement par défaut sur la taille du type, option « non aligné ».
- [ ] Premier scan « valeur inconnue » : **snapshot** des régions, pas d'adresses une à une.
- [ ] Scans suivants : relire les adresses et filtrer ; création de la liste d'adresses à partir du snapshot.
- [ ] Historique des scans et `undo`.
- [ ] Progression et annulation (compteur atomique + drapeau d'annulation).
- [ ] Au-delà d'un seuil (≈ 50 millions de résultats), stockage dans un fichier temporaire.
- [ ] Tests avec `MockMemory` : chaque type de scan, valeur à cheval sur deux blocs, région qui disparaît, annulation.

### Gel et table (`freeze.rs`, `table.rs`)
- [ ] `freeze.rs` : thread de fond qui réécrit les valeurs gelées (100 ms par défaut, réglable), arrêt propre.
- [ ] `table.rs` : adresse gardée (description, adresse `module+offset` si possible, type, gelée ou non).
- [ ] Sauvegarde/chargement JSON avec `serde` + `serde_json`.
- [ ] Tests d'aller-retour JSON ; résolution `module+offset` avec modules simulés.

### CLI (mode interactif avec `rustyline`)
- [ ] Commandes `scan`, `next`, `results`, `add`, `set`, `freeze`, `unfreeze`, `list`, `save`, `load`, `undo`, `reset`.
- [ ] Test automatisé de bout en bout (script de commandes contre `test-target`).

### Interface (`crust-gui`)
- [ ] `views/scanner.rs` : formulaire (valeur, type, type de scan adapté au contexte, options repliables).
- [ ] Boutons « Premier scan », « Scan suivant », « Nouveau scan », « Annuler » ; barre de progression animée.
- [ ] Fil d'Ariane cliquable de l'historique (*Exact 100 → A diminué → …*).
- [ ] `widgets/results_table.rs` : tableau virtualisé (adresse `module+offset`, valeur actuelle, précédente, surlignage des changements).
- [ ] `views/saved_addresses.rs` : panneau du bas redimensionnable, case « geler » animée, description renommable (`F2`), valeur modifiable par double-clic.
- [ ] Double-clic ou glisser-déposer d'un résultat vers la liste des adresses gardées.
- [ ] Sauvegarde/chargement avec les dialogues de fichier natifs.
- [ ] Raccourcis : `Entrée`, `Ctrl+N`, `Ctrl+Z`, `Espace`, `Suppr`, `F2`.
- [ ] Scènes de démonstration et captures dans `docs/screens/`.

## Critère d'acceptation

À la souris, sur `test-target`, je retrouve la vie en 2 à 3 scans (valeur exacte puis « a diminué »), je la gèle à 100, je perds des PV et la valeur revient à 100. Même chose avec la vitesse (`f32`) en partant d'un scan « valeur inconnue ». L'interface reste fluide pendant tout le scan.

## Notions à apprendre

- **Scan par blocs** : on lit la mémoire par morceaux de 64 Kio plutôt qu'octet par octet, bien plus rapide.
- **Chevauchement de blocs** : une valeur peut commencer à la fin d'un bloc et finir dans le suivant.
- **`rayon`** : crate qui répartit un travail sur tous les cœurs du processeur.
- **Snapshot** : copie de la mémoire pour comparer plus tard.
- **Tolérance des flottants** : `1.5` ne se compare pas exactement, on arrondit.
- **Thread de fond et annulation** : un drapeau atomique que le scan consulte régulièrement.
- **Table virtualisée** (Rune) : ne dessine que les lignes visibles.
- **Dialogue de fichier natif** : ouvrir/enregistrer via la fenêtre standard de Windows.

## Risques et points d'attention

- Mémoire : un scan « inconnu » peut consommer plusieurs Gio ; prévoir un garde-fou et un message clair.
- Valeurs à cheval sur deux blocs : la source classique de bugs, à tester en priorité.
- Les flottants (`NaN`, tolérance) demandent des tests dédiés.
- Le gel écrit en continu : toujours pouvoir l'arrêter proprement (fermeture de l'appli, processus cible fermé).
- Aucune logique de scan dans `crust-gui`.
- Un processus qui se ferme pendant un scan doit produire un `Toast`, pas un plantage.
