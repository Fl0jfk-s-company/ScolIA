# Socle 38, lots EX0 et EX13 (version allégée) : export Notanet corrigé, résultats officiels et diplômes — livraison

Conception : `38_EXAMENS.md` §2.2 (XD1 à XD4), §13.5 ; EXA-340, 341, 344 à 346 ; R-EX25, CEX-41, CEX-42, CEX-44.

## EX0 : l'export « Notanet »
Côté serveur, EX0 était déjà acquis (lot X0 du socle 9 : route `/exports/officiels/notanet-travail`, fichier `export-notanet-travail.csv`, en-tête `X-Ent-Export: travail-non-transmis`, notes publiées seulement et sans recalcul sur 20, accès tracé). Ce lot corrige ce qui restait : l'**ancienne interface JavaScript** affichait encore « Notanet » et « Notes brevet » sur ses boutons et ses compteurs. Les libellés disent maintenant « Notes de travail (non officiel) », sans toucher à la logique.

## EX13 : ce qui est fait
**Migration 2772** : `ent_exa_resultat_officiel`, `ent_exa_diplome` (RLS, gardes SQL, aucune colonne JSON).
- **Rapatriement** (EXA-340) : saisie ou tableur, par lot de 1 à 1000 lignes ; un élève se désigne par son **INE** (identifiant actif du socle 2) ou son identifiant. Décision (admis, ajourné, second groupe, admis après second groupe, absent), mention (réservée aux admis), moyenne sur 20 si communiquée. Les lignes invalides sont **rejetées une à une** avec leur rang et leur motif ; un INE inconnu n'est jamais un élève créé (CEX-41). Rejouable tant que le résultat n'est pas publié.
- **Publication** (EXA-341, R-EX25) : à l'élève et aux titulaires d'un élève **mineur** **à partir de la date nationale** du calendrier (`resultats_dnb` pour le brevet, `resultats_bac` pour le baccalauréat), celle de l'**année scolaire du résultat** : la date d'une année passée n'ouvre pas la session suivante ; une date appartient à la **dernière année commencée** ce jour-là, même si cette année est finie (année close début juillet, résultats le 8) ; un résultat daté du futur bloque la publication ; avant, refusée (CEX-42). L'écran web demande confirmation (examen, session, nombre). Rejouable. Une fois publié, un résultat ne se corrige plus (garde SQL), **sauf le second groupe** (décision finale, visible aussitôt, donc jamais datée du futur : ligne rejetée et garde SQL) ; la publication ne se défait pas ; rien ne se supprime. Lors d'une **fusion de fiches**, les résultats (et leurs diplômes) suivent l'élève conservé (`TABLES_ELEVE`, exception de la garde SQL sous `ent_fusion_en_cours()`).
- **Diplômes** (EXA-344 à 346) : réception en lot des diplômes des admis **publiés** (un ajourné n'en a pas, même par accès direct), remise **une seule fois** (main propre, cérémonie, courrier, mandataire **nommé**, CEX-44), liste des non retirés.
- **Mes résultats** : résultats **publiés** seulement. L'élève lit les siens ; un titulaire ne lit que ceux d'un enfant **mineur non émancipé** (CEX-39, même règle qu'EX12) dont le lien actif ouvre les notes (`peut_voir_notes`).
- Événements `examens.resultat_officiel`, `resultats.publies`, `diplomes.remis`.

**Routes** : 7 (`/examens/resultats` GET, `/examens/resultats/lot`, `/examens/resultats/publication`, `/examens/mes-resultats`, `/examens/diplomes` GET, `/examens/diplomes/reception`, `/examens/diplomes/{id}/remise`). **Droits** : `examens.session_gerer` (direction, secrétariat) ; « mes résultats » pour l'élève et le parent.

## Choix par défaut (D-069)
1. Seuls le brevet (`brevet`, `dnb`) et le baccalauréat (`bac`, `bac_*`) ont une date nationale ; tout autre code est refusé à la publication.
2. Le jour de la date nationale suffit : son **heure n'est pas contrôlée**.
3. Les parents d'un élève majeur ou émancipé ne lisent pas ses résultats ; le partage volontaire par l'élève (CEX-39) n'existe pas encore.
4. Non fait : signature de la remise et mandat signé (socle 7), report vers le dossier (2), le socle 37 et le 47, import dans un format officiel (D-2, bloqué), liste des invités à la cérémonie et opposition des familles (EX15, R-EX29).
5. **Écrans web et mobile** : non livrés ici. Le module web des examens est dans la PR 517 (non versée), et y ajouter mes écrans maintenant créerait des conflits ; ils suivent après son versement.
6. **EX8 complet** : la PR 365 porte les copies, l'anonymat et la répartition (sans notes). Reste, avec le socle 21, l'évaluation commune, les statistiques et l'écart contrôle continu / épreuve.

## Vérifications locales
Test `ent-db` EX13 (droits, lot invalide, rejets ligne à ligne, correction avant publication, refus avant la date nationale et sans date, publication rejouable, famille limitée à son enfant, second groupe, gardes SQL, diplômes, mandataire, ajourné sans diplôme), registre des données, conservation, extrait personne, RLS, couverture des migrations, garde « aucun jour UTC » verts sur PostgreSQL 16 ; clippy `-D warnings` propre sur `ent-db` et `ent-api`. Le test de séparation d'`ent-api` n'est pas compilé en local (mémoire) : la CI le rejoue.

## Reprise sur ENT, écrans web (EX13) et lot EX18

- Cette livraison reprend la PR 531 (brouillon) sur ENT ; les conflits d'enregistrement (modules, routes, registre des données, tableau des migrations) sont résolus en gardant les deux côtés. La migration 2772 reste placée après 2766 dans `migrate.rs` (numéro sous 6429, `MIGRATION_TAG` inchangé).
- **Écrans web** : `/web/examens/resultats` (personnel : choix de l'examen et de la session, résultats, import d'un fichier collé « INE ; décision ; mention ; moyenne » avec les lignes refusées dites une à une, publication aux familles refusée par le serveur avant la date nationale, diplômes : réception et remise tracée, mandataire nommé) et `/web/examens/mes-resultats` (élève et responsables d'un mineur, résultats publiés seulement, choix de l'enfant). Aucun résultat n'est « transmis » ni « reçu » de l'administration (EX17 bloqué, R-EX22). Client `ent-web-api/src/examens_resultats.rs`, logique pure testée dans `modules/examens_resultats/modele.rs`.
- **EX18 (RLS)** : aucune migration. Les 60 tables `ent_exa_*` des migrations 2760 à 2775 sont déjà posées sous RLS par `ent_rls_poser` (vérifié table par table à la lecture des migrations). Le test `tests_examens_ex18` (feature `labo`, rôle non propriétaire en mode strict) lit la liste des tables dans les migrations 2760 à 2778, exige qu'elle égale celle de la base et contienne les 60 tables nommées dans le test (une nouvelle table s'ajoute sans changer de total), vérifie pour chacune RLS activée et forcée, politique `ent_rls_etablissement`, lecture 0 ligne sous un établissement inconnu ou sans contexte, et prouve sur `ent_exa_indisponibilite` que lecture, UPDATE et DELETE sans filtre n'atteignent que l'établissement du contexte et que l'écriture croisée est refusée (`42501`). Les numéros 2776 et 2777 restent réservés (aucune table ne les utilise).
- **Vérifié en local** : fmt, clippy `-D warnings` du web (toutes cibles) et de la bibliothèque d'`ent-db` et d'`ent-api`, 1237 tests web verts. **Non vérifié** : cibles de tests d'`ent-db` et d'`ent-api` (mémoire du conteneur), wasm32 : CI.
- **Hors lot** : mobile « mes résultats » (lecture seule, à ajouter au module « Examens » existant), indicateur « réussite » du tableau de bord d'EX16.

## Mobile « Mes résultats » (Android et iOS)

- Section **Résultats** ajoutée au module mobile « Examens » existant (lecture seule, aucun cache hors ligne) : `GET /examens/mes-resultats`, filtré par enfant côté appli (le serveur ne renvoie que les résultats **publiés**, R-EX25). Aucun calcul : décision, mention et moyenne (si communiquée) sont affichées telles que le serveur les donne.
- Le module est désormais déclaré pour la famille **et** l'élève (comme Cantine et Sorties). L'élève voit ses convocations et ses résultats ; certifications et cérémonie restent réservées à la famille. L'empreinte `espaces_fnv.txt` ne change pas (module non historique).
- Fichiers : `android/core/.../Examens.kt`, `android/app/.../ecrans/Examens.kt`, `ios/Sources/ScolIACore/Examens.swift`, `ios/Sources/ScolIAUI/Examens.swift` et leurs tests.
- **Non vérifié en local** : les builds Android et iOS (dépôt Google Maven refusé, pas de Swift). Premier verdict : CI `mobile-android` et `mobile-ios-coeur`.
