# Socle 37, lot OR0 : vœux d'orientation fermés à la famille, écriture atomique — livraison

Conception : `37_ORIENTATION.md` §2.2 (OD1, OD2), §24.1.

## Ce qui est fait
- **OD1** : `poser_voeu_for_actor` et `retirer_voeu_for_actor` refusent le **parent** et l'**élève** (refus explicite 403 « La saisie des vœux passe par la fiche de dialogue »). Le personnel qui gère les élèves garde l'écriture des vœux.
- **OD2** : l'écriture du vœu, son **journal** (`ent_journal_modif`, domaine `voeux`, `voeu_pose` / `voeu_retire`) et l'**événement** `ins.voeu` partent dans **une seule transaction** (`tx.publier`). Le retrait est lui aussi journalisé (identifiants et rang, aucun contenu libre).
- Test `or0_voeux_fermes_a_la_famille_journal_et_evenement_atomiques` : parent et élève refusés, rien d'écrit ; personnel : vœu, journal et événement ; retrait journalisé, puis introuvable.

## Choix par défaut (D-069)
1. La lecture des vœux par la famille et l'élève est inchangée (ils voient les vœux de l'élève).
2. La fiche de dialogue (socle 23, lot B8) reprend la saisie familiale ; en attendant, la famille n'a plus d'écriture directe.
3. `PERSONAS_37.md` et `37_ORIENTATION.md` sont repris de la branche de conception `ent-socle-37-38-conception`.
