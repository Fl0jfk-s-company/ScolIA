# Socle 42 « Sorties et voyages » — lot V4b « volet santé d'une sortie, suite » : livraison

Branche `claude/project-thread-bglo67` (partie de `ENT`). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §15.3, §19.7 (VOY-191, VOY-193, VOY-196, VOY-197), R-SV22, R-SV31 ; `34_SANTE.md` SAN-221, SAN-224. Complète le lot S7-min (6416), qui avait livré le récapitulatif, les trousses emportées et rendues, les fiches hors ligne et la clôture.

**Statut : implémenté en local, non validé par Florian, non prêt pilote.** Tous les ajouts vivent dans `ent-db/src/sante_s7.rs` (R-S32 : un seul service écrit la santé) ; aucun service de voyages ne lit une table de santé (R-S42, test de source existant).

## 1. Livré

| Action | Ce que fait ScolIA |
|---|---|
| VOY-196 décision de participation | `POST /sante/sorties/{id}/pai-decisions` : l'infirmerie (cercle de soins) ou la direction décide `participe`, `participe_sous_conditions` ou `ne_participe_pas` pour un élève dont le PAI conditionne la sortie. Refusée si l'élève n'est pas participant, n'a aucun PAI qui conditionne la sortie, ou si la sortie est terminée ou son volet clos. Ajout seul (la dernière décision fait foi), **aucune cause**. Le porteur lit la décision dans l'alerte du récapitulatif. Événement `sorties.pai_decision`. |
| VOY-193 premier secours | `POST /sante/sorties/{id}/premiers-secours` : l'encadrant (porteur, responsable, encadrant) saisit, sortie **en cours**, mesures par **codes** (catalogue S2a, aucun texte libre), heure du geste (bornes de S2a), famille prévenue ou non. Lu au récapitulatif par l'encadrant et l'infirmerie. Événement `sante.premiers_secours`. |
| VOY-197 numéros du pays | Référentiel pur `sante_s7_pays.rs` (UE et EEE, Suisse, Royaume-Uni, États-Unis, Canada, Maroc, Tunisie) joint au récapitulatif et aux fiches hors ligne. Pays absent : aucun numéro inventé, la note « complétez » reste. |
| VOY-191 trousses à emporter | `GET /sante/sorties/{id}/trousses-a-emporter` : **un nombre** (trousses de participants avec PAI en vigueur encore à l'infirmerie). Port que l'appel de départ du lot V3 consultera pour refuser la fin de l'appel ; ni nom ni motif. |

## 2. Défauts prudents (D-069)

- **Pas de tâche ni d'avis dédié** pour la décision (VOY-196) : l'alerte « à décider » est lue au récapitulatif. Un avis du socle 8 viendra avec la file de tâches de l'infirmerie.
- **Effet sur le participant** : la décision n'écrit pas dans `ent_sortie_participant` (propriété du socle 42). Le porteur retire l'élève par la commande de retrait de V0a s'il lit « ne participe pas ». Branchement automatique à décider avec Florian.
- **Premiers secours** : ne crée pas de mouvement S2a (celui-ci décrit l'infirmerie du jour) ; l'infirmerie lit la saisie au récapitulatif. Saisie hors ligne et synchronisation : avec l'application mobile (V6).
- **Numéros du pays** : liste volontairement courte, rappel « à vérifier avant le départ » ; à compléter par l'établissement.
- **Bloquer l'appel de départ** : le blocage lui-même appartient au lot V3 (en PR) ; V4b n'expose que le port.

## 3. Compteurs

Migration **741** (`ent_san_sortie_pai_decision`, `ent_san_sortie_secours`), fin de tableau (règle 38), `MIGRATION_TAG` inchangé. Tables avec RLS : base ENT **+ 2**. Registre des données : 2 lignes `sante`.

## 4. Tests

`tests_sante_s7.rs` : qui décide et qui ne décide pas, décision invalide, élève hors sortie ou sans PAI, dernière décision qui fait foi, ajout seul en base ; premiers secours (état de la sortie, rôles, codes seulement, heure future, participant, lecture, ajout seul) ; numéros du pays (Espagne, pays inconnu) ; trousses à emporter (rôles, décompte avant et après l'emport). Règles pures : `sante_s7_pays.rs`.
