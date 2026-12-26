# Socle 34 santé, lot S2a « mouvements et registre » : livraison

**Date :** 2026-11-30. **Branche :** `sante-s2` (locale), sur S1 (`claude/sante-s1`, 2a572bd2b, lui-même sur ENT). **Statut :** implémenté et testé en local (labo PostgreSQL), à relire par Florian ; **pas prêt pilote** (aucun écran Leptos ; N-1 suppose l'avis écrit réel du DPO, Q-S2).
**Conception de référence :** `34_SANTE.md` §10.1, §14.2, §22, §30.1, §30.2, §30.6, §30.7 ; SAN-120 à 129, 134 à 136, 301, 302, 318 ; R-S9, R-S35, R-S43, R-S50 ; CS-14, CS-17, CS-18, CS-63, CS-65.

## Plage de migrations retenue (S2)

La plage d'extension du socle 34 (720–721) est épuisée. À la demande du coordinateur (« trois numéros contigus au-dessus du plus haut numéro utilisé »), S2 prend **6410–6412** : plus haut numéro utilisé sur ENT et sur les branches distantes = 3808 ; 3809–3999 relèvent des plages des socles 8 et 9 ; 6410–6412 sont dans la plage « 3000 + 100 × socle » du socle 34 (6400–6499), dans sa **réserve 6410–6489** (6402–6409 restent aux lots S2 à S9 de la conception). Vérifiés libres sur ENT et sur toutes les branches distantes le 2026-11-30. **S2a = 6410**, S2b = 6411, S2c = 6412. Conséquence : **`MIGRATION_TAG` passe à `6410_sante_s2a_mouvements`** (plus haut numéro du répertoire).

## Principe

En N-1, l'infirmerie tient un **registre des mouvements et urgences** sans motif, sans soin et sans texte libre : qui, quand (heure déclarée et heure de saisie), d'où (envoyé, venu seul, premiers secours), comment c'est fini, quelles mesures de premiers secours (codes). Le contenu de soins attend le cabinet HDS (N-2). Les faits ne se réécrivent jamais : une erreur se corrige par une entrée liée (R-S9), avec défense en base. L'appel du socle 12 voit l'élève « à l'infirmerie » (ou en « autre activité » pour un mouvement confidentiel), donc ni absence ni avis à la famille.

## Ce qui est livré

| Besoin | Livré |
|---|---|
| N-0 (R-S35) | Envoi, arrivée, premiers secours refusés en N-0 avec la consigne du statut neutre ; aucune ligne de santé. |
| Infirmerie fermée (CS-14, CS-63) | Fermeture déclarée (absence, poste vacant, formation, sortie scolaire, autre), par l'infirmière du cercle ou la direction ; datée, sans chevauchement, rouverte une fois. **Fermée aussi sans soignant en fonction au cercle.** Envoi refusé avec la consigne d'urgence (15 / 112, vie scolaire). |
| Envoi (SAN-120, 302) | Professeur (ses classes et groupes) ou vie scolaire ; case « urgent » ; un seul mouvement ouvert par élève (index unique). |
| Arrivée (SAN-121, 301, 318) | Infirmier ou remplaçante **du cercle** ; envoyé ou venu seul ; heure déclarée (48 h au plus en arrière, jamais future), heure de saisie gardée, « saisie différée » affichée ; contexte journée, nuit d'internat, sortie ; **confidentiel** (R-S50). |
| Appel (socle 12, CS-65) | En journée, situation « localisation » publiée le jour même : `infirmerie`, ou `autre_activite` (libellé « autre activité », sans lieu) si confidentiel ; terminée à l'issue, annulée avec le mouvement ; appels ouverts rafraîchis. |
| Repos (SAN-124) | 5 à 120 minutes, renouvelable tant que l'élève est présent. |
| Issue (SAN-122, 123, 127, 136) | Retour en classe (billet lu par l'envoyeur), secours appelés (15, 18, 112, 114 ; heure d'appel, puis heure d'arrivée des secours une fois), parti sans autorisation (**à rechercher** dans la vue de la vie scolaire, sans lieu, même confidentiel), jamais arrivé. Une fois. Domicile, transport par la famille, internat : refusés ici, ils passent par la remise contrôlée (S2b). |
| Premiers secours (SAN-125, 126, R-S43) | Vie scolaire (`sante.premiers_secours`), infirmerie fermée ou la nuit, ou en sortie ; **codes de mesures** seulement (repos allongé, froid, pansement, lavage, surveillance, PLS, sucre, appel 15, appel famille, appel infirmière) ; issue immédiate ; validés une fois par l'infirmière. Refusés en journée quand l'infirmerie est ouverte. |
| Corrections (R-S9) | Heure d'arrivée, heure d'issue, annulation : entrée liée en ajout seul, motif d'une ligne (10 à 300 caractères), heures cohérentes, 30 jours au plus ; le fait d'origine reste ; la situation de l'appel suit. |
| File de l'infirmerie (SAN-302) | En route (prioritaires d'abord), présents (confidentiels compris), premiers secours à valider (30 jours). |
| Vie scolaire, direction (SAN-128) | Présents (sans motif, repos signalé), en route, à rechercher ; **mouvements confidentiels exclus** ; filtrés par la portée de l'acteur. |
| Billet de retour (SAN-123) | L'envoyeur voit ses envois du jour : en route, pris en charge, retour en classe (heure), jamais arrivé ; jamais de motif ; confidentiel ou autre issue = « pris en charge ». |
| Registre (SAN-134, 135) | Par jour, période (un an au plus) ou élève ; infirmier, remplaçante ou médecin **du cercle** ; corrections et annulations visibles. **Export CSV** pour l'inspection (empreinte SHA-256, cellules neutralisées contre les formules). |
| Traces (R-S8) | File, registre, export, vue de la vie scolaire, suivi des envois : tracés avant d'être servis (catégories `mouvements`, `registre`, `registre_export`). |
| Défense en base | Déclencheurs : identité et envoi figés ; arrivée, contexte et confidentialité posés une fois ; issue, secours, validation, annulation une fois ; annulation seulement après une correction ; aucun effacement ; corrections et mesures en ajout seul ; fermeture : seule la réouverture se pose. |

## Droits (catalogue D-017, `Action::TOUTES` 302 → 307)

| Droit | Par défaut | Portées admises |
|---|---|---|
| `sante.envoyer` | Professeur (mes classes, mes groupes), vie scolaire (établissement) | établissement, classes, groupes, désignés, périmètre, sites |
| `sante.registre.saisir` ★ | Infirmerie (membre du cercle, contrôlé par le service) | établissement |
| `sante.registre.lire` ★ | Infirmerie (infirmier, remplaçante, médecin du cercle) | établissement |
| `sante.premiers_secours` | Vie scolaire | établissement |
| `sante.mouvements.lire` | Vie scolaire, direction | comme `sante.envoyer` |

## Routes (`ent-api/src/sante_s2.rs`, gardées par le module en N-0)

`GET /sante/infirmerie/etat`, `POST /sante/infirmerie/fermetures`, `POST /sante/infirmerie/fermetures/{id}/reouverture`, `GET|POST /sante/mouvements/envois`, `POST /sante/mouvements/arrivees`, `POST /sante/mouvements/premiers-secours`, `GET /sante/mouvements/file`, `GET /sante/mouvements/vie-scolaire`, `POST /sante/mouvements/{id}/repos`, `/issue`, `/secours-arrives`, `/validation`, `/corrections`, `GET /sante/registre`, `GET /sante/registre/export` (CSV, `no-store`, en-tête `x-empreinte-sha256`).

## Données (migration 6410)

`ent_san_fermeture`, `ent_san_mouvement`, `ent_san_mouvement_correction`, `ent_san_mouvement_mesure` : `etablissement_id` non nul, clés composites, aucune cascade, RLS (`ent_rls_poser`, **+4**), registre des données (+4, santé et export pour les trois tables du registre), fusion : `ent_san_mouvement` **reste** sur la fiche. Journal des accès : catégories `registre`, `registre_export`, `mouvements` (contrainte élargie, `NOT VALID`). Aucune colonne JSON ni tableau.

## Tests

- `ent-db/src/sante_s2.rs` (sans base) : heure déclarée bornée, mesures par codes, CSV, listes alignées sur la migration.
- `ent-db/src/tests_sante_s2.rs` (labo) : `s2a_n0_infirmerie_fermee_et_premiers_secours`, `s2a_envoi_arrivee_appel_repos_retour`, `s2a_confidentiel_secours_depart_et_corrections`, `s2a_registre_export_et_traces`.
- Compteurs réalignés : `tests_rls.rs` (+4), `CATEGORIES_ACCES` (15), garde R-S32 (le service `sante_s2.rs` est permis), test des positions du catalogue, inventaire des sources de routes (95).

## Choix prudents, à confirmer (D-069)

1. **Pas de mouvement sans soignant** : sans infirmier ni remplaçante en fonction, l'infirmerie est fermée ; le référent PAI ne tient pas de registre (R-S43).
2. Saisie différée : 48 heures ; correction d'heure : 30 jours ; repos : 120 minutes au plus.
3. La **confidentialité se décide à l'arrivée** et ne se lève plus ; un élève confidentiel parti sans autorisation est tout de même signalé « à rechercher », sans lieu (la sécurité prime, sans révéler l'infirmerie).
4. Premiers secours : issue immédiate (retour en classe par défaut) ; pas de mouvement ouvert côté vie scolaire.
5. La direction voit « qui est à l'infirmerie » sans motif (SAN-128) ; elle ne lit pas le registre.
6. L'alerte « parti sans autorisation » est une liste de la vue de la vie scolaire ; l'avis U3 interne poussé viendra avec le socle 8.

