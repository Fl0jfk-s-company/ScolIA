# Socle 13, lot D10 : vigilance et pilotage (livraison)

**Date :** 2026-11-29. **Branche :** `claude/project-thread-15wjyk`, à la suite des lots D7, D5, D6, D8 et D9 (même PR 196, empilée sur D4, PR 195). **Statut :** implémenté et testé en local (labo PostgreSQL 16), à relire par Florian ; **pas prêt pilote** (aucun écran Leptos, avis du socle 8 non branchés).
**Conception de référence :** `13_DISCIPLINE.md` (ligne D10 du tableau des lots §27.1 ; §13.2, §19.8, §21.4 ; DIS-107, DIS-238 à DIS-241, DIS-259, DIS-264, DIS-286 ; R-DS14 ; RG-17, RG-27 ; Q-DS11, Q-DS12).
**Migration :** **2272** (réservée à D10 par §27.2, vérifiée libre sur les 373 branches distantes le 2026-11-29), ajoutée en fin de `MIGRATIONS` (règle 38, après 2271) ; `MIGRATION_TAG` inchangé.

## Principe

Une règle de vigilance est **déterministe et lisible** (« 3 punitions en 15 jours »). Elle n'a qu'un effet : une **alerte à un adulte**, avec **ses raisons** (« 3 punitions : 3/11, 7/11, 12/11 »). Jamais une sanction, jamais un score, jamais un classement (R-DS14). L'alerte n'est jamais visible de la famille ni de l'élève. Les règles ne lisent ni notes ni moyennes (§32 n° 7). Le pilotage est **sans nom** et respecte le **secret statistique** : aucune case de 1 à 4 n'est affichée (§21.4). ScolIA **trace** un signalement externe, il ne l'envoie jamais.

## Ce qui est livré

| Besoin | Livré |
|---|---|
| Règles (DIS-107, S-1310 à S-1313) | Cinq indicateurs : punitions, exclusions de cours, observations négatives, retenues manquées, incidents (auteur présumé). Réglage d'ensemble **sensibilité** (basse, normale, haute) ou réglage par règle, borné (2 à 20 faits, 7 à 120 jours) ; désactivation. Préréglage normal : 3 punitions en 15 jours, 2 exclusions de cours en 30, 5 observations négatives en 30, 2 retenues manquées en 30, 3 incidents en 30. |
| Évaluation | Tâche horaire (`main.rs`) et lancement à la main ; au jour de l'établissement ; **idempotente** : une seule alerte non close par élève et par règle, et un fait déjà compté par une alerte de la même règle ne l'est plus. |
| Alertes (DIS-238) | La règle est recopiée sur l'alerte ; les faits comptés sont gardés (nature, identifiant, date) ; raisons lisibles ; prise en charge ; clôture par une suite d'une **liste fermée** (entretien, contact famille, suivi éducatif, mesure éducative, déjà connu, sans suite) ; close figée en base ; lecture du détail journalisée ; événement interne marqué `famille: false`. |
| Suivre un élève (DIS-239) | Un adulte qui observe l'élève le suit 30 jours par défaut, **90 au plus** ; un suivi en cours par adulte et par élève ; il voit les punitions et incidents survenus depuis le début (comptes et date du dernier, sans texte) ; un élève qu'il n'observe plus sort de sa liste ; arrêt par lui seul. |
| Synthèse du conseil de classe (DIS-240) | Pour qui voit la vie scolaire de l'élève : punitions par nature, exclusions de cours, retenues faites et manquées, observations positives et négatives, sanctions **non effacées** et non annulées (catégorie, date, sursis), mesures éducatives en cours, suivi éducatif en cours ; **aucun texte** ; lecture journalisée. |
| Tableau de bord (DIS-241) | Incidents du jour, à traiter, graves à traiter ; exclusions de cours du jour ; retenues et élèves attendus du jour ; procédures à échéance sous 7 jours ; suivis et mesures à bilan sous 14 jours ; alertes ouvertes et rappels « Faits établissement » seulement pour qui a ces droits. |
| Registre anonymisé (RG-27, R421-20 3°) | Par année scolaire : date, catégorie, durée, sursis, instance, catégories des faits, recours, annulation ; ni nom ni numéro. |
| Bilan au CA (RG-27) | Sanctions (total et par catégorie), conseils tenus, demandes écrites de saisine et leurs suites, punitions, exclusions de cours, mesures conservatoires ; sous secret statistique. |
| Indicateurs (DIS-264, §21.4) | Incidents par mois, lieu et gravité ; punitions par nature ; exclusions de cours par mois ; sanctions par catégorie. Une case est masquée si le compte **ou** le nombre d'élèves distincts vaut 1 à 4 ; jamais par professeur. |
| Bilan des situations de harcèlement (DIS-259) | Signalements, non fondés, situations (par nature, par issue, en cours), faits établis, transmissions ; élèves cibles distincts comptés pour le secret. |
| Signalements externes (DIS-286) | Faits établissement, procureur, information préoccupante, police, équipe mobile de sécurité, demande de retrait d'un contenu ; vers un incident, une situation ou rien ; date (jamais future, un an au plus en arrière) et **référence sans texte** ; profil direction ; ajout seul. |
| Rappel « Faits établissement » (RG-17, Q-DS12) | Incidents de gravité immédiate des 30 derniers jours sans trace vers l'autorité académique, avec les éléments à reporter (date, lieu, catégories), sans nom ni faits internes ; le rappel tombe quand la trace est posée. |
| Traçabilité | Chaque réglage, alerte (constat, lecture, prise en charge, clôture), suivi, synthèse, lecture du pilotage et signalement est journalisé. |

