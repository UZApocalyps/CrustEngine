# Phase 7 — Scripts (optionnel)

**Statut :** ⏳ À faire (optionnelle).

## Objectif

Automatiser avec des scripts Rhai : lire/écrire de la mémoire, chercher des motifs, activer des fonctions, avec un éditeur intégré à l'interface.

On utilise **Rhai** et non le langage de script « rune », pour ne pas confondre avec le framework d'interface Rune.

## Tâches

### Moteur de script (`crust-core`)
- [ ] Module `script.rs` : moteur Rhai avec limites (nombre d'opérations, profondeur) pour éviter les boucles infinies.
- [ ] Fonctions exposées : `read_i32(addr)`, `write_i32(addr, v)`, autres types (`u8` … `f64`), `aob_scan(pattern)`, `module_base(name)`, `sleep(ms)`, `log(msg)`.
- [ ] Les scripts passent par le trait `ProcessMemory` (donc testables avec `MockMemory`).
- [ ] Exécution dans un thread de fond, avec annulation.
- [ ] Erreurs de script avec ligne et message en français.
- [ ] Tests : scripts d'exemple contre `MockMemory`.

### Intégration à la table
- [ ] `table.rs` : scripts nommés dans la table JSON (activables/désactivables).
- [ ] Activer = lancer, désactiver = arrêter proprement.
- [ ] Tests d'aller-retour JSON.

### Interface
- [ ] `views/scripts.rs` : liste des scripts avec interrupteur d'activation.
- [ ] Éditeur de code de `rune-kit` : coloration, numéros de ligne, sauvegarde.
- [ ] Console de sortie (`log`, erreurs).
- [ ] Raccourci pour lancer/arrêter un script.
- [ ] Scènes de démonstration et captures dans `docs/screens/`.

### CLI
- [ ] Commande `crust run script.rhai --target <PID|NOM>`.

## Critère d'acceptation

Un script Rhai qui gèle la vie de `test-target` à 100 s'active et se désactive depuis l'interface, est sauvegardé dans la table, et se recharge correctement.

## Notions à apprendre

- **Rhai** : petit langage de script pour Rust, simple à embarquer.
- **Fonction native exposée** : fonction Rust que le script peut appeler.
- **Limites du moteur** : protection contre un script qui ne finit jamais.
- **Composant éditeur de code** (`rune-kit`) : zone de texte avec coloration.

## Risques et points d'attention

- Un script a un pouvoir d'écriture mémoire : ne charger que des scripts de confiance, et le dire dans l'interface.
- Une boucle infinie ne doit jamais bloquer l'interface.
- Garder l'API de script petite et stable : elle devient un contrat.
- Phase optionnelle : ne la lancer qu'après validation des précédentes.
