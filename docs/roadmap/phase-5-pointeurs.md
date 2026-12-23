# Phase 5 — Pointeurs

**Statut :** ⏳ À faire.

## Objectif

Retrouver une valeur même après un redémarrage du programme, grâce à des chaînes de pointeurs partant d'un module. Deux volets : adresses « pointeur » dans la liste, et recherche automatique de chaînes.

## Tâches

### Adresse pointeur (`pointer.rs`, `table.rs`)
- [ ] Structure `PointerPath` : base (`module+offset` ou adresse brute) + liste de décalages.
- [ ] Résolution : lire le pointeur à chaque niveau, ajouter le décalage ; recalculée à chaque lecture.
- [ ] Gérer les erreurs de niveau (pointeur nul, zone illisible) en indiquant le niveau en cause.
- [ ] Adaptation à l'architecture (pointeurs 4 ou 8 octets).
- [ ] Sauvegarde JSON des adresses pointeur.
- [ ] Tests avec `MockMemory` : chaîne simple, chaîne à plusieurs niveaux, pointeur nul.

### Recherche de pointeurs
- [ ] Carte inverse « valeur de pointeur → adresses qui la contiennent » construite **une fois**.
- [ ] Remontée depuis la cible (BFS ou DFS) avec profondeur maximale (5 par défaut) et décalage maximal (`0x1000` par défaut).
- [ ] Ne garder que les chaînes qui partent d'un module statique.
- [ ] Exécution en tâche de fond avec progression et annulation.
- [ ] Limite de résultats et de mémoire utilisée.
- [ ] Filtrage après redémarrage : garder les chaînes qui pointent encore vers la bonne valeur.
- [ ] Tests avec `MockMemory` : graphe de pointeurs connu, résultats attendus, filtrage.
- [ ] CLI : commandes `ptrscan` et `ptrfilter` pour tester sans interface.

### Interface (`crust-gui`)
- [ ] Éditeur visuel de la chaîne : chaque niveau avec son adresse intermédiaire calculée, ajout/suppression de niveaux.
- [ ] `views/pointers.rs` : formulaire (cible, profondeur, décalage max), progression, `Annuler`.
- [ ] Table des chaînes trouvées (`module+offset → [+off1] → … → cible`), tri, copie.
- [ ] Action « Ajouter à la liste » et « Filtrer après redémarrage ».
- [ ] Scènes de démonstration et captures dans `docs/screens/`.

## Critère d'acceptation

Je trouve une chaîne de pointeurs vers la vie de `test-target` ; je relance `test-target` ; la chaîne pointe toujours vers la vie.

## Notions à apprendre

- **Pointeur** : valeur qui contient l'adresse d'une autre donnée.
- **Adresse statique** : adresse fixe par rapport à un module (`jeu.exe+0x1234`), contrairement au tas.
- **ASLR** : Windows déplace les modules à chaque lancement ; on utilise donc `module+offset`.
- **BFS / DFS** : parcours en largeur / en profondeur d'un graphe.
- **Carte inverse** : table qui permet de répondre vite à « qui pointe vers cette adresse ? ».

## Risques et points d'attention

- Explosion combinatoire : bornes strictes (profondeur, décalage, nombre de résultats) et annulation.
- Mémoire : la carte inverse d'un gros jeu peut être énorme ; surveiller l'usage.
- Les chaînes trouvées sont nombreuses : le filtrage après redémarrage est essentiel.
- `test-target` a la chaîne `Game → Player → champs` exprès pour ce test ; ses allocations sur le tas changent à chaque lancement.
