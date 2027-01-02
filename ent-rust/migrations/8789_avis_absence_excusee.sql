-- Un avis d'absence pas encore parti peut être annulé parce que la vie scolaire a excusé l'absence.
ALTER TABLE ent_asd_avis_demi_journee DROP CONSTRAINT IF EXISTS ent_asd_avis_demi_journee_cause_code_check;
ALTER TABLE ent_asd_avis_demi_journee ADD CONSTRAINT ent_asd_avis_demi_journee_cause_code_check
    CHECK (cause_code IS NULL OR cause_code IN
        ('correction', 'neutralisation', 'localisation', 'retard', 'present', 'sujet_gele', 'urgence', 'excusee'));
