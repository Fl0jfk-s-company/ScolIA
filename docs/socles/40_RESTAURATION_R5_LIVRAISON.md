# Socle 40, lot R5 (menus) : plats, allergènes, menus versionnés (livraison, deux premières tranches)

**Date :** 2026-12-05. **Conception :** `docs/socles/40_RESTAURATION.md` §11.1, §20.7. **Migrations :** 2808, 2809. Dépend de R0 et R1 (versés). Aucun écran.

| Élément | Livré |
|---|---|
| Plats (2808) | catalogue des plats (catégorie, végétarien, origine de la viande, de saison, actif), **14 allergènes** par plat (`present`, `traces`, `absent`, `non_renseigne` ; un plat neuf est entièrement « non renseigné »), labels (bio, label rouge, AOP, IGP, pêche durable, fait maison). |
| R-RS20 | un plat dont un allergène est « non renseigné » **bloque la publication** du menu qui le contient ; le blocage nomme plat et allergènes. |
| Menus (2809) | menu par service et par jour, **versions** brouillon, publié, remplacé ; options A, B, végétarien, défaut ; une version publiée est **figée par déclencheur**, jamais supprimée ; modifier un menu publié crée une version avec un **motif codé obligatoire** (rupture, livraison, erreur, autre) et la phrase fixe « produit en rupture ». |
| R-RS21 | l'absence de choix végétarien dans la semaine (lundi à dimanche) est un **avertissement** à la publication, jamais un blocage. |
| Lecture | `menu_publie_lire` : ce que voient familles et affichage (plats, options, allergènes présents ou en traces, labels), sans donnée personnelle. Registre des versions : `menu_versions_lister_for_actor`. |
| Droit | `repas.gerer` existant (aucune action nouvelle). |

## Reste du lot R5 (non fait)
Routes API et écrans, événements `restauration.menu_publie`, duplication d'une semaine, indicateur des fréquences sur 20 repas, import du prestataire, reprise de `ent_menu_cantine` (074) vers les plats, droit dédié `restauration.menus`.

## Tests
`domain-eleve` `repas_plats` (7) et `repas_menus` (5) ; `ent-db` `tests_restauration_r5` (2) et `tests_restauration_r5_menus` (3, base locale).

## Compteurs (règle 28)
Tables avec RLS **+ 7** (plat, plat_allergene, plat_label, menu, menu_version, menu_option, menu_ligne), registre des données **+ 9** (dont 2 référentiels globaux), liste de `migrate.rs` **+ 2**.
