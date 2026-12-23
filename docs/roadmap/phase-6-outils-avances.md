# Phase 6 — Outils avancés

**Statut :** ⏳ À faire.

## Objectif

Quatre outils pour aller plus loin en rétro-ingénierie : scan AOB, désassembleur, « Qu'est-ce qui écrit à cette adresse ? » et patch de code.

## Tâches

### Scan AOB (`aob.rs`)
- [ ] Analyse du motif (`48 8B ?? ?? 89 05`) en octets + masque ; erreurs claires sur un motif invalide.
- [ ] Recherche dans toutes les régions lisibles ou limitée à un module ; lecture par blocs avec chevauchement.
- [ ] Parallélisme (`rayon`), progression, annulation.
- [ ] Tests avec `MockMemory` : jokers, motif à cheval sur deux blocs, aucun résultat.
- [ ] Interface : champ motif, choix du module, table de résultats, « Afficher en mémoire » / « Désassembler ici ».

### Désassembleur (`iced-x86`)
- [ ] Module `disasm.rs` dans `crust-core` : décoder N instructions depuis une adresse (syntaxe Intel), en 32 ou 64 bits.
- [ ] Gérer les octets illisibles et les instructions invalides.
- [ ] Détection des cibles de saut/appel pour la navigation.
- [ ] Tests : séquences d'octets connues -> texte attendu.
- [ ] Interface : `views/disassembler.rs`, coloration syntaxique (mnémonique, registres, nombres, adresses), suivre un saut, retour arrière (historique), défilement virtualisé.

### « Qu'est-ce qui écrit à cette adresse ? »
- [ ] Module `debug.rs` : s'attacher (`DebugActiveProcess`), boucle `WaitForDebugEvent` dans un thread dédié.
- [ ] Poser DR0–DR3 sur **tous** les threads (`GetThreadContext` / `SetThreadContext`), gérer les nouveaux threads.
- [ ] Sur chaque exception de point d'arrêt matériel : relever l'instruction fautive et les registres, compter les accès, puis reprendre (`ContinueDebugEvent`).
- [ ] Détachement propre : effacer les registres, `DebugActiveProcessStop`, sans faire planter la cible.
- [ ] Types d'accès : écriture, lecture/écriture ; tailles 1, 2, 4, 8 octets.
- [ ] Interface : liste des instructions avec compteur mis à jour en direct, bouton « Arrêter », « Désassembler ici ».
- [ ] Tests manuels documentés sur `test-target` (la partie API n'est pas testable avec `MockMemory`).

### Patch de code
- [ ] Remplacer des instructions par des NOP (`0x90`) avec `VirtualProtectEx` puis restauration de la protection.
- [ ] Sauvegarder les octets d'origine pour pouvoir restaurer.
- [ ] Interface : bouton « NOP » depuis le désassembleur ou la liste des écritures, indicateur « patché », bouton « Restaurer ».
- [ ] Tests : calcul des octets de remplacement et de restauration avec `MockMemory`.

### Transversal
- [ ] Scènes de démonstration et captures dans `docs/screens/`.

## Critère d'acceptation

Sur `test-target` : trouver par AOB une instruction connue, voir dans le désassembleur le code autour de l'écriture de la vie, identifier avec « Qu'est-ce qui écrit… ? » l'instruction qui la modifie, la remplacer par des NOP (la vie ne baisse plus), puis restaurer.

## Notions à apprendre

- **Jokers (`??`)** : octets qu'on accepte quels qu'ils soient dans un motif.
- **Désassembler** : transformer des octets en instructions lisibles.
- **Registres de débogage (DR0–DR3)** : le processeur surveille jusqu'à 4 adresses.
- **Débogueur Windows** : `DebugActiveProcess` + `WaitForDebugEvent` : Windows nous prévient des exceptions de la cible.
- **Contexte de thread** : copie des registres d'un thread, qu'on peut lire et modifier.
- **`VirtualProtectEx`** : change les droits d'une région (nécessaire pour écrire dans du code).
- **NOP** : instruction « ne rien faire » (`0x90`).

## Risques et points d'attention

- Un débogueur mal détaché peut laisser la cible gelée ou la faire fermer : toujours nettoyer.
- Attacher un débogueur peut échouer sur des processus protégés ; ne pas chercher à contourner.
- Un NOP sur une instruction multi-octets doit couvrir exactement sa longueur.
- Code qui se modifie ou est recompilé à la volée : le patch peut disparaître.
- Du nouveau code `unsafe` : le garder dans `platform/windows.rs` (ou un sous-module de `platform/`).
