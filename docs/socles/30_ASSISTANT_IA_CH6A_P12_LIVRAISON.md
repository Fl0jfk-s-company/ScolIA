# Socle 30, lot CH6a (capacités des socles) et socle 25, lot P12 — livraison

**Périmètre.** Déclarations au registre compilé `ent-ia` et tâches typées. Aucune migration, aucune route, aucune table.
La compréhension déterministe (raccourcis, questions fréquentes, commande directe, filtre structuré `FiltreEleves`) est dans la pile de la PR 566 (`comprehension.rs`) : **non dupliquée ici**.

## Capacités déclarées (registre)
| Socle | Capacité | Genre | Niveau |
|---|---|---|---|
| 2 | `eleve.liste.filtrer`, `eleve.scolarite.lire`, `eleve.chronologie.lire` | lecture | C1/C2 |
| 5 | `structure.classe.lire` | lecture | C0 |
| 8 | `notifications.a_faire.lire` (aucun envoi direct) | lecture | C1 |
| 12 | `assiduite.absences_non_justifiees.lire` ; `assiduite.absence.justifier` | lecture ; commande N2 | C2 |
| 16 | `messagerie.reponse.preparer` | commande N3, irréversible | C2 |
| 21 | `evaluations.moyennes_classe.lire` | lecture | C1 |
| 25 (P12) | `paiements.expliquer_rejet`, `.suggerer_identification`, `.resume_file` ; `.preparer_relance` (N3) ; `.preparer_plan` (N2, payeur) | lectures C2, brouillons | C2 |

## Tâches
`liste.filtrer` (locale, sans modèle), `eleve.resumer`, `eleve.quoi_de_neuf`, `classe.quoi_de_neuf`, `action.preparer`, `a_faire.expliquer`, `paiements.*` (5). `naviguer` relève de la compréhension de la 566.

## P12 : garde
Aucun geste interdit n'existe au registre : valider un lot, imputer, rembourser, envoyer une relance, choisir une situation, noter un risque, lire un IBAN (test `p12_aucun_geste_interdit`). Brouillons sans repli sans modèle ; relance réservée au personnel, plan réservé au profil payeur.

## Branchement (fait)
`structure.classe.lire` est servie par l'exécuteur (`ia_taches.rs`) avec le **même périmètre que les écrans** (`classes_dans_perimetre`), via la tâche locale `classes.lister`. Effectifs seulement, aucune liste nominative.
Elle répond sur `POST /ia/taches/classes.lister` ; les élèves sortis, archivés ou fusionnés ne comptent pas. Elle est aujourd'hui refusée aux professeurs : la porte de décision exige une portée établissement, à élargir avec les capacités à cible. Les onze autres tâches sont dans `TACHES_A_VENIR` : déclarées, mais ni montrées à l'écran ni ouvrables tant qu'elles ne sont pas branchées.

## Reste à faire (hors de cette PR)
- Branchement des autres capacités : elles exigent une **cible** (élève, classe, filtre) que l'exécuteur actuel (`POST /ia/taches/{tache}`, sans corps) ne porte pas, ou n'ont pas encore de service de route (`notifications.a_faire.lire`). Elles suivent l'exécuteur paramétré (CH4/CH5). Chaque lecture appelle le **même service que la route** du socle (l'exécuteur `ia_taches.rs` refuse tout identifiant non servi : refus par défaut, rien n'est exposé tant qu'il n'est pas branché).
- Droits des capacités 25 : `paiements.encaisser` (identification) et `paiements.lire` (résumé de file) ; la relance garde `facturation.gerer` tant que `paiements.relancer` n'est pas au catalogue (droit de l'écran de relance). `paiements.expliquer_rejet` et `preparer_plan` ne portent que `ia.utiliser` car le droit réel (payeur du dossier) est jugé par le serveur.
- Jeux d'évaluation par lecture (≥ 10 questions) et équivalence écran/IA : avec le branchement.
