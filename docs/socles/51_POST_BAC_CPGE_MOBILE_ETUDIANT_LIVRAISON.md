# Socle 51, PBA4 : CPGE sur mobile, côté étudiant et colleur (Android et iOS)

Complète « Mes colles » (`51_POST_BAC_COLLES_MOBILE_LIVRAISON.md`, colleur, saisie des notes du jour). Hors CFA et apprentis (écartés) ; le BTS mobile est livré ailleurs.

## Constat (faits)
* Colleur : la saisie de colle (colles du jour, trinôme, note ou absent, appréciation) existait sur Android et iOS. Il ne pouvait voir que le jour courant.
* Étudiant : **rien** sur mobile, et **aucune route serveur** : toutes les routes `/postbac/cpge/*` exigent `postbac.cpge` ou `cpge.colles`.

## Livré (implémenté ; tests écrits ; **interfaces Compose et SwiftUI non compilées ici**)
* **Serveur** : `GET /postbac/cpge/mon-colloscope?depuis=` (`ent-api/src/postbac.rs`, `ent-db` `cpge_mon_colloscope`). Pas de droit de catalogue : le compte de l'étudiant est lié à l'élève (`ent_eleve_compte`, même principe que `mon-calendrier`) ; un compte sans élève ou sans trinôme reçoit un colloscope vide. Rend les colles du trinôme **d'un colloscope publié** (prévues, faites, reportées avec leur motif, annulées), colleur, salle, **sa propre note et son appréciation** (colles faites seulement), les noms de ses camarades de trinôme et ses crédits de l'année. Jamais la note d'un autre membre du trinôme. Par défaut, 14 jours avant aujourd'hui.
* **Étudiant (profil élève)**, module « Mon colloscope » (ordre 191, avant les notifications) : crédits, trinôme, prochaine colle, colles par jour. Lecture seule, aucun cache hors ligne.
* **Colleur** : « Mes colles » navigue maintenant jour par jour (veille, aujourd'hui, lendemain) au lieu du seul jour courant ; le serveur acceptait déjà `?jour=`.
* Fichiers : `core/.../MonColloscope.kt`, `app/.../ecrans/MonColloscope.kt`, `ScolIACore/MonColloscope.swift`, `ScolIAUI/MonColloscope.swift`, tests `MonColloscopeTest.kt` et `MonColloscopeTests.swift`, fixture `contrat/mobile/cpge/mon_colloscope.json`, route ajoutée à `contrat/mobile/routes.d/colles.txt`, test d'intégration `ent-db` `cpge_mon_colloscope_etudiant_voit_ses_colles_sa_note_et_ses_credits_jamais_ceux_des_autres` (base labo).

## Vérifié ici / non vérifié
* Vérifié : `cargo check` d'`ent-api` ; tests Kotlin `:core:test` (MonColloscope, ColleCpge, registre, caractérisation des espaces : l'empreinte ne change pas, module neuf).
* Non vérifié ici : modules Compose `:app` et Swift (pas de SDK Android ni de Swift dans ce conteneur), test `ent-db` sur PostgreSQL. Premier verdict : CI `mobile-android`, `mobile-ios-coeur`, tests labo.

## Limites (recommandations, non faites)
* Le report d'une colle, le colloscope complet de la promotion et les heures de colle restent sur le web (D-003). Un colleur ne voit pas encore son planning à la semaine : seulement jour par jour.
* Les crédits sont affichés tels qu'attribués par l'instance ; aucun calcul sur mobile.
* Pas de notification quand une colle est reportée (le module de notifications pourrait s'y brancher).
