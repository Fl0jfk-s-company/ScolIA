# Socle 42 — lot V12a : cadre de l'IA (livraison)

Conception : `42_SORTIES_VOYAGES.md` §18, R-SV34. Migration **740**. Aucun fournisseur d'IA n'est branché (Mistral à l'étude, sous réserve de garanties contractuelles) : ce lot pose le cadre qui doit exister avant tout appel.

## Livré (implémenté, testé en CI)
- Contextes **minimisés** sous les droits de l'utilisateur : `prochaine_etape` (N0, effectifs agrégés, tous ceux qui voient la sortie), `rediger_circulaire` (N0, faits seuls, organisateur), `proposer_rattachement` (N1, objet/extrait seulement si l'expéditeur est connu de l'annuaire, liste réduite des séjours en préparation).
- **Contrôle d'une proposition** de rattachement : retenue seulement si le séjour est dans la liste donnée ; le courrier n'est jamais modifié (la file de tri décide). Test d'injection.
- **Journal** des appels (`ent_sortie_ia_appel`, ajout seul) : capacité, sortie, auteur, taille, issue ; jamais le contenu.
- Tests : aucun nom d'élève ni contact dans les contextes ; expéditeur inconnu non transmis.

## Non fait (proposé)
- Branchement d'un fournisseur et du crate `ent-ia` ; routes HTTP ; capacités `lire_devis`, `preremplir_budget`, `rediger_publication`, `brouillon_relance`, `creer_brouillon`, image de couverture.
- Statut : implémenté et testé, pas validé métier ni prêt pilote.
