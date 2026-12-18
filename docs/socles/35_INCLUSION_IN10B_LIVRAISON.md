# Socle 35 (inclusion) : lot IN10b — liste du professeur et convocations sur mobile, livraison

**Date :** 2026-12-10. **Branche :** `claude/project-thread-49czbi`, partie d'`ENT`. **Conception :** `35_INCLUSION_IN10A_CONCEPTION.md` (R1, Q1) et `35_INCLUSION_IN8B_SUITE_LIVRAISON.md` (routes). **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** implémenté et testé (cœurs et écrans Compose) ; écrans SwiftUI non compilés par la CI Linux ; **non validé sur appareil, pas prêt pilote**.

## Ce qui est livré (Android Kotlin et iOS Swift, miroirs)

| Besoin | Réalisation |
|---|---|
| Lever R1 de l'IN10a : le professeur n'a pas de liste de ses élèves à aménagement | Module **« Élèves à aménagement »** (`Module.ELEVES_AMENAGES` / `.elevesAmenages`), proposé au personnel qui porte l'action `amenagements.lire` ; appelle `GET /inclusion/mes-eleves-amenages`. Chaque ligne : nom, classe, libellés des mesures du catalogue (ni dispositif, ni diagnostic), « Lu » ou « À lire » ; résumé « n élèves dont vous n'avez pas pris connaissance » |
| Accusé de lecture depuis la liste | Bouton « Prendre connaissance » (ou « Relire ») = le bouton existant `BoutonAmenagements` : **confirmation avant** (l'ouverture vaut accusé, INC-164), `POST /inclusion/mesures/lecture`, puis la liste est relue une fois |
| Famille et élève : convocation aux réunions de suivi (INC-237) | Module **« Convocations »** (`Module.MES_CONVOCATIONS` / `.mesConvocations`) ; `GET /inclusion/mes-convocations` : nature, élève, jour et heure, lieu, statut (prévue, tenue, annulée), qualité du convoqué, **relevé codé des décisions** une fois la réunion diffusée (jamais le compte rendu) |
| Texte traduit | Si la langue de l'interface n'est pas le français et est bien formée (2 ou 3 lettres), l'appli ajoute `?langue=xx` ; le modèle traduit est affiché **seulement s'il porte bien cette langue**, avec la mention « Traduction indicative : seul le texte français fait foi ». Sans modèle validé, l'appli reste en français |

## Règles reprises de l'IN10a

- Santé indirecte : aucune lecture ne passe par le cache hors ligne (préfixe `/inclusion/`), rien dans les journaux, contenu masqué pendant une recopie d'écran (iOS) ; `FLAG_SECURE` déjà posé sur toute la fenêtre Android, boîtes de dialogue comprises.
- Aucun rafraîchissement automatique : la liste du professeur est tracée par élève côté serveur ; seule l'action « Prendre connaissance » la recharge.
- 403 et 404 se lisent « Aucun élève à aménagement » ou « Aucune convocation », sans dire si l'élève existe.
- Le serveur reste juge : le droit `amenagements.lire` ne sert qu'à afficher le module ; la portée est contrôlée élève par élève.

## Tests

- Kotlin : `InclusionIn10bTest` (7 : contrat JSON des deux routes, paramètre de langue, valeurs inconnues, chemins hors cache), `CapacitesTest` (modules par profil et par droit), `InclusionIn10bComposeTest` (liste, confirmation avant accusé, une seule relecture, refus 403, convocation avec relevé, état vide). Les tests de cœur passent en local (`gradle -Pscolia.coreSeulement=true :core:test`) ; les tests Compose tournent en CI Android.
- Swift : `InclusionIn10bTests` et `CapacitesTests` (miroirs). Non exécutés ici (pas de chaîne Swift dans l'environnement de code) : ils tournent en CI.

## Limites et suite

- Pas de lecture des avis des élèves ni de gestion des convocations sur mobile : web (D-003).
- Le personnel convoqué (professeur, AESH) lit sa convocation sur le web ; seuls la famille et l'élève ont le module « Convocations ».
- Famille : la route ne prend pas d'élève ; chaque ligne porte le nom de l'enfant concerné.
- Non validé sur appareil ; langue de la famille non enregistrée dans l'ENT : la langue d'interface du téléphone sert de choix.
