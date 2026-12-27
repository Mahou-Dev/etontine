# Design system « Ronde »

Code : `mobile/lib/core/design`. **Rendu jamais vérifié sur appareil** : à valider au premier build.

## Idée

La tontine est un cercle. La *ronde* (une place par membre ; pleine = réglée, barre = en retard,
contour or = bénéficiaire) est la signature visuelle, sur l'écran d'accueil de bienvenue, la
tontine et chaque tour. Le reste reste sobre : fond ivoire, un seul bloc vert foncé par écran pour
l'information principale, des lignes plutôt que des cartes répétées, aucune animation décorative.

## Jetons (`tokens.dart`)

- Couleurs : forêt `#123D32`, or `#D6A84B` (accent, jamais en texte sur fond clair), ivoire
  `#F7F5EF`, blanc, anthracite `#252D2A` ; sémantiques succès, alerte, danger, information.
- Typographie : Bricolage Grotesque (titres, montants, chiffres tabulaires), Figtree (texte).
  Polices embarquées, licence OFL.
- Espacements : grille de 4 pt (4, 8, 12, 16, 24, 32, 48), marge de page 20.
- Rayons : 8, 14, 24, pastille. Une seule ombre.
- Icônes : Material, variantes arrondies et contour.

## Composants (`components.dart`, `ronde.dart`)

`AppButton` (quatre variantes, attente, double appui bloqué, erreur sous le bouton), `Panel`,
`ItemRow`, `Monogram`, `StatusBadge`, `Notice`, `OfflineBanner`, `Money`, `Figure`, `KeyValue`,
`SectionTitle`, `ChoicePills`, `FieldLabel`, `EmptyState`, `ErrorState`, `Skeleton`, confirmation,
feuille modale, saisie de texte, `Ronde`. Navigation basse dans `presentation/shell.dart`.

## Accessibilité et petits écrans

Cibles de 48 px, statut toujours écrit (jamais la couleur seule), libellés pour lecteur d'écran sur
la ronde et les boutons à icône, montants réduits plutôt que tronqués, conception pour 360 px.
Textes regroupés dans `core/strings.dart` et `domain/labels.dart` (français seul pour l'instant).
