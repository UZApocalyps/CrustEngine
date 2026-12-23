# Palette et identité visuelle

CrustEngine : scanner de mémoire moderne pour Windows, écrit en Rust.
Concept : des **strates** (couches de mémoire / croûte) traversées par une **ligne de scan** cyan qui révèle une grille d'octets. Ambiance sombre, technique, rapide.

## Couleurs de marque

| Rôle | Hex | Usage |
|---|---|---|
| Accent (menthe électrique) | `#36f1cd` | Scan, focus, liens, éléments actifs |
| Accent profond | `#0fb5a8` | Bas de dégradé, survol, état pressé |
| Accent secondaire (cuivre) | `#b06a42` | Touche rare et discrète (rappel Rust), jamais en CTA |
| Cuivre profond | `#7a4528` | Bas de dégradé du cuivre |

## Thème sombre (par défaut)

| Rôle | Hex |
|---|---|
| Fond (page) | `#0b0b0d` (dégradé de marque `#1c1c1f` vers `#050506`) |
| Surface (panneaux) | `#141417` |
| Surface élevée (cartes, menus) | `#1c1c1f` |
| Bordure | `#2a2a30` |
| Bordure forte / liseré haut | `#3c3c43` |
| Texte | `#f2f2f4` |
| Texte atténué | `#9a9aa5` |
| Texte désactivé | `#5f5f69` |
| Accent | `#36f1cd` (texte sur accent : `#04120f`) |
| Accent secondaire | `#c8794a` |
| Succès | `#3ddc97` |
| Avertissement | `#f5b84a` |
| Erreur | `#ff5d6c` |
| Sélection | `#36f1cd` à 18 % d'opacité |

## Thème clair

| Rôle | Hex |
|---|---|
| Fond (page) | `#f6f7f8` |
| Surface (panneaux) | `#ffffff` |
| Surface élevée | `#eceef0` |
| Bordure | `#d8dbe0` |
| Bordure forte | `#b8bdc6` |
| Texte | `#16161a` |
| Texte atténué | `#5b5f6a` |
| Texte désactivé | `#9a9ea8` |
| Accent | `#0a8f85` (contraste suffisant sur blanc ; texte sur accent : `#ffffff`) |
| Accent secondaire | `#a85f36` |
| Succès | `#14804a` |
| Avertissement | `#a86400` |
| Erreur | `#c8283a` |
| Sélection | `#0a8f85` à 14 % d'opacité |

## Dégradés et effets

- Fond de marque : vertical `#1c1c1f` vers `#050506`.
- Accent : vertical `#36f1cd` vers `#0fb5a8`.
- Halo : radial `#36f1cd` à 16-35 % vers 0 %, jamais plus d'un halo par écran.
- Liseré lumineux : 1-2 px sur le bord haut, blanc à 35 % vers 0 % (ou cyan en dégradé horizontal).
- Rayons : 8 px (contrôles), 14 px (cartes), 24 px et plus (grands panneaux).

## Typographies

- Interface et logotype : `'Inter', 'Segoe UI', system-ui, sans-serif`.
- Nom : « Crust » en gras (800), « Engine » en poids normal (400) et couleur atténuée. Casse mixte, jamais en minuscules ni en capitales.
- Valeurs mémoire, adresses, hexadécimal : `'JetBrains Mono', 'Cascadia Mono', 'Consolas', monospace`, chiffres tabulaires.
- Échelle indicative : 12 / 13 / 14 (base) / 16 / 20 / 28 px.

## Fichiers

- `logo.svg` : pictogramme 512x512 avec fond propre (icône d'application).
- `logo-mono.svg` : une couleur (`currentColor`), pour très petites tailles, impression, tampon.
- `logo-wordmark.svg` : pictogramme + nom, pour fond sombre.
- `banner.svg` (1280x320) et `social-preview.svg` (1280x640) : README et aperçu GitHub.
- `preview/` : rendus PNG de contrôle.

## Règles d'usage du logo

- **Marge de protection** : au moins 1/8 de la largeur du pictogramme sur chaque côté.
- **Tailles minimales** : pictogramme 16 px (utiliser `logo-mono.svg` sous 24 px si le fond est clair ou chargé) ; logo horizontal 120 px de large.
- Le logo coloré se place sur fond sombre ou neutre. Sur fond clair, utiliser le pictogramme (il porte son propre fond) ou la version mono.
- Le nom seul s'écrit toujours « CrustEngine ».

**À éviter** : déformer ou faire pivoter le logo ; changer la couleur d'accent ; ajouter des ombres ou contours ; remplacer la ligne de scan par un autre symbole ; utiliser le cuivre comme couleur dominante ; placer le logo sur un fond cyan ou orange saturé ; écrire le nom en minuscules ou en deux mots.
