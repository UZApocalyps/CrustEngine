# Phase 4 — Visionneuse mémoire

**Statut :** ⏳ À faire.

## Objectif

Voir et modifier la mémoire brute autour d'une adresse : vue hexadécimale virtualisée, inspection de l'octet sélectionné dans tous les types, accès depuis n'importe quelle adresse de l'interface.

## Tâches

### Logique (`crust-core`)
- [ ] Fonction de lecture d'une fenêtre mémoire (page autour d'une adresse) tolérante aux zones illisibles (octets « inconnus » `??`).
- [ ] Fonction d'interprétation : octets -> `i8` … `f64`, chaîne, little-endian.
- [ ] Tests avec `MockMemory` : lecture à cheval sur deux régions, zone non mappée, interprétation de valeurs connues.

### Interface (`crust-gui`)
- [ ] `widgets/hex_view.rs` : colonnes adresse / octets / texte ASCII, police monospace.
- [ ] Défilement fluide et virtualisé (adresses sur plusieurs Gio sans tout charger).
- [ ] Rafraîchissement ≈ 10 fois par seconde ; octets modifiés surlignés brièvement.
- [ ] Sélection (clic, flèches, plage) et surbrillance de l'octet correspondant dans la colonne texte.
- [ ] Édition au clavier : taper deux chiffres hexa, écriture immédiate, annulation par `Échap`.
- [ ] Barre « Aller à l'adresse » (accepte `module+offset`).
- [ ] `views/memory.rs` : panneau d'inspection avec tous les types (`i8` … `f64`, chaîne) et bouton « Ajouter à la liste ».
- [ ] Menu contextuel (clic droit) « Afficher en mémoire » sur toute adresse (résultats, adresses gardées, modules, régions).
- [ ] Entrée « Mémoire » dans la barre latérale.
- [ ] Scènes de démonstration (`MockMemory`) et captures dans `docs/screens/`.

## Critère d'acceptation

Depuis une adresse gardée (la vie de `test-target`), « Afficher en mémoire » ouvre la vue hexa sur la bonne adresse ; modifier un octet à la main change la valeur dans `test-target` ; les octets qui bougent clignotent.

## Notions à apprendre

- **Little-endian** : sur x86, l'octet de poids faible est stocké en premier (`100` = `64 00 00 00`).
- **Hexadécimal** : base 16, notation compacte des octets (`00` à `FF`).
- **Menu contextuel** (Rune) : menu au clic droit.
- **Défilement virtualisé** : on dessine seulement la fenêtre visible, même sur un espace gigantesque.
- **Focus clavier** : savoir quel élément reçoit les touches.

## Risques et points d'attention

- Toutes les adresses ne sont pas lisibles : afficher `??` plutôt qu'une erreur.
- Le rafraîchissement 10 fois par seconde doit lire un seul bloc par image, pas octet par octet.
- Écrire dans une zone en lecture seule échoue : message clair (`Toast`).
- Éviter de dupliquer la logique d'interprétation de `value.rs` : la réutiliser.
