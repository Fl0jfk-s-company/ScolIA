# Socle 33 (visio), lot VI1b : dépôt des salles et des sessions (livraison)

**Date :** 2026-12-06. **Branche :** `claude/project-thread-gb2pp3` (repartie de ENT après #373). **Migration :** aucune (schéma de la 2660).

## Contenu
Module `ent-db/src/visio_vi1.rs` : fonctions de `PgEnt` pour le stockage de la visio.
- `visio_salle_pour_a` : la salle d'un contexte, créée au premier appel, **idempotente** (R-VI1) ; options tirées du cadre `ent_visio::cadre` (salle d'attente, chiffrement, chat) ; journal `salle_creee`.
- `visio_ouvrir_session_a` : une session ouverte à la fois par salle (conflit sinon) ; fin prévue après le début ; salle « ouverte ».
- `visio_entrer_a` : session ouverte exigée ; **personne exclue ⇒ refus** et trace `jeton_refuse` (R-VI3) ; déjà présent ⇒ conflit ; une reconnexion est comptée.
- `visio_sortir_a`, `visio_exclure_a` (motif codé, retour interdit dans la session), `visio_fermer_session_a` (cause codée, sorties de tous, salle de nouveau prête).
- Journal de sécurité en ajout seul pour chaque geste.

Les règles de **décision** (qui peut entrer, composition de la salle, cause de fermeture) restent dans la crate pure `ent-visio` ; les fonctions du dépôt supposent l'acteur déjà autorisé. Les droits (`Action`) et les routes viennent au lot suivant, avec le transport HTTP réel vers LiveKit.

## Vérifications
`cargo check -p ent-db` propre, sans avertissement. Deux tests de base (`tests_visio_vi1::depot`, feature `labo`) : salle idempotente et cadre ; session, entrées, exclusion, fermeture. Non exécutables en local (mémoire) : exécutés en CI.
