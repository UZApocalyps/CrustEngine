# Glossaire

Classé par ordre alphabétique.

**Accès refusé** — Erreur de Windows quand on n'a pas le droit d'ouvrir un processus. Solution fréquente : lancer l'outil en administrateur.

**AOB (Array Of Bytes)** — Motif d'octets à rechercher en mémoire, par exemple `48 8B ?? ?? 89 05`. Les `??` sont des jokers qui acceptent n'importe quel octet.

**Adresse** — Numéro qui désigne un octet dans la mémoire d'un processus. Chaque processus a son propre espace d'adresses.

**Alignement** — Une valeur de 4 octets est « alignée » si son adresse est un multiple de 4. Scanner seulement les adresses alignées est plus rapide et suffit presque toujours.

**Architecture (32/64 bits)** — Un processus 64 bits utilise des adresses sur 8 octets, un 32 bits sur 4 octets.

**Débogueur** — Programme qui s'attache à un autre pour observer son exécution et être prévenu de certains événements.

**Gel (freeze)** — Réécrire une valeur en boucle (toutes les 100 ms par défaut) pour l'empêcher de changer, par exemple garder la vie à 100.

**Handle** — « Poignée » : un nombre donné par Windows qui représente une ressource ouverte (ici un processus). Il faut le fermer après usage ; en Rust, c'est fait automatiquement par `Drop`.

**Module** — Fichier chargé dans un processus : le `.exe` lui-même et ses `.dll`. Chacun a une adresse de base et une taille.

**MockMemory** — Fausse mémoire en RAM, utilisée dans les tests et dans les scènes de démonstration pour ne pas dépendre d'un vrai processus.

**Offset (décalage)** — Distance en octets par rapport à un point de départ. `jeu.exe+0x1234` veut dire « 0x1234 octets après le début du module `jeu.exe` ».

**PID (Process ID)** — Numéro unique d'un processus en cours d'exécution. Il change à chaque lancement.

**Pointeur** — Valeur qui contient l'adresse d'une autre donnée. Une « chaîne de pointeurs » enchaîne plusieurs niveaux : `base → [+off1] → [+off2] → valeur`.

**Pointeur stable** — Chaîne de pointeurs partant d'un module (adresse statique) : elle retrouve la valeur même après un redémarrage du programme, contrairement à une adresse brute.

**Protection de page** — Droits d'une zone mémoire : lecture, écriture, exécution (R/W/X). Une page `PAGE_GUARD` déclenche une alerte au premier accès ; `PAGE_NOACCESS` est interdite d'accès. On les évite lors du scan.

**Processus** — Un programme en cours d'exécution, avec sa propre mémoire.

**Région mémoire** — Bloc contigu d'adresses qui partagent les mêmes propriétés (protection, état, type). On les énumère avec `VirtualQueryEx`.

**Registres de débogage (DR0–DR3)** — Registres du processeur qui peuvent surveiller jusqu'à 4 adresses et prévenir quand le programme y écrit ou y lit. Ils servent à répondre à « qu'est-ce qui écrit à cette adresse ? ».

**Rune** — Framework d'interface graphique natif en Rust utilisé pour CrustEngine (à ne pas confondre avec le langage de script du même nom ; pour les scripts, on utilise Rhai).

**Scan** — Parcours de la mémoire pour trouver les adresses qui contiennent une valeur donnée. Les **scans suivants** filtrent la liste précédente (valeur changée, diminuée…).

**Scène (Rune)** — Écran de démonstration avec des données factices, rendable en image PNG sans ouvrir de fenêtre.

**Snapshot** — Copie des régions mémoire à un instant donné, utilisée pour le scan « valeur inconnue » : on compare ensuite l'état actuel à cette copie.

**Toast** — Petite notification qui apparaît à l'écran (erreurs, confirmations).

**Valeur « live »** — Dans Rune, valeur rafraîchie régulièrement sans reconstruire toute la vue.

**Virtualisé (tableau)** — Tableau qui ne dessine que les lignes visibles, pour rester fluide avec des millions de lignes.

**WOW64** — Couche de Windows qui exécute des programmes 32 bits sur un Windows 64 bits. Lire un processus 32 bits demande quelques précautions (adresses sur 4 octets).
