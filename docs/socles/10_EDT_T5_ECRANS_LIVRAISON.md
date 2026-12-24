# Socle 10 — lot T5, écrans de publication des versions (livraison)

Écran `/web/edt/publications` (module `ent-web-app/src/modules/edt_publication/`, client `ent-web-api/src/edt_publication.rs`, types `ent-types::edt_t5`). Routes d'`ent-api` inchangées (`edt_t5.rs`).

## Ce qui est fait
- Historique des versions d'une année (état, validité, faits datés, motif d'un forçage).
- Contrôles (bloquants / avertissements) et aperçu **sans écriture**, avec le nombre de séances créées, retirées, modifiées, de messages à envoyer, de modifications ponctuelles à revoir.
- Publier (deux temps ou un temps, provisoire, temporaire avec date de fin, effet le jour même avec motif), diffuser, retirer l'annonce, revenir à la version précédente, après confirmation écrite de ses effets.
- Les contrôles bloquants d'un 409 sont listés ; l'écran ne calcule ni la date d'effet ni un contrôle.
- Comparaison de deux versions (cours ajoutés, retirés, modifiés, avec positions avant / après).
- Menu « Publication EDT » selon `edt.publication_lire` ; boutons d'écriture selon `edt.publier` et `edt.revenir_version` (le serveur reste juge).

## Non fait
- Réglage de l'instant de diffusion (`POST /edt/versions/{id}/diffusion`) : demande de choisir un fuseau ; la diffusion se règle par le délai par défaut ou « Diffuser maintenant ».
- Version individuelle d'un élève (`POST /edt/individuelles`, EDT-156) : demande un sélecteur d'élève et de motif du socle 5.
- Diffusion des versions échues (`POST /edt/publications/diffuser-echues`) : tâche de fond, pas un écran.
- Aucun test contre le backend ni navigateur (clavier, 375 px, axe-core) : à faire avec le pilote de la CI.
