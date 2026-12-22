# 6437 : index de `ent_edt_seance.remplacee_par_id`

Chargeur de démo (PR 731), mais le défaut touche aussi l'application : régénérer des séances après un changement de
calendrier supprime des lignes, et la clé étrangère `remplacee_par_id` (mise à NULL) relisait toute la table à chaque
ligne. Constaté : `statement_timeout` sur 4 000 séances. Aucune table ni donnée modifiée.
