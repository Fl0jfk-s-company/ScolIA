# Socle 23, lot B3 — la séance du conseil (livraison, première tranche)

**Fait (2026-12-07)** — migration `2463_conseils_b3_seance`, types `ent-types::conseils` (suite), service `ent-db::conseils_b3`, droit `conseils.tenir`, 4 événements (`conseils.seance_ouverte`, `conseils.examen_arrete`, `conseils.delegues_sortis`, `conseils.tenu` : identifiants, version, indicateur ; jamais une appréciation ni une mention).

| Spec | Réalisation | Test |
|---|---|---|
| BUL-135 ouverture (`prepare` → `en_seance`), émargement | `ouvrir_seance_a`, `emarger_a` (président effectif ou secrétaire de séance) | `seance_de_l_ouverture_a_la_cloture` |
| BUL-139 à 145 examen : appréciation (800 car.), avis pour l'examen (3 libellés fixes, R-B12), proposition passage / redoublement / orientation / aucune, mentions 0 à n (types actifs) ; redoublement = motif pédagogique obligatoire (service et CHECK SQL) ; proposition, jamais décision (R-B7) | `arreter_examen_a` (président effectif seulement) | idem, `verrou_en_base` |
| Versions et historique : chaque arrêt = une version ; modifier un examen arrêté exige un motif ; historique et mentions d'historique en ajout seul | `cns_examen_historique(_mention)` | idem |
| BUL-137 délégués sortis tracés (CE-87), ajout seul ; l'état courant vit sur l'examen | `delegues_sortis_a`, `cns_delegues_sortie` | `delegues_sortis_traces` |
| BUL-147 arrêt en lot des élèves sans remarque (aperçu = `lister_non_examines_a`) | `arreter_en_lot_a` ; élèves d'une autre classe ou déjà examinés ignorés | idem |
| BUL-149 clôture refusée tant qu'un élève n'est pas examiné, puis `tenu` (verrou de B1) | `cloturer_seance_a` | idem |
| R-B2 écriture pendant la séance seulement, en base | `cns_seance_garde` ; suppression d'un examen après clôture seulement ; mentions remplaçables en séance | `verrou_en_base` |
| D-017 droits : `conseils.tenir` **et** président effectif (délégation comprise) ; secrétaire : ouvrir et émarger ; secrétariat, parent : rien | `exiger_seance` | `droits_et_evenements_b3` |

**Droits par défaut** : `conseils.tenir` pour administration, direction, professeurs et CPE (le service limite au président effectif et au secrétaire ; un président délégué peut être un professeur ou un CPE).

**Hors tranche** : avis sur les vœux et sur les spécialités, décision d'orientation, procès-verbal et synthèse anonyme des délégués (B4) ; mentions proposées par les règles de l'établissement (`proposee_par_regle` reste faux : moyennes du socle 21) ; bilans de fin de cycle (socle 22, BUL-146) ; propositions préparées par le PP en brouillon (`cns_examen` n'accepte pas d'écriture avant la séance) ; réouverture motivée (`reouvert` : la garde le prévoit, le geste vient plus tard) ; vue séance minimisée côté présentation (R-B5 : ce lot n'expose ni notes au président, ni santé, ni alertes : la liste des examens ne contient que les propositions du conseil) ; routes HTTP et écrans.

**Contre-revue (review-sonnet, 2026-12-07)** : une faille élevée (suppression de mentions par SQL direct après la clôture) et plusieurs moyennes corrigées : suppression d'une mention permise seulement dans la transaction qui réécrit l'examen en séance, garde d'insertion sur `cns_examen_historique_mention` (version courante d'un examen en séance seulement), tout changement de contenu d'un examen = nouvelle version, un arrêté ne redevient pas brouillon, brouillon en version 0 (délégués sortis avant l'arrêt), CHECK du motif de redoublement sans trou NULL, garde défensive sur conseil introuvable, droit vérifié avant le verrou de ligne, arrêt en lot borné à 500 élèves, doublon concurrent mappé en conflit. Tests resserrés (SQLSTATE 23514).

**Résiduels connus** : la purge des examens (suppression après clôture) reste bloquée par l'ajout seul de l'historique tant qu'aucune fonction de purge dédiée n'existe ; la clôture lit la liste des élèves à la date d'arrêt (un élève arrivé après l'arrêt et avant la séance n'est ni examinable ni compté : à traiter en prenant l'union des deux dates) ; une classe sans affectation à la date d'arrêt se clôture sans examen, et les élèves radiés ne sont pas filtrés ; la présidence est évaluée à l'instant de chaque geste : une délégation qui expire en séance rend la présidence au désigné (la direction peut la prolonger avec `conseils.deleguer`) ; aucun contrôle de contenu sur l'appréciation (santé apparente, prénom d'un autre élève, §8.1 CE-93) ni limite de l'avis pour l'examen aux niveaux concernés (§8.3) : à planifier avec la production du bulletin ; l'arrêt en lot n'est pas atomique.

**Dépendances** : B1 (versé) et B2 (PR 379, empilé).
