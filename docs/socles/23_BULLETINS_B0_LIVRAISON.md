# Socle 23 — lot B0 « correctifs urgents du conseil et du bulletin » : livraison (première partie)

**Date :** 2026-12-04 — **Branche :** `claude/bulletins-b0` (empilée sur C3a, PR 268) — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* ; CI : voir la PR ; non validé par Florian ; non prêt pilote. Migration **2460** (plage 2460–2479 du socle 23).

## 1. Corrigé dans cette partie
| Défaut | Correction |
|---|---|
| **BD1** décision du conseil écrasée sans trace | journal `ent_conseil_classe_dossier_journal` en ajout seul, alimenté par déclencheur à chaque changement réel (appréciation, mention, décision, avis d'orientation) ; une décision identique redéposée ne crée rien |
| **BD1** aucun verrou | une décision **déjà prise** d'un conseil `tenu` ne se modifie plus, ni par le service ni par la base ; une décision ne se supprime jamais |
| **BD2** bulletin qui imprime des décisions provisoires | la génération ne lit que les décisions d'un conseil **tenu** ; sinon bulletin sans rubrique du conseil (CB-31) |
| **BD4** aucun écran ne tenait un conseil | `POST /evaluations/conseils/{id}/tenir` et bouton « Conseil tenu » avec confirmation (`/web/evaluations/conseils/{id}`) ; voir §1 bis |
| **BD5** `ON DELETE CASCADE` du vœu vers l'avis | `RESTRICT` : supprimer un vœu portant un avis du conseil est refusé (conflit) |

## 1 bis. « Conseil tenu » (BD4)
- **Droit** : direction (`bulletins.publier`) ou professeur principal de la classe (`eva_peut_decider`), vérifié par le serveur ; l'écran suit `peut_decider`. L'ancienne route `POST /conseils-classe/{id}/tenir` passe par la même commande : `conseils.gerer` seul (CPE, secrétariat, tout professeur de la classe) ne suffit plus. Un conseil historique sans classe du référentiel n'est tenu que par la direction.
- **Transaction** : ligne du conseil verrouillée (aussi par chaque décision), statut et événement `conseil.tenu` (acteur, nombre de décisions) écrits ensemble. Déjà tenu : réponse normale, sans second événement. Annulé : conflit.
- **Version** : l'écran renvoie `decisions_le` (dernière décision lue) ; une décision enregistrée depuis par quelqu'un d'autre donne un conflit, rien n'est figé. L'ancienne route ne transmet pas de version.
- **Écran** : la confirmation compte les élèves sans décision. Une fois tenu, les formulaires des décisions prises disparaissent ; un élève sans décision peut encore en recevoir une (§2, point 1) ; les avis sur les vœux restent modifiables jusqu'à la publication du bulletin, comme avant.
- **Bulletins** : si aucun conseil n'est tenu, l'écran avertit avant la génération et après (`conseil_non_tenu` du rapport), sans bloquer.
- **Limite** : aucune réouverture avant le lot B1 ; une erreur figée est définitive d'ici là.
- **Tests** : `ent-db/src/tests_bulletins_b0.rs`, `ent-api/tests/recette_personas_1.rs` (`rp1_c22`), `ent-web-server/tests/evaluations.rs`, modèle d'écran `evaluations/modele.rs`. Les tests sur base sont à jouer par la CI.

## 2. Décisions prises sans question
1. Le verrou ne porte que sur une décision **déjà prise** (`decided_at`) : la voie historique « tenir puis décider » (dossier ouvert après la tenue) reste possible, le scénario existant `decision_conseil_classe_publiee_notifie_la_famille` en dépend. Le verrou complet avec réouverture motivée vient avec B1 (états du conseil).
2. L'élève d'un dossier peut changer (fusion de deux fiches), pas le conseil.

## 3. Reste du lot B0
BD3 (la famille lit la version publiée figée), BD6 (décider réservé à la présidence), BD9 (applis mobiles), et les autres défauts BD7 à BD14.

## 4. BD3 (complément du 2026-12-30)
La route historique des appréciations et des évaluations de compétences sert à la famille et à l'élève l'état **publié** :
appréciations tirées du contenu figé du bulletin en vigueur ; compétences remises à leur valeur à la date de
publication (journal `ent_competence_evaluation_journal`), celles créées depuis étant tues. Les périodes publiées par un
ancien document sans bulletin restent lues en direct. Une réécriture identique garde sa date de saisie.
