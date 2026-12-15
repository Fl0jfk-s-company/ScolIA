# Socle 2 (élève) : lot E10 — fiche élève allégée sur mobile, livraison

**Date :** 2026-12-10. **Branche :** `claude/project-thread-49czbi`, partie d'`ENT`. **Conception :** `02_ELEVE.md` §14 (« Mobile ») et §15 (E10). **Migration :** aucune ; **aucune route serveur ajoutée** (E8 et E9a déjà versées). **Statut :** implémenté et testé (cœurs et écrans Compose) ; écrans SwiftUI non compilés par la CI Linux ; **non validé sur appareil, pas prêt pilote**.

## Ce qui est livré (Android Kotlin et iOS Swift, miroirs)

Module **« Élèves »** (`Module.ELEVES` / `.eleves`), proposé au personnel qui porte l'action `eleves.annuaire` (la portée reste jugée par le serveur : un professeur ne voit que ses classes).

| Besoin | Réalisation |
|---|---|
| Recherche | `GET /eleves/liste?q=&limite=30&decalage=` ; zone « Nom ou prénom » (2 caractères au moins, ou vide), bouton « Rechercher » (pas de requête à chaque frappe), pages « Précédents / Suivants », résumé « 30 sur 75 : précisez la recherche » |
| Fiche allégée | `GET /eleves/{id}` : classe, situation (inscrit, préinscrit, sorti), régime, site |
| Pastilles autorisées | `GET /eleves/{id}/synthese` : pastilles visibles de ce lecteur (alerte, attention, information), avec échéance « jusqu'au … » ; les tuiles (écrans du web) ne sont pas reprises |

## Minimisation (D-003, conception §14)

- **Jamais l'état civil complet ni les identifiants** : `EleveAllege` n'a aucun champ pour l'INE, le sexe, la date de naissance, le badge, le MEF, la sortie ni le redoublement. Même si le serveur les rendait à ce lecteur, l'appli ne les décode pas (un test le vérifie sur les deux plateformes).
- Le serveur reste juge : élève hors portée ou protégé = 404, lu « Information non disponible » (même message pour 403 et 404, sans dire si l'élève existe) ; pastilles filtrées par droits.
- Aucune lecture ne passe par le cache hors ligne ; aucun rafraîchissement automatique.

## Tests

- Kotlin : `FicheEleveTest` (5 : contrat JSON des trois routes, encodage de la recherche, minimisation, ordre des pastilles, pagination), `CapacitesTest`, `FicheEleveComposeTest` (recherche puis fiche, absence de l'INE et de la naissance à l'écran, refus 404). Les tests de cœur passent en local ; Compose tourne en CI Android.
- Swift : `FicheEleveTests` et `CapacitesTests` (miroirs, minimisation par réflexion).

## Limites et suite

- **Photo non portée** : le trombinoscope exige une URL pré-signée par `GET /eleves/{id}/photos` et un affichage d'image protégé ; lot suivant (E10b).
- Contacts d'urgence (socle 4) et actions du jour (appel, signaler) depuis la fiche : à brancher quand les routes du socle 4 seront versées.
- Famille et élève : identité en lecture sur mobile non portée (le portail E9f web existe).
