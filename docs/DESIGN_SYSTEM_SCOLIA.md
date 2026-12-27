# Design system ScolIA « Académie »

Statut : couleurs et mesures (étape 1) appliquées à `ui.css`, relevées sur les planches Fondations et Survols. §4 et §6 seront précisés après lecture des planches Signature et Logos. Ce document remplace la direction « Apple » décrite dans l'en-tête de `ent-rust/web/crates/ent-web-ui/style/ui.css` ; `DESIGN_SYSTEM.md` reste le document de méthode (composants, états, accessibilité).

Fichier de styles partagé : `ent-rust/web/crates/ent-web-ui/style/ui.css`. Toute valeur visuelle passe par un jeton (`--c-*`, `--rayon-*`, `--font-*`) ; aucun composant ne code une couleur en dur.

## 1. Couleurs

| Rôle | Nom | Valeur |
|---|---|---|
| Fond | Marbre | `#F3F0E8` page, `#F6F3EC` marbre de Carrare, `#FFFFFF` albâtre |
| Encre, texte et surfaces sombres | Basalte | `#1E2024` (survol `#2B2E33`), texte secondaire « pierre » `#5A564C` |
| Accent principal (actions, liens, focus) | Lapis-lazuli | `#23397A` (liens, sélection) |
| Filets d'ornement, détails de marque | Or | `#A9843F`, filet `#9A7634 → #F3E2AE → #B08A43` ; ornement seul, jamais du texte |
| Tout ce qui vient de l'IA | Bronze | `#7A5C30` (fond doux `#F4EDE1`, bord `#D9C6A3`) |
| Présent | Vert de Vérone | `#3F6B45` |
| Absent, danger | Terre de Sienne | `#8A3B1E` |
| Retard, attention | Ocre | `#8A5A00` |
| Justifié | Pourpre de Tyr | `#6B2D5C` |

Règles : un seul accent (lapis) ; l'or n'est jamais un fond de texte ; le bronze est réservé à l'IA et signale son origine ; contraste texte ≥ 4,5:1 (AA) vérifié pour chaque paire ; un état (présent, absent, retard, justifié) n'est jamais porté par la couleur seule, toujours avec un libellé ou une forme.

## 2. Polices

| Usage | Police | Licence |
|---|---|---|
| Titres | Cormorant Garamond (provisoire, en attendant la vérification de la licence de Michelangelus) | OFL |
| Capitales d'inscription, étiquettes | Cinzel | OFL |
| Interface, tableaux, champs | Inter | OFL |
| Textes longs | Source Serif 4 | OFL |

Toutes les polices sont **auto-hébergées** (fichiers `woff2` servis par notre serveur, `font-display: swap`, sous-ensemble latin), aucun appel à Google Fonts. Chaque fichier garde sa licence à côté.

## 3. Formes et surfaces

- Coins : **4 px** partout (`--rayon: 4px`). Seules exceptions : pastilles rondes et avatars.
- **Filets fins** (1 px) à la place des ombres : séparation par `border`, jamais par `box-shadow` décoratif. Le seul `box-shadow` toléré est l'anneau de focus.
- Espacements : base 4 px, inchangée.

## 4. La règle « ScolIA »

*(Formulation exacte à reprendre de la maquette.)* Le nom du produit s'écrit toujours « ScolIA », avec « IA » mis en évidence (bronze, voir §1). Ne jamais écrire « Scolia » ni « SCOLIA » dans l'interface.

## 5. Interactions

- **« La pierre se polit »** : au survol, la surface s'éclaircit légèrement et un filet or apparaît, sans déplacement ni ombre. Transition courte (≤ 180 ms, `opacity` et couleur), neutralisée si `prefers-reduced-motion`.
- Appui : retour immédiat, sans animation sur les gestes répétés.
- Focus visible : anneau lapis, jamais supprimé.

## 6. Coche signature

Une coche à trait fin, tracée à la main, utilisée pour présent, validé, coché. Fournie en SVG (`ent-rust/web/assets/marque/coche.svg`) et comme masque CSS pour les cases et interrupteurs. *(Tracé à reprendre de la maquette.)*

## 7. Images de marque

Le S, le logo complet, la veine d'or, la coche et la grue : fichiers SVG dans le projet, `currentColor` quand c'est possible.

## 8. Plan de mise en œuvre

1. Couleurs et mesures (`ui.css`)
2. Polices auto-hébergées
3. Images de marque
4. Composants (boutons, champs, coche, losanges, interrupteurs, onglets, menus, modales, notifications, chargements, pages d'erreur)
5. Écrans : Connexion, Accueil, Appel
6. Applications natives (SwiftUI, Kotlin)

Chaque étape : capture de l'application comparée à la maquette avant de passer à la suivante.

## 9. Points ouverts

- Licence de Michelangelus : à vérifier (lien attendu). Cormorant Garamond reste en place.
- La phrase sur Thésée et Ariane (page 404 de la maquette) est une création de ScolIA : elle ne doit porter aucune attribution.

Filets : veine `#CFC8B8` (champs, boutons), `#E0DACD` (cartes, tableaux). Une variante sombre provisoire (basalte) reste dans `ui.css`, à affiner.

## 10. Attentes longues : la grue

Planche « Chargements » : au-delà de 2 s (ouverture, import, génération de bulletins), la grue à poulies hisse un bloc de marbre, avec une phrase qui dit ce qui se passe et une citation. Composant web `ChargementLong` (`ent-web-ui`) : squelette immédiat, grue après 2 s en CSS seul, immobile si « mouvement réduit ». Employé sur l'accueil, l'import SIECLE, l'import STS et la génération des bulletins. Mobile : la planche prévoit des engrenages, pas encore faits.

## 11. Recueil de citations

17 citations dans `ent-rust/web/crates/ent-web-ui/src/citations.rs`, chacune avec auteur, référence dans l'œuvre et adresse de la page consultée le 26/12/2026. Traductions françaises faites par ScolIA : à relire par un professeur de lettres avant la mise en service. Sources de second rang (sites de citations) pour certaines : à recouper avec une édition critique. Toute nouvelle citation exige une source vérifiable.

## 12. Polices des applis

Android (`app/src/main/res/font`) et iOS (`Sources/ScolIAUI/Polices`) : Inter (interface), Cormorant Garamond (titres), Source Serif 4 et Cinzel (embarquées, emploi à étendre). Toutes sous **SIL Open Font License 1.1** ; textes de licence dans `assets/licences` (Android) et à côté des fichiers (iOS). Les `.ttf` sont les `.woff2` du web décompressés (sous-ensemble latin) : le « ᵉ » retombe sur la police du système.

## 13. Écrans Accueil et Appel : écarts avec les maquettes (26/12)

Repris : surtitres, titre avec fin en italique, veine d'or ; accueil enseignant (prochain cours, « Appels du jour », « Séances du jour ») ; appel (compteurs présents, absents, retards, non saisis, « Marquer les non-saisis présents », numéros, ↑ ↓, Ctrl ou ⌘ + Entrée).

Non repris, faute de donnée ou de fonction côté serveur : prénom dans « Bonjour, Claire. » (la session n'a que l'adresse), semaine A/B, chapitre du cours, carte « ScolIA propose », colonne « 5 derniers appels », précision par élève, « Enregistrer le brouillon », liste « À faire » à cocher.
