# Rôles et droits paramétrables (D-017)

Statut : conception validée dans son principe par Florian le 2026-11-05 ; étape R1 faite ; R2 « domaines sensibles » et R2 « domaines de gestion » implémentées et testées en local (2026-11-05), réunies sur la branche d'intégration `ent-integration-lot3`.

## Principe
ScolIA fournit une **coquille sécurisée** : le catalogue des actions, les portées, les garde-fous et le contrôle côté serveur. L'établissement paramètre l'intérieur : ses rôles, les actions cochées et leur portée, l'attribution aux personnes, ses groupes et ateliers.

## Modèle
- **Action** (catalogue fixe, code Rust `ent_auth::Action`, identifiant stable texte, ex. `notes.lire`) : ce qu'une personne peut faire. Le serveur vérifie chaque action ; aucune action ne peut être inventée par un établissement.
- **Portée** (`ent_auth::Portee`) : sur quoi l'action s'applique.
  - `etablissement` : tout l'établissement ;
  - `mes_classes` : élèves que la personne suit par l'enseignement (référentiel `enseigne_a`, EDT, remplacement en cours) ;
  - `mes_groupes` : élèves des groupes et ateliers dont la personne est **responsable** ;
  - `designes` : élèves de classes ou groupes désignés dans le rôle ;
  - `moi` : la personne elle-même (actions sur son propre compte).
- **Rôle** (`ent_role`) : nom libre choisi par l'établissement + ensemble de droits `(action, portée, cibles désignées)` (`ent_role_droit`). Modèles fournis par ScolIA, copiables et modifiables.
- **Attribution** (`ent_role_attribution`) : une personne peut avoir **plusieurs rôles** dans un établissement ; ses droits sont l'**union** de leurs droits. Attribution datée (début, fin facultative).
- **Groupes et ateliers** : créés par l'établissement dans le référentiel (`ent_groupe`) ; responsables désignés (`ent_groupe_responsable`).
- **Profil de base** (`ent_membership.role`, existant) : type de compte et modèle par défaut. Sans rôle attribué, une personne garde exactement les droits de son profil actuel (bascule sans changement de comportement).

## Garde-fous (non paramétrables)
1. **Familles et élèves hors rôles libres** : un responsable ou un élève ne reçoit jamais de rôle paramétrable ; ses droits viennent du lien légal et des droits cochés sur la fiche (`ent_eleve_lien`).
2. **Pas d'escalade** : pour créer, modifier ou attribuer un rôle, il faut l'action `roles.gerer`, et chaque droit accordé doit être couvert par les droits de l'acteur (même action, portée au moins aussi large). Seul le profil Admin échappe à cette règle.
3. **Administrateur indélébile** : au moins un compte au profil Admin par établissement ; les droits de gestion des rôles et de la sécurité ne peuvent pas être retirés au profil Admin.
4. **Actions réservées** : les actions de sécurité (`securite.politique`, `roles.gerer`) n'acceptent que la portée `etablissement`.
5. **Journal** : création, modification, suppression, attribution et retrait de rôle sont journalisés (acteur réel, avant/après).
6. **Effet immédiat** : les droits sont lus à chaque requête (pas copiés dans la session).
7. **Isolation** : rôles, attributions et groupes portent `etablissement_id` ; aucun rôle ne traverse les établissements.

