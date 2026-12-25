-- La suppression de séances (jours devenus fériés ou de vacances) déclenche, pour chaque ligne, la mise à NULL de
-- `remplacee_par_id` chez les autres séances : sans index, chaque ligne supprimée relit toute la table et la
-- régénération dépasse le délai des requêtes.
CREATE INDEX IF NOT EXISTS ent_edt_seance_remplacee_par_idx
    ON ent_edt_seance (remplacee_par_id) WHERE remplacee_par_id IS NOT NULL;
