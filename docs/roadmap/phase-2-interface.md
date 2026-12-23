# Phase 2 — Fondations de l'interface (Rune)

**Statut :** ⏳ À faire (démarre après validation de la phase 1).

## Objectif

Créer l'application `crust-gui` avec Rune : fenêtre, thème, disposition générale, choix du processus, vues Modules et Régions, lecture/écriture d'une adresse en direct. À la fin, le scénario de la phase 1 se fait entièrement à la souris.

## Tâches

### Mise en place
- [ ] Créer `crates/crust-gui` et l'ajouter au workspace.
- [ ] Ajouter les dépendances Rune (`rune`, `rune-kit`) avec la **même URL git et la même `rev`** (épinglée sur la branche `dev`, ex. `080b627`).
- [ ] `main.rs` : ouvrir une fenêtre vide, gérer les options `--snap`, `--scene`, `--tree`.
- [ ] `app.rs` : état global (processus attaché, vue active), messages, canal vers les tâches de fond.
- [ ] `theme.rs` : palette sombre et claire, couleur d'accent, typographie (monospace + normale), espacements, durées d'animation.
- [ ] Respecter le réglage système « réduire les animations ».

### Disposition générale
- [ ] `views/shell.rs` : barre latérale, zone principale, panneau du bas redimensionnable (vide pour l'instant), barre d'état.
- [ ] Barre latérale : bloc « processus attaché » (nom, icône, PID, 32/64 bits, bouton « Changer »), navigation (seuls les outils existants apparaissent).
- [ ] Barre d'état : état d'attachement, messages courts.

### Choix du processus
- [ ] `views/process_picker.rs` : dialogue (`Dialog`) avec liste (`Table`), champ de recherche (`TextInput`) à filtre instantané.
- [ ] Colonnes : icône, nom, PID, architecture ; tri par colonne ; bouton de rafraîchissement.
- [ ] Ouvrir le processus via `crust-core` dans un thread de fond ; afficher l'attente.
- [ ] Erreur d'accès refusé : `Toast` avec l'action « Relancer en administrateur ».

### Vues Modules et Régions
- [ ] `views/modules.rs` : tableau triable et filtrable (nom, base, taille, chemin).
- [ ] `views/regions.rs` : tableau triable et filtrable ; options (inscriptibles / exécutables / image / mapped / private) avec `SegmentedControl` ou cases à cocher.
- [ ] Énumération des régions en tâche de fond.

### Lire / écrire une adresse
- [ ] `views/memory_rw.rs` : champ adresse, `Select` du type, valeur affichée en direct (≈ 10 fois par seconde), champ pour modifier et bouton « Écrire ».
- [ ] Surlignage bref quand la valeur change.
- [ ] `widgets/editable_value.rs` : composant « valeur éditable » réutilisable (sera servi par la phase 3).

### Finitions
- [ ] Notifications d'erreur en français ; états vides (« Aucun processus attaché — choisissez-en un »).
- [ ] Raccourcis de base : `Ctrl+O` (choisir un processus), `Échap` (fermer un dialogue), focus visible partout.
- [ ] Scènes de démonstration avec `MockMemory` (sélecteur, modules, régions, lecture/écriture, état vide, erreur).
- [ ] Captures PNG dans `docs/screens/`.

### Tests
- [ ] Tests de la logique d'état (`app.rs`) sans fenêtre.
- [ ] Filtre/tri des listes testés unitairement (fonctions pures).
- [ ] Rendu des scènes en `--snap` sans plantage.

## Critère d'acceptation

Le scénario de la phase 1 fonctionne entièrement à la souris dans l'interface (choisir `test-target`, lire la vie, la mettre à 999), et les captures des écrans conviennent à l'auteur.

## Notions à apprendre

- **Vue** (Rune) : fonction qui décrit l'écran à partir de l'état.
- **État et messages** : l'état est modifié seulement en réponse à des messages (clic, résultat d'une tâche).
- **Valeur « live »** : valeur rafraîchie régulièrement sans reconstruire la vue.
- **Scène** : écran de démonstration avec données factices, rendable en PNG.
- **`motion`** : ressorts d'animation de Rune.
- **Thread de fond + canal** : une tâche longue envoie son résultat à l'interface par messages.
- **Icône d'un processus** : extraite du `.exe` via l'API Windows (si nécessaire, dans `platform/windows.rs`).

## Risques et points d'attention

- Rune est en **pré-version** : on épingle une révision et on ne la change que volontairement.
- Aucune logique de scan ou d'accès mémoire dans les vues : tout passe par `crust-core`.
- Ne jamais bloquer le thread d'interface (liste des processus, régions).
- Extraction des icônes : peut demander du `unsafe` ; il doit rester dans `crust-core::platform::windows`.
- Les noms exacts des composants `rune-kit` sont à vérifier dans la révision épinglée.