## Architecture (faits)

- `ent-discipline` : `vigilance.rs` (bornes, préréglages, fenêtre glissante, faits retenus, raisons, durée du suivi, secret statistique, référence) ; six listes fermées ; quatre refus ; trois événements, tous hors chronologie. Tests de la crate : 65.
- `ent-auth` : action `discipline.pilotage.lire` (portée établissement ; **admin et direction** par défaut). `Action::TOUTES` : **306 → 307**. Les autres droits sont repris : `discipline.parametrer` (règles), `discipline.alertes.lire` (alertes), `discipline.observer` (suivre), `discipline.incidents.traiter` (tableau de bord), la section vie scolaire du dossier (synthèse).
- `ent-db` : `discipline_d10.rs` (services `discipline_*_for_actor`, `discipline_vigilance_evaluer_systeme`, `discipline_vigilance_tache`) ; `tests_discipline_d10.rs`.
- `ent-api` : `discipline_d10.rs`, **18 chemins (20 méthodes)** ; tâche horaire dans `main.rs`.

## Tests

`crates/ent-db/src/tests_discipline_d10.rs` (labo) :
- **T1 `d10_vigilance_alertes_suivi_synthese`** : règles inactives au départ (aucune alerte) ; réglage refusé au professeur, sensibilité normale, bornes refusées, désactivation ; une alerte, idempotente ; ni la famille ni le professeur ne la lisent ; raisons « 3 punitions : j/m, j/m, j/m » ; faits, lecture journalisée, événement ; prise en charge, clôture, close figée en base ; une quatrième punition ne recrée pas d'alerte ; aucune sanction créée ; suivi d'un élève (91 jours refusé, doublon refusé, famille refusée, comptes depuis le début, arrêt par soi seul) ; synthèse (période inversée refusée, comptes, aucun motif, journal) ; tableau de bord (professeur refusé, tuiles réservées).
- **T2 `d10_pilotage_sans_nom_et_faits_etablissement`** : incident grave dans le rappel (sans les faits internes) ; trace refusée à la CPE, à l'administrateur (profil direction), pour une date future, une référence multiligne, un objet inconnu ; trace posée, le rappel tombe, ajout seul ; pilotage refusé à la CPE ; secret statistique (deux punitions masquées, zéro affiché, cinq affichées ; cinq punitions d'un seul élève masquées par nature) ; registre sans identifiant d'élève ; bilan des situations ; lectures journalisées.

## Choix prudents, à confirmer