## Étapes
- **R1 (fait)** : catalogue, portées, tables, modèles par défaut équivalents à l'existant, moteur `autoriser(acteur, action, cible)`, API d'administration (catalogue, rôles, attributions, responsables de groupes), anti-escalade, journal ; branchement des **lectures et écritures par élève** déjà restreintes au socle 1 (notes, saisie, compétences, absences et vie scolaire, dossier, journal, messagerie, listes VS). Un rôle « Professeur de théâtre » avec `absences.lire` portée `mes_groupes` ouvre alors la vie scolaire des élèves de l'atelier.
- **R2 (domaines sensibles et domaines de gestion : implémentés + testés en local)** — voir les deux catalogues R2 ci-dessous. Reste de R2 : migration des autres contrôles (`can_*` d'`ent-auth/src/roles.rs` et `role_can_*` de `service.rs`) vers `autoriser` ; le profil de base ne sert plus que de modèle ; écrans d'administration Leptos.

## Catalogue R2 : domaines sensibles (implémenté, testé en local)
Toutes ces actions sont portées par élève (établissement, mes classes, mes groupes, désignés) sauf `audit.lire` (établissement seul). Le modèle par défaut de chaque profil reproduit **exactement** l'ancien `Role::can_*` (test `r2_modele_identique_aux_capacites_historiques` : profil × action).

| Action | Ce qu'elle ouvre | Profils qui l'ont par défaut (établissement) |
|---|---|---|
| `sante.lire` | fiche santé, PAI (et pièces), passages, résumé PDF | Admin, Direction, Infirmerie |
| `sante.saisir` | saisie fiche, PAI, ordonnance, passages | Admin, Direction, Infirmerie |
| `psy.lire` | dossier, entretiens, rendez-vous, courrier d'orientation | Admin, Direction, Psy |
| `psy.saisir` | saisie dossier, entretiens, rendez-vous, envoi du courrier | Admin, Direction, Psy |
| `documents.deposer` | dépôt dans tous les tiroirs | Admin, Direction, Administratif |
| `documents.lire` | lecture sans grant (hors tiroir santé réservé) | Admin, Direction, Administratif |
| `documents.lire_sante` | lecture des documents de confidentialité « santé » sans grant | Admin, Direction, Administratif, Infirmerie |
| `documents.gerer_droits` | demandes d'accès (grants) : liste et décision | Admin, Direction, Administratif |
| `sanctions.prononcer` | sanctions (prononcer, annuler), commissions, soldes de points | Admin, Direction, Administratif, Cpe |
| `incidents.declarer` | déclarer un incident | Admin, Direction, Administratif, Cpe, **Prof (tout l'établissement, comportement historique)** |
| `audit.lire` | journal d'audit, dont les consultations sensibles | Admin, Direction, Administratif |

Règles :
- Contrôle **par élève** (`autoriser_eleve`) pour toute action sur un élève ; `a_action_etablissement` pour les actions sans élève (créer une commission, lister les commissions, journal d'audit) ; `eleves_autorises` pour filtrer les listes du jour (passages, entretiens, rendez-vous, grants en attente, dossiers de commission).
- Les routes ne font plus qu'un **pré-filtre** `EntSession::require_action` (au moins une portée) ; le service refait le contrôle précis. Les `require_saisir_infirmerie|psy|sanctions` et `require_declarer_incident` figés par profil sont supprimés.
- Les règles relationnelles des **familles** (lien légal, droits cochés, signalement à la famille, vues réduites) et des élèves sont inchangées. Les données de santé et psy restent tracées (`tracer_acces_sensible`, domaine `consultation`) avec l'acteur réel.
- Lire n'implique pas saisir (`sante.lire` ≠ `sante.saisir`, `psy.lire` ≠ `psy.saisir`). Un rôle ne peut accorder que ce que l'acteur couvre (anti-escalade) : une CPE avec `roles.gerer` ne peut pas donner `sante.*`, `psy.*`, `audit.lire` ni `documents.lire`.

### Limites et points ouverts R2
- Les profils sans moteur d'identité (seed, labo) gardent `list_grants_pending_for_actor`, `list_commissions_for_actor` et `list_dossiers_commission_for_actor` : ils ne regardent que le modèle du profil de base. Les routes utilisent les variantes `*_pour_acteur`.
- Non basculés par R2 sensibles : référentiels VS (`role_can_manage_vs_referentiels`), dispenses, alertes CPE (restent figés par profil). Sorties, conseils de classe et documents à signer sont basculés par R2 « domaines de gestion » (catalogue ci-dessous).
- `incidents.declarer` du profil Prof reste à portée « établissement » pour ne rien changer ; resserrer vers « mes classes » est une décision produit à prendre.
- Les écrans d'administration Leptos des rôles restent à faire.

## Catalogue R2 : domaines de gestion (implémenté, testé en local)
Toutes ces actions n'admettent que la portée `etablissement` (les contrôles d'origine portaient sur l'établissement entier ; une portée par élève sera ajoutée avec les écrans, jamais implicitement). Colonne « Profils » = modèle par défaut = droits historiques exacts (Admin = `admin`, Dir = `direction`, Adm = `administratif`).

| Action | Libellé | Profils par défaut | Remplace |
|---|---|---|---|
| `facturation.gerer` | Créer, émettre, encaisser, prélever | Admin, Dir, Compta (**F0, FD-27** : retiré par défaut à l'Administratif, attribuable par rôle) | `can_manage_facturation` (écritures) |
| `facturation.lire` | Consulter factures, mandats, rappels, TVA, quotient | Admin, Dir, Adm, Compta (`facturation.gerer` l'inclut) ; toute consultation nominative est journalisée (F0, R-F36) | `can_lire_facturation` (lectures) |
| `bourses.gerer` | Affecter et trancher les bourses | Admin, Dir, Compta (**F0, FD-27** : retiré par défaut à l'Administratif) | `can_manage_bourses` |
| `edt.gerer` | Exceptions, import, calendrier A/B, contraintes | Admin, Dir, Adm, CPE | `can_manage_edt` |
| `annonces.publier` | Publier des annonces | Admin, Dir, Adm, CPE | `can_publier_annonces` |
| `repas.gerer` | Activités, grilles, dispenses, menus | Admin, Dir, Adm, Compta | `can_manage_repas` |
| `repas.scanner` | Scanner les badges de cantine | Admin, Dir, Adm, Compta, CPE | `can_scan_repas` |
| `internat.gerer` | Chambres, affectations, présence, suivis | Admin, Dir, Adm, CPE | `can_gerer_internat` |
| `sorties.gerer` | Règles, autorisations, demandes exceptionnelles | Admin, Dir, Adm, CPE | `can_gerer_sorties` |
| `sorties.controler` | Contrôle au portail | Admin, Dir, Adm, CPE | `can_controle_sortie` |
| `eleves.gerer` | Élèves, foyers, liens, comptes, inscriptions | Admin, Dir, Adm | `can_manage_eleves` |
| `matieres.gerer` | Matières et compétences | Admin, Dir, Adm | `can_manage_matieres` |
| `conseils.gerer` | Conseils de classe, dossiers, mentions | Admin, Dir, Adm, CPE, Prof | `can_gerer_conseil_classe` |
| `docs_a_signer.publier` | Publier et annuler les documents à signer | Admin, Dir, Adm, CPE | `can_publier_docs_a_signer` |

### Mécanisme R2
- **Source unique** : `PgEnt::peut_etablissement(role, action)` (`ent-db/src/droits_ctx.rs`). Les anciens `role_can_*` de `service.rs` en sont des façades ; les `require_*` d'`ent-api/src/auth.rs` les appellent : une seule règle, pas de double contrôle route/service.
- **Contexte par requête** : le middleware `auth::contexte_droits` charge une fois les droits effectifs (`droits_effectifs` : modèle du profil ∪ rôles attribués actifs, lus en base → effet immédiat) et exécute le handler dans ce contexte (`tokio::task_local`).
- **Repli sûr** : sans contexte (test direct, tâche détachée) ou si le profil du contexte diffère du profil passé, on retombe sur le modèle par défaut du profil = droits historiques ; on n'obtient jamais plus que le profil par oubli.
- **Anti-escalade** : inchangée (actions identiques, portée au moins aussi large). `facturation.gerer` ne permet pas de **donner** `facturation.lire` si on ne la détient pas explicitement (les modèles par défaut détiennent les deux).
- **Oracle de non-régression** : les `Role::can_*` d'`ent-auth/src/roles.rs` sont conservés comme table de référence des tests (profil × action) ; ils ne décident plus rien.

### Limites connues de R2
- Les contrôles restent à l'établissement entier ; `can_read_all_eleves` / `can_declare_absence_staff` (lectures par profil hors R1) et `can_manage_continuum` ne sont pas migrés.
- Les tâches détachées (`tokio::spawn`) ne voient pas le contexte (repli profil, donc moins de droits, jamais plus).

## Actions ajoutées par le socle 2, lot S2-1 (2026-11-05)
`personnes.gerer` (responsables, contacts, liens ; modèles admin, direction, administratif), `payeurs.definir` (+ comptabilité), `liens.suspendre` et `personnes.fusionner` (admin, direction). Portée « établissement » seulement (une personne n'est pas rattachée à une classe). Familles : toujours hors rôles libres ; leurs accès passent par le **lien actif** (`ent_eleve_lien_actif` : ni suspendu, ni hors de ses dates), lu en un point unique (`PgFoyerRepo::lien_parent_eleve`). Détail : `docs/SOCLE2_DOMAINES.md` §6.2.

## Actions ajoutées par le socle 2, lot S2-3 (2026-11-05)
`inscriptions.gerer` (campagnes, instruction des dossiers, relances ; modèles admin, direction, administratif), `inscriptions.decider` ★ (décision d'admission et validation de l'inscription ; admin, direction — accordable au secrétariat par un rôle paramétré), `imports.appliquer` (import d'élèves et traitement des rejets ; admin, direction, administratif). Portée « établissement » seulement. Familles hors rôles : préinscription par e-mail vérifié (jeton), réinscription par le lien actif avec autorité parentale. Détail : `docs/SOCLE2_DOMAINES.md` §6.3.

## D-022 : exports officiels et portée du professeur au groupe (2026-11-06)
**Implémenté + testé en local (`ent-db/src/tests_d022.rs`, `tests_revue_finale::rf04d`) ; non validé pilote.**

- **`exports.officiels`** (nouvelle action, établissement entier seulement) : LSL, LSU/LSUN, Notanet, Parcoursup, ONDE. Modèles par défaut : admin, direction, administratif (mêmes profils que `eleves.gerer`). **Absente du modèle « professeur » et du CPE.** Un rôle libre peut l'accorder ; un professeur reçoit 403 sur `/exports/*` même pour une classe qu'il enseigne. **Écart voulu avec l'historique** : avant D-022 le professeur exportait les classes qu'il enseigne (borne RF-04 d) ; l'oracle `r2_non_regression_profil_par_action` compare donc `exports.officiels` à `can_manage_eleves` (pas à `can_saisir_notes`). La borne « classes du périmètre » reste appliquée aux autres porteurs.
- **Portée du professeur = services et groupes attribués**, jamais la classe-texte. Un service porte sur une classe (professeur principal, enseignement de la classe entière) ou sur un groupe ; dans une classe mixte (LV2 allemand / espagnol), le professeur d'allemand ne suit que le groupe allemand : appel, notes, appréciations, cahier de textes, fiche, recherche et trombinoscope. La règle est générique : groupes, matières et services sont du paramétrage de l'établissement.
- **Repli sur l'emploi du temps** (`perimetre.rs`) : un créneau en classe-texte ne donne plus accès qu'aux élèves que le référentiel ne couvre pas encore (données héritées) ; un remplaçant suit les élèves du **titulaire** remplacé (groupes inclus), plus la classe. Un créneau peut être rattaché à un groupe (migration 370, `ent_edt_creneau.groupe_id`) : son appel ne liste que les membres du groupe ; sans groupe, l'appel d'un professeur est filtré par son périmètre.
- **Cahier de textes** : une séance de groupe (créneau rattaché ou service de groupe) n'ouvre pas la cible « classe entière » ; il faut un service de classe.
- **Limites connues** : (1) l'amorçage du référentiel crée des services de **classe entière** à partir des créneaux hérités — dans une classe mixte, l'établissement doit remplacer ce service par des services de groupe ; (2) aucune route ni écran ne rattache encore un créneau à un groupe (service `rattacher_creneau_groupe_for_actor` seulement ; l'édition viendra avec le socle 5 / l'emploi du temps) ; (3) la fenêtre de remplacement reste de ±14 jours ; (4) `list_en_classe_au` reste utilisé par d'autres chemins (listes d'effectif, conseils de classe — bornés par `classes_dans_perimetre`, qui garde la classe d'un professeur de groupe) : un professeur de groupe peut y voir la classe-texte ; à resserrer avec le socle 5.
- **D-022 bis (2026-11-07) — conseil de classe et liste unique des enseignements.** *Implémenté + testé en local (`ent-db/src/tests_d022_bis.rs`), non validé pilote.* (1) Dossier du conseil : un professeur qui n'enseigne qu'un groupe de la classe ne voit, dans la **préparation** (moyennes, appréciations, absences, décisions, vœux et avis), que les élèves de son groupe, et pas la moyenne de la classe entière ; le professeur principal (décide), la direction (`bulletins.publier`) et les rôles à portée établissement gardent la classe. Même règle sur l'ancienne liste `/conseils-classe/{id}/dossiers`. Décisions, avis sur vœux : réservés à la direction et au professeur principal (donc classe entière) ; l'appréciation de matière reste bornée au service et à l'élève. (2) `GET /referentiel/mes-enseignements` : liste unique des services du professeur (classe entière ou groupe), matière, effectif calculé avec `eleves_autorises` (`suivi.eleve`) ; personnel seulement, jamais des services d'un autre. Utilisée par les écrans Leptos de l'appel et du cahier de textes (effectif de chaque séance) et des évaluations (« Mes enseignements », ouverture de la grille). Pas de refonte du modèle : l'objet « cours » unique (Q-S20, Q-P28) relève du socle 5. Les routes du lot 7 par service (grille, devoirs, vue de classe) étaient déjà bornées ; la matrice d'isolation couvre la nouvelle route.

## Actions et délégations ajoutées par le socle 2, lot S2-5 (2026-11-06)
`edt.annuler_masse` (annulation en masse de cours, EDT-08 ★) et `delegations.gerer` (ADM-04) : admin et direction, portée « établissement » seulement. `edt.gerer` (déjà au catalogue) couvre désormais aussi créneaux, remplacements, annulations et déplacements.

**Délégations datées (ADM-04).** Une délégation (`ent_delegation`) accorde à un **personnel** de l'établissement des droits du catalogue pour une période dont la **fin est obligatoire** (≤ 366 jours [H]). `droits_effectifs` (le point unique de décision) y ajoute, à chaque requête, les délégations dont `debut ≤ aujourd'hui ≤ fin` et non révoquées : l'expiration est la date elle-même, sans tâche de fond ; un balayage périodique ne fait qu'enregistrer `expiree` et publier `delegation.expiree` une fois. Garde-fous : jamais à une famille ou un élève (garde-fou 1) ; pas à soi-même ; **anti-escalade** (on ne délègue que ce que l'on détient, portée au plus égale, délégations reçues comprises) ; `roles.gerer`, `securite.politique` et `delegations.gerer` ne sont jamais délégables (pas de chaîne de délégations). Un remplacement validé (EDT-05) émet lui-même une délégation de remplacement (`absences.lire` limité à la classe ou au groupe, pour le jour du remplacement), révoquée si le remplacement est annulé ou changé. Détail : `docs/SOCLE2_DOMAINES.md` §6.5.


## Actions ajoutées par le socle 2, lot S2-7 (2026-11-06)
`periodes.verrouiller` (ouvrir / verrouiller les notes / fermer une période, règles de calcul), `bulletins.publier` (générer et publier les bulletins, appréciation générale hors professeur principal, décisions du conseil), `notes.corriger` (correction motivée après fermeture) : modèles admin, direction. `livrets.exporter` (LSU, LSL) : admin, direction, administratif. Portée « établissement » seulement. Les actions existantes gardent leur portée : la grille exige d'être **le professeur du service** (ou `notes.saisir` sur l'établissement) et chaque élève saisi doit être dans la portée de `notes.saisir` ; un professeur d'une autre matière de la même classe est refusé. Le professeur principal (référentiel, `professeur_principal`) saisit l'appréciation générale, les décisions du conseil et valide le bilan de cycle de sa classe. Familles : lien actif et `peut_voir_notes`, évaluations et bulletins **publiés** seulement. Détail : `docs/SOCLE2_DOMAINES.md` §6.5.

**S2-8 (communication)** — 5 actions : `campagnes.lancer` (admin, direction ; **toutes portées** : le ciblage d'une campagne est borné aux élèves de la portée, et l'audience « établissement » exige la portée établissement), `rencontres.gerer`, `notifications.gerer` (admin, direction ; établissement seulement), `formulaires.gerer` et `consentements.lire` (admin, direction, administratif, CPE ; établissement seulement). Les familles n'ont aucune de ces actions : leurs accès (préférences, rendez-vous, formulaires) passent par leur propre compte et par le **lien actif avec autorité parentale**. Détail : `docs/SOCLE2_DOMAINES.md` §6.5.

## Usage des actions existantes par le socle 2, lot S2-9 (2026-11-06)
Aucune action nouvelle. Finances : `facturation.lire` (consulter paramètres, tarifs, pièces, prélèvements, rejets, relances, exports), `facturation.gerer` (paramétrer, générer, émettre ★, avoir ★, prélever, traiter un rejet, encaisser, confirmer une relance ★, exporter ★ ; inclut la lecture), `bourses.gerer` (barème des bourses). Déclencheurs de facturation côté scolarité : `eleves.gerer` (changement de régime, sortie). Portée « établissement » seulement. Familles hors rôles : `GET /finances/famille` ne montre que les foyers dont la personne est **payeuse** par un lien actif (S2-1), pièces émises seulement, IBAN masqués. Détail : `docs/SOCLE2_DOMAINES.md` §6.5.

## Actions ajoutées par le socle 2, lot S2-11 (2026-11-06)
| Action | Ce qu'elle ouvre | Modèle par défaut |
|---|---|---|
| `accompagnement.gerer` | ouvrir, réviser et clore les dispositifs (PAP, PPS, PPRE, ULIS), définir les aménagements, affecter un AESH, tenir les réunions d'équipe | Direction (établissement ; retiré à l'Admin par le lot IN0 du socle 35, DINC-01) ; un établissement peut l'attribuer à un rôle « professeur principal » (portée « mes classes ») |
| `amenagements.lire` | lire les **aménagements** d'un élève (catalogue fermé, sans diagnostic ni type de dispositif) | Prof : mes classes ; Direction : établissement (IN0 du socle 35, DINC-02 : plus de liste d'établissement pour Admin, Administratif, CPE, Infirmerie, Psy) |
| `contraintes.lire` | lire les contraintes publiées destinées aux **enseignants** (sans donnée médicale) | Prof : mes classes ; Admin, Direction, Administratif, CPE, Infirmerie : établissement |
| `sante.urgence_lire` | lire la fiche d'urgence **minimale** (contacts, contraintes, trousse) ; le niveau complet exige `sante.lire` | Prof : mes classes ; Admin, Direction, Administratif, CPE, Infirmerie : établissement |

Règles : la restauration lit les contraintes de son audience avec `repas.gerer` / `repas.scanner`, les sorties avec `sorties.gerer` / `sorties.controler` (établissement entier seulement) ; le personnel de santé (`sante.lire`) voit toutes les audiences et la source. Un professeur n'a **jamais** `sante.lire` : il ne reçoit que des aménagements et des contraintes du catalogue. Familles et élèves restent hors rôles libres : PAI, passages visibles et aménagements de leur enfant par le lien actif.
## Actions ajoutées par le socle 4, lot A1 (2026-11-07)
Quinze actions du dossier administratif (`responsables.lire`, `.adresses.lire`, `.juridique.lire`, `.protege.lire`, `.protege.gerer`, `liens.juridique.gerer`, `remise.lire`, `.gerer`, `.interdire`, `personnes.identifiants.gerer`, `dossier_admin.propositions.traiter`, `fiche_rentree.gerer`, `dossier_admin.exporter`, `dossier_admin.parametrer`, `responsables.acces_urgence`) ; **groupes de champs F0–F4 et R** appliqués en un seul point (`ent_auth::minimisation`, `ent-db/src/dossier_droits.rs`), avec la raison de chaque masquage renvoyée à l'écran ; **conflit d'intérêts** d'un agent lié à l'élève ; nouveau profil de base **`accueil`**. Les inclusions explicites (`accordee_par`) sont maintenant appliquées par tout le moteur, pas seulement par `peut_etablissement`. Détail, écarts avec l'existant et limites : `docs/socles/04_ADMINISTRATIF.md` §22. La matrice profils × actions d'avant A1 est figée par le test `matrice_historique_inchangee_par_a1`.

## Actions ajoutées par le socle 6, lot P1 (2026-11-08)
`personnels.annuaire` (tout le personnel : annuaire interne, sans téléphone — équivalent de `/personnel/search`), `personnels.lire` (Admin, Direction, Administratif : fiche d'organisation ; **incluse** dans `personnels.gerer`), `personnels.personnel.lire`, `personnels.confidentiel.gerer`, `personnels.gerer` et `personnels.acces.gerer` (Admin, Direction : exactement l'ancien contrôle de profil de `provisionner_personnel` et de `cible_compte_autorisee`, conservé comme oracle par `Role::can_gerer_personnels`). Portée « établissement » seulement ; les « sites désignés » viendront avec le référentiel de sites. Le secrétariat ne crée pas d'agent par défaut (Q-P23) ; un rôle paramétré peut le lui ouvrir. `personnels.acces.gerer` et `personnels.confidentiel.gerer` ne se donnent que par qui les détient. La hiérarchie des comptes (la Direction ne touche ni un Admin ni une autre Direction) reste appliquée à tout détenteur de l'action. Détail : `docs/socles/06_PERSONNELS.md` §22.


## Actions ajoutées par le socle 6, lot P3 (2026-11-10)
`personnels.services.lire` (tout le personnel : répartition des services et de leurs intervenants — équivalent de `referentiel.lire` ; **incluse** dans `services.gerer`) et `services.gerer` (Admin, Direction, Administratif : créer, modifier, clore, annuler et ouvrir les services, ajouter, terminer et corriger les interventions, nommer un suppléant, remplacer un agent — équivalent de `referentiel.gerer`). Portée « établissement » seulement. Oracle : `modele_par_defaut` reproduit exactement les profils de `referentiel.lire` / `referentiel.gerer` (test `ent-auth`). « Mes services » est une portée `moi` : aucune action à accorder, il suffit d'être agent de l'établissement ; les familles et les élèves n'ont aucun accès. Les routes (`/personnels/services…`, `/personnels/interventions/…`, `/personnels/moi/services`) ne font qu'un pré-filtre : le service `ent-db` refait le contrôle.

## Actions ajoutées par le socle 42, lot V0a (2026-11-10)
Douze actions `voyages.*` (portée établissement seulement), pour les sorties et voyages **collectifs** (les actions `sorties.gerer` et `sorties.controler` du socle 14 restent celles des sorties **individuelles**). Au-delà de ces droits, le **porteur** d'une sortie (une fiche de personne) modifie, gère les participants, les encadrants et les prestataires de **sa** sortie sans droit d'établissement, et **un encadrant lit** la sienne ; tout autre profil reçoit « introuvable » (`42_SORTIES_VOYAGES.md` §21).

| Action | Modèle par défaut | Sens |
|---|---|---|
| `voyages.annuaire` | tout le personnel | liste minimale des sorties ouvertes (titre, dates, destination) |
| `voyages.lire` | Admin, Direction, Administratif, Compta | détail de toute sortie, journal, export de la liste |
| `voyages.creer` | Admin, Direction, Administratif, Prof, CPE | créer une sortie (on en devient le porteur) |
| `voyages.modifier`, `voyages.participants`, `voyages.porteur` | Admin, Direction, Administratif | modifier, gérer les élèves, attribuer le porteur de toute sortie |
| `voyages.encadrement` | Admin, Direction | choisir les encadrants de toute sortie |
| `voyages.valider` | Admin, Direction | valider la pédagogie, refuser, annuler, rouvrir, requalifier |
| `voyages.autoriser` | Admin, Direction | validation finale ; passage sans devis signé (motif) |
| `voyages.budget_valider` | Admin, Compta | valider le budget (le contenu du budget est le lot V0b) |
| `voyages.prestataires` | Admin, Direction, Administratif, Compta | demandes de devis et courriers aux prestataires (envois : lot V0c) |
| `voyages.reprise` | Admin, Direction | reprise des séjours de Next.js : import, rapprochement, tableau de bascule, bascule (lot V0d) ; la restauration et le journal de voyage n'ont pas d'action propre (porteur, `voyages.modifier`), la boîte de restauration et la dérogation demandent `voyages.autoriser` |
| `reprise.decider` | Direction, Administratif (secrétariat) | voir la file « à décider » de la reprise depuis Next.js (fiches de l'export et fiches ScolIA côte à côte, **résumés minimisés**) et décider les rapprochements incertains : rattacher, créer, ignorer, décider en lot (cas forts sans contradiction), annuler (tant que la reprise n'est pas appliquée), retirer une équivalence de libellé (lot R3, socle 28). Établissement entier ; jamais Admin, enseignants, comptabilité, familles ni élèves |

Un retrait pour raison financière n'est jamais décidé par le porteur ni par le secrétariat : décision motivée de la direction seulement (R-SV19).

## Actions et portées ajoutées par le socle 6, lot P4 (2026-11-10)
**Actions** (portée « établissement » seulement) : `missions.gerer` (Admin, Direction, Administratif — équivalent de `referentiel.gerer` : nommer, terminer, transférer, annuler, reconduire les missions, professeur principal compris), `missions.types.gerer` (Admin : types de missions propres à l'établissement ; le rôle appliqué doit être couvert par l'acteur, anti-escalade) et `acces.revue` (Admin, Direction : expliquer l'accès d'un agent à un élève, simuler une attribution ; un agent explique ses propres droits sans cette action ; ne se donne que par qui la détient). Lecture des missions : `personnels.services.lire`. Aucune inclusion implicite nouvelle. **Portées** : `mon_perimetre` (cibles portées par l'attribution, datées : un seul rôle « Professeur principal » pour toutes les classes ; la fin de la mission les termine), `sites_designes` (comme « désignés » mais cibles = sites) et `moi` (définie, aucune action ne l'admet avant le lot P6). `mon_perimetre` et `sites_designes` s'ajoutent aux portées admises des actions d'élèves ; **elles ne se délèguent pas** (délégation datée : refus) et ne figurent dans aucun modèle de profil par défaut. **« Mes élèves par l'enseignement » (`mes_classes`)** lit désormais les **interventions** : un suppléant en saisie voit les élèves du service et saisit, le titulaire garde la lecture mais pas la saisie pendant la suppléance, assistants et intervenants lisent sans saisir, le stagiaire observateur ne voit aucun élève ; délai de grâce de 7 jours en lecture après la fin d'une intervention ; un service clos, prévu ou annulé n'ouvre plus d'accès historique. Détail et points à valider : `docs/socles/06_PERSONNELS.md` §25.

## Actions ajoutées par le socle 15, lots A0–A1 (2026-11-11)
Huit actions `personnels.absences.*` (portée établissement seulement ; la portée « moi » n'existe pas encore : déclarer **sa propre** absence ne demande aucun droit, le service le contrôle). Aucune ne se déduit d'un droit sur les élèves (R-AP11, AR-07).

| Action | Modèle par défaut | Sens |
|---|---|---|
| `personnels.absences.declarer` | Direction, Administratif, Compta | déclarer l'absence d'un **autre** agent |
| `personnels.absences.signaler` | Direction, Administratif, CPE, Accueil | signaler sans nature (aucun effet extérieur avant confirmation) |
| `personnels.absences.lire_organisation` | Direction, Administratif, CPE | voir les absences pour organiser, **sans la nature** |
| `personnels.absences.lire_nature` | Direction, Administratif | lire nature, décision, zone de qualification (secrétariat : agents de l'État ; jamais Admin technique, comptabilité hors circuit) |
| `personnels.absences.valider` | Direction | valider, refuser, rouvrir, annuler ; **jamais sa propre absence** |
| `personnels.absences.instruire` | Direction, Administratif (État), Compta (OGEC) | réception de l'arrêt, traitement administratif |
| `personnels.absences.saisir_validee` ★ | Direction, Administratif | réservée (non utilisée en A1) |
| `personnels.absences.parametrer` ★ | Admin, Direction | règles de circuit |
| `personnels.absences.conserver` ★ (A2) | Direction | geler la conservation (contentieux), purger une pièce à la demande, voir les purges à venir, marquer « confidentialité renforcée » ; **jamais** Admin technique ; réaffectable au DPO par un rôle paramétrable |
| `personnels.absences.suppleer` (A5) | Direction, Administratif | demander une suppléance à l'employeur et consigner sa réponse (ABP-180) ; nommer un suppléant (ABP-181) exige en plus `personnels.absences.valider` (direction) et `services.gerer` (socle 6) ; **jamais** Admin technique ni Compta |
| `personnels.rcd.gerer` (A6) | Direction | plan RCD versionné (créer, versionner, avis du conseil pédagogique, présentation, transmission au recteur), campagne de volontariat, comptes rendus, engagement d'un autre agent, vivier et compteurs nominatifs ; **jamais** Admin technique |
| `personnels.rcd.remontee` (A6) | Direction, Administratif | préparer, contrôler, laisser partir la remontée hebdomadaire, exporter le tableau équivalent ; la remontée n'a **ni nom ni nature fine** ; **jamais** Admin technique ni Compta |
| `personnels.heures.lire` (A7) | Direction, Administratif | lire les heures d'un agent et son état annuel, **dans son périmètre d'employeur** (secrétariat : l'État ; direction : les deux) ; l'agent lit les siennes sans droit |
| `personnels.heures.valider` (A7) | Direction | valider, corriger, saisir sans séance, figer l'état mensuel, régulariser ; **jamais ses propres heures** |
| `personnels.heures.signer` ★ (A7) | Direction | signer l'état mensuel (la ré-authentification des actions ★ relève de la couche d'authentification, non branchée ici) |
| `personnels.heures.exporter` ★ (A7) | Direction, Administratif (État), Compta (OGEC) | figer, exporter l'état signé, régulariser, dans son employeur seulement |
| `personnels.paie.absences` (A7) | Direction, Compta (OGEC) | éléments variables de paie, heures et jours d'absence, file DSN J+5 ; **jamais** le secrétariat de l'État ni Admin technique |
| `personnels.greve.gerer` (A9) | Direction | cocher les grévistes d'une demi-journée (une absence `greve` signalée par agent), annuler en lot leurs séances, tableau de crise ; **jamais** secrétariat, vie scolaire, accueil, Compta ni Admin technique. La **liste des grévistes** (nature sensible, opinion) se lit par `personnels.absences.lire_nature` (direction, secrétariat) : tout autre profil est refusé, jamais renvoyé vide. La retenue signalée à l'export (ABP-257) exige `lire_nature` **et** `instruire` (secrétariat, direction). Se déclarer gréviste après coup (ABP-254) : chaque agent, pour lui-même. |

Rattrapages dus (A8, ABP-190 à 199) : **aucune action nouvelle**. Confirmer un créneau, prolonger, requalifier en retenue ★ = `personnels.absences.valider` (direction, jamais pour soi) ; abandonner = direction seule ; attester qu'un créneau a été assuré = direction ou CPE (jamais l'agent) ; lister tous les rattrapages = `valider` ou `lire_nature` ; heures d'élèves perdues (ABP-198) = `personnels.rcd.gerer` ; proposer ses créneaux et lire ses rattrapages dus (ABP-192, 199) = chaque agent, pour lui-même, sans droit.

S'engager comme volontaire RCD (ABP-226), modifier son engagement (ABP-227) et lire son compteur et sa position (ABP-213) sont ouverts à **tout le personnel pour lui-même**, sans action dédiée ; le plan RCD présenté est lisible de tout le personnel (délai de prévenance), pas ses brouillons.

**Lot A2 (pièces, fil)** : aucune autre action. Les pièces et le fil se lisent par **appartenance au cercle RH** (l'agent, valideur ou instructeur du circuit, direction, secrétariat pour l'État, comptabilité pour l'OGEC), contrôlée par le service ; tout autre profil reçoit 404 (pas d'oracle). Dépôt : l'agent ou l'instructeur. « Qui a lu mes pièces » : l'agent seul.

## Actions ajoutées par le socle 7, lot D2 (2026-11-14)
Sept actions `documents.*` (portée « établissement » seulement ; la portée par élève reste exercée par `autoriser_eleve` sur le sujet du document), déclarées dans `socle_07_documents` (règle 21). Le **domaine** du document choisit l'action qui ouvre sa lecture (R-D6) ; hors droit, le registre ne sert que le **titre neutre** ; un document C4 n'est servi à personne.

| Action | Modèle par défaut | Sens |
|---|---|---|
| `documents.emettre` | Direction, Administratif, CPE, Compta | émettre un document officiel (certificat, attestation…) ; les professeurs, familles et élèves n'émettent rien |
| `documents.annuler` ★ | Direction, Administratif | annuler un document émis par erreur (motif, journal, retrait des mises à disposition) |
| `documents.registre.lire` | Direction, Administratif | registre des documents émis |
| `documents.modeles.parametrer` | Admin, Direction | identité (style, couleur AA), natures activées, textes encadrés, entités émettrices |
| `documents.restreints.lire` | Direction | domaine « justice » |
| `documents.financier.lire` | Compta | domaine « financier » |
| `documents.personnels.lire` | Direction | domaine « rh » (dossiers des agents) |

Les actions existantes `documents.lire` (domaines scolarité, social, disciplinaire) et `documents.lire_sante` (domaine santé) sont inchangées. Le CPE et la comptabilité émettent sans pouvoir relire (le modèle historique de `documents.lire` n'a pas été modifié) ; le secrétariat n'a pas `documents.restreints.lire` (décision de l'établissement). Détail et limites : `docs/socles/07_DOCUMENTS_D2_D3_LIVRAISON.md`.


## Actions ajoutées par le transverse « individu » (2026-11-27)

| Action | Modèles par défaut | Portée | Sens |
|---|---|---|---|
| `personnes.individu.relier` | Direction, Administratif | établissement | relier deux fiches du même individu, lire les liens et les propositions, écarter une proposition |
| `personnes.individu.lever` | Direction | établissement | lever un lien ; **jamais par l'individu concerné** (lever retire des refus) |

`TOUTES` passe de 286 à 288. Tout compte peut déclarer « cet autre compte est aussi moi » ; la déclaration ne vaut
qu'une fois confirmée depuis l'autre compte (24 h). Un lien ne fait que **restreindre** : les règles « une autre
personne » et « jamais pour soi » le voient, aucune règle qui accorde. Détail : `socles/TRANSVERSE_INDIVIDU.md`.

## Réversibilité (2026-12-28)

- **`echanges.reversibilite`** (établissement entier) : télécharger les données métier pour les reprendre ailleurs (socle 9, ITP-57). Modèles par défaut : admin et direction seulement.

## Action ajoutée par le socle 11, lot MB7 (2026-12-29)
`mobile.parc.gerer` (établissement ; administration et direction) : parc des téléphones, perte déclarée, effacement à distance, durées hors ligne. Chacun gère ses propres baux et téléphones sans droit particulier.
