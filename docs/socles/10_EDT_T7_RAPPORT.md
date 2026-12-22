# Socle 10 — lot T7 (diagnostic de faisabilité) — rapport de code

Empilé sur T6 (branche `claude/project-thread-75i3xb`). Conception : `docs/socles/10_EMPLOI_DU_TEMPS.md` §11.3, EDT-120.
**Niveau : implémenté + testé en local (PostgreSQL 16) ; CI GitHub non lancée ; non validé par Florian, pas prêt pilote.**

Aucune migration, aucun nouveau droit : le diagnostic est une lecture (`edt.publication_lire` : direction, secrétariat), **sans écriture**.
Route : `GET /edt/versions/{id}/diagnostic` ; service : `PgEnt::edt_diagnostic` ; cœur pur : `edt_diagnostic::diagnostiquer`.

| Code | Gravité | Contenu |
|---|---|---|
| `intervenant_surcharge` | bloquant | heures à placer > créneaux restants (grille, plages interdites de l'établissement, indisponibilités **dures** arbitrées) |
| `service_charge_elevee` | avertissement | plus de 22 h pour un intervenant (R-01, R-04) |
| `public_surcharge` | bloquant | heures d'une classe > créneaux de sa grille |
| `lieu_specialise_insuffisant` | bloquant | heures d'un type de lieu > heures des salles de ce type (aucune salle : capacité 0) |
| `piece_impossible` | bloquant | bloc consécutif plus long que la plus longue plage libre d'une demi-journée |
| `lieu_impose_indisponible` | bloquant | lieu imposé indisponible toute la semaine |
| `verrous_contradictoires` | bloquant | deux placements verrouillés simultanés avec intervenant, lieu ou élève communs |
| `cours_vacant`, `cours_sans_volume`, `cours_sans_public` | avertissement | jamais bloquants |

Chaque problème porte ses objets (cours, intervenant, classe, lieu, type de lieu, pièce, placement : identifiants seulement), les créneaux demandés et disponibles, et l'écran correcteur (`structure`, `service`, `indisponibilite`, `lieu`, `verrou`, `grille`). Aucun nom, aucun motif ni commentaire de vœu : seules les indisponibilités dures comptent (test : le motif `decharge` n'apparaît pas dans la réponse). Une pièce de semaine A ou B compte pour moitié.

**Tests** : 8 unitaires purs (30 h d'un professeur, plages interdites et indisponibilités, TP sans salle de TP, bloc de 3 h dans une demi-journée de 2 créneaux, verrous, avertissements, lieu imposé, semaines alternées) et 1 scénario Postgres (`t7_diagnostic…` : surcharge, classe, bloc, labo sans salle, indisponibilité qui réduit la capacité, aucune ligne écrite, droits, séparation). Validés en mode test d'`ent-db` sur PostgreSQL 16. Spécification `edt-diagnostic` ajoutée à la matrice de séparation (`cargo check` seulement).

**Règles de capacité** : cinq jours, plus le samedi si le profil de l'établissement l'ouvre (matin, après-midi ou les deux) ; une indisponibilité posée sur un créneau ne retire que ce créneau, jamais la journée (un code absent de la grille ne retire rien) ; une contrainte datée ne compte que si elle couvre au moins la moitié de la période de la version (dates de la version, sinon de l'année scolaire) : une plage de deux semaines ne change pas la semaine type.

**Limites** : **aucun écran** (route d'API seulement) ; les contraintes datées écartées par la règle ci-dessus ne sont pas signalées ; grille de l'établissement (ou du premier site) ; plages interdites ciblant un niveau, une classe ou un site non prises en compte (seules celles de tout l'établissement) ; alignements (barrettes), quotité de temps partiel (H-14), ressource « heures dues » du socle 6 et temps de déplacement entre sites non contrôlés ; mesure des 10 s sur jeux de labo non faite (une requête par table, pas de boucle par élève sauf pour les cours verrouillés).
