# Notes de migration, un fichier par lot (depuis le 2026-12-18)

`docs/socles/MIGRATIONS.md` est **gelé** : plus aucune section n'y est ajoutée (chaque PR portant une migration y
ajoutait une section en fin de fichier, d'où des conflits à chaque versement). La table des plages réservées reste
dans ce fichier ; les nouvelles notes vont ici.

Pour un lot qui ajoute des migrations :

1. déposer le ou les fichiers `.sql` dans `ent-rust/migrations/` (rien d'autre côté code : `ent-db-noyau/build.rs`
   génère `MIGRATIONS` et `MIGRATION_TAG` ; plus de ligne `m!(…)`, plus de constante à tenir à jour) ;
2. écrire la note du lot dans **un fichier à soi** : `docs/socles/migrations/<première migration du lot>.md`
   (même contenu qu'une ancienne section de `MIGRATIONS.md` : numéros, tables, décisions, exceptions D-036) ;
3. ne toucher ni `migrate.rs` ni `migrations_versees.txt` (le pilote fige l'ordre au versement).

Ordre d'application : `migrations_versees.txt` (figé, règle 38), puis les autres fichiers triés par (numéro, nom).
