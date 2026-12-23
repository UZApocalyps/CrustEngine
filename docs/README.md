# Documentation de CrustEngine

Point de départ pour comprendre et faire avancer le projet. La [spécification](../SPEC.md) fait foi ; ces pages la détaillent.

## Comprendre le projet

| Page | Pour quoi faire |
|---|---|
| [Architecture](architecture.md) | Comment le code est organisé (crates, trait `ProcessMemory`, règle `unsafe`, flux de données). |
| [Guide d'interface](interface.md) | Principes de conception de l'interface Rune. |
| [Glossaire](glossaire.md) | Les mots techniques (handle, PID, AOB, WOW64…) expliqués simplement. |

## Feuille de route

On avance phase par phase, avec une validation à la fin de chacune.

1. [Phase 1 — Accès au processus](roadmap/phase-1-acces-processus.md) (terminée, en attente de validation)
2. [Phase 2 — Fondations de l'interface](roadmap/phase-2-interface.md)
3. [Phase 3 — Scanner](roadmap/phase-3-scanner.md)
4. [Phase 4 — Visionneuse mémoire](roadmap/phase-4-visionneuse-memoire.md)
5. [Phase 5 — Pointeurs](roadmap/phase-5-pointeurs.md)
6. [Phase 6 — Outils avancés](roadmap/phase-6-outils-avances.md)
7. [Phase 7 — Scripts](roadmap/phase-7-scripts.md)

## Contribuer

Voir [CONTRIBUTING.md](../CONTRIBUTING.md).

## Captures d'écran

Les captures des écrans de l'interface seront déposées dans `docs/screens/` à la fin de chaque phase qui touche l'interface.