## Ce qui reste hors du lot

1. **S2b** (6411) : appeler la famille, « merci de rappeler l'infirmerie », remise contrôlée avec les interdictions, absence des séances restantes, sortie, élève majeur, interne.
2. **S2c** (6412) : consignes v2, fiche d'urgence v2, protocoles, trousses.
3. **MIG-7** : reprise des passages hérités (`ent_infirmerie_passage`) dans le registre et vues de compatibilité ; l'UI historique continue d'écrire l'ancienne table.
4. Urgence en classe (SAN-308), déclaration d'accident (SAN-137), événements de l'outbox (`sante.arrivee`, `sante.issue`…), écrans Leptos et mobile.

## Registre des accidents d'élèves (proposé, 2026-12-26)

Livré ensuite (SAN-137, migration 6991). Choix proposés, à confirmer à la démo : la vie scolaire et la direction lisent et saisissent, car ce sont elles qui déclarent à l'assurance ; ces droits réutilisent ceux des mouvements (`sante.mouvements.lire`, `sante.premiers_secours`, `sante.module.gerer`). Des droits propres au registre des accidents restent à créer si un établissement veut les séparer. Toute correction ajoute une version, rien n'est effacé.

## Contre-revue indépendante (2026-11-30)

Relecture indépendante ciblée sécurité et correction, sans accès au raisonnement de l'auteur. Aucun contournement d'autorisation, aucune fuite inter-établissement, aucun trou du journal d'accès. Constats et suites :