1. Les règles sont **inactives** tant que la vie scolaire ou la direction n'a pas choisi une sensibilité ou réglé une règle (traitement proche du profilage, AIPD).
2. Un fait déjà compté par une alerte de la même règle n'est **plus recompté**, même après la clôture : il faut un nouveau seuil de faits.
3. Les alertes sont lues par qui lit les alertes (admin, direction, CPE) ; le professeur principal les reçoit par un rôle paramétrable, pas d'office.
4. « Haute » abaisse chaque seuil d'un (jamais sous 2), « basse » le relève d'un ; les fenêtres ne changent pas.
5. Suivre un élève : 30 jours par défaut, 90 au plus ; tout adulte qui observe l'élève.
6. Le secret statistique masque aussi le bilan au CA (y compris de petits comptes comme les conseils tenus) ; zéro s'affiche.
7. Le registre anonymisé garde les sanctions effacées (il est sans nom) et marque les annulées.
8. Le rappel « Faits établissement » ne vise que les incidents de gravité **immédiate** des 30 derniers jours.
9. Tracer un signalement externe exige le profil direction ; l'administrateur le lit.

## Ce qui reste hors du lot

1. Écrans Leptos (tuiles Bento). Les avis sont branchés depuis le 30/12 : une nouvelle alerte prévient les CPE référents de la classe (à défaut les CPE, à défaut ceux qui lisent les alertes), une punition ou un incident de plus prévient les adultes qui suivent l'élève (jamais l'auteur du fait) ; aucun nom d'élève ni motif dans le texte.
2. Règles « absences répétées + punitions » (lecture du socle 12) et « baisse de moyenne » (retirée par §32 n° 7) ; barème de points (S-1314, non offert, Q-DS11).
3. Export nominatif (DIS-263) : livré le 30/12 (voir plus bas) ; l'extraction pour le droit d'accès existe (D7).
4. Indicateurs par niveau ou classe, enquêtes officielles (SIVIS), interface avec le système « Faits établissement » du ministère (Q-DS12).
5. Conservation et purge des alertes et des suivis d'élève (à écrire avec le registre).

## Contre-revue (2026-11-30)

Contre-revue indépendante de D8, D9, D10 et D13 : `/mnt/project-files/revues/13_D8_D13_DISCIPLINE_CONTRE_REVUE.md`.

| Constat | Gravité | Sort |
|---|---|---|
| M4 — secret statistique contournable : les totaux du bilan au CA ignoraient le nombre d'élèves (cinq punitions d'un seul élève, masquées aux indicateurs, s'affichaient au bilan) ; une case masquée seule dans une série se retrouvait par différence avec le total | moyen | **corrigé** : totaux sous la règle « compte **ou** élèves distincts de 1 à 4 » ; secret secondaire (la plus petite case affichée, ou le total, est masquée quand une seule case l'est) ; test unitaire `secret_secondaire` et `d10_pilotage_sans_nom_et_faits_etablissement` renforcé |
| F6 — la synthèse du conseil comptait les exclusions de cours et retenues de punitions purgées | faible | **corrigé** (`purge_le IS NULL`) |
| F7 — le registre anonymisé donne la date exacte, la catégorie et la durée : réidentifiable par qui connaît l'établissement (question DPO déjà posée au §32.9 : le mois plutôt que la date) | faible | noté, décision DPO |
| F9 — la liste des signalements externes montre à l'administrateur l'identifiant d'une situation sensible visée (sans contenu) | faible | noté |
| Résiduel M4 — le secret secondaire est appliqué série par série ; un recoupement entre séries (mois, lieux, gravités d'une même période) reste théoriquement possible | — | défaut prudent conservé ; à revoir avec le DPO avant les indicateurs par niveau |

## Ajout du 30/12

DIS-263 : la liste nominative des punitions s'exporte en fichier (`/discipline/punitions.csv`, écran Pilotage) avec le droit `discipline.exporter`, qu'aucun rôle ne détient par défaut ; jamais un professeur ; ni motif ni texte ; punitions annulées, levées et purgées exclues ; chaque ligne sortie est journalisée.
