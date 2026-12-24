# Socle 42 — lot V15a : conservation et purge (livraison)

Conception : `42_VOYAGES.md` §21.3, NJ-28, R-S42. Migration **739**.

## Livré (implémenté, testé en CI)
- **Durées de conservation** par catégorie (`CATEGORIES` dans `voyages_conservation.rs`) : défaut dans le code, raccourcissable par l'établissement (jamais allongé). Les pièces comptables (obligation légale, 10 ans) ne se raccourcissent pas.
- **Purge** exécutée depuis la base pour deux catégories : coordonnées de chauffeur des dossiers terminés (rattrapage) et courriers entrants non rattachés échus (pièces comprises ; les clés d'objet à supprimer du stockage sont renvoyées à l'appelant).
- **Trace** de chaque purge en ajout seul (`ent_sortie_purge`) : catégorie, nombre de lignes et d'objets, jour, auteur.
- Routes : `GET /voyages-conservation`, `GET …/echeances`, `GET …/purges`, `PUT /voyages-conservation/{categorie}`, `POST …/{categorie}/purge`. Réservé à la direction (`voyages.valider`).

## Non fait (proposé)
- Purge effective des autres catégories (copies d'identité, fiches hors ligne, journal/photos, autorisations, dossier à 5 ans) : elles relèvent des lots qui portent ces données (V7, V13, socle documents).
- Suppression réelle des objets dans le stockage S3 : à brancher sur le port de stockage ; la purge rend les clés.
- Planification automatique (tâche périodique) : aujourd'hui geste de direction.
- Statut : implémenté et testé, pas validé métier ni prêt pilote.