| # | Constat | Suite |
|---|---|---|
| 1 | « Mes envois » révélait le retour en classe (et son heure) d'un mouvement **confidentiel** (R-S50). | **Corrigé** : statut « pris en charge », aucune heure. Test `s2a_contre_revue_…`. |
| 2 | Un envoi jamais clos bloquait l'élève, y compris les **premiers secours** quand l'infirmerie est fermée. | **Corrigé** : un envoi d'un jour passé, jamais arrivé, est clos « jamais arrivé » par le système (sans auteur, à l'heure de l'envoi) avant tout nouvel envoi ou premiers secours. La contrainte d'issue admet l'auteur vide pour ce seul cas. Un mouvement **arrivé** n'est jamais clos d'office. Testé. |
| 3 | Issue saisie entre l'arrivée corrigée et l'arrivée brute : la contrainte SQL (colonne brute) échouait. | **Corrigé** : l'ordre arrivée → issue se vérifie au service sur les heures effectives ; la clause brute est retirée de 6410 (non versée). Testé. |
| 4 | Export d'inspection tronqué en silence à 5 000 lignes. | **Corrigé** : au-delà, refus « réduisez la période » (registre et export). |
| 5 | La situation neutre d'un mouvement confidentiel portait un lien vers le mouvement et l'auteur. | **Corrigé** : ni `origine_ref_*` ni `cree_par` pour « autre activité ». Testé. |
| 6 | Neutralisation CSV sans la tabulation en tête. | **Corrigé** (`\t`, `＝`). |
| 7 | Traces « mouvements » de la vie scolaire, de la file et de « mes envois » sans élève. | **Assumé en N-1** (lecture de listes du jour, sans motif) ; à revoir avec le DPO. |
| 8 | Registre filtré sur l'heure brute, pas corrigée. | **Assumé** : le registre range un mouvement au jour de sa saisie d'origine ; la correction reste visible sur la ligne. |
| 9 | Commentaire : les premiers secours publiaient une situation à l'appel. | **Commentaire corrigé** : ils sont clos à la saisie, aucune situation. |
| 10 | Tests sensibles à l'heure réelle ; pas de test « professeur hors de ses classes ». | En file (le contrôle de portée est vérifié dans le code par la contre-revue). |
