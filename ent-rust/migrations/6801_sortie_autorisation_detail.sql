-- Précisions d'une autorisation permanente de sortie (audit EQ046, EQ056) : jours de la semaine, et écart
-- à la règle du niveau ou du régime accordé par la vie scolaire, avec sa raison et sa date de fin.
-- Rejouable.
CREATE TABLE IF NOT EXISTS ent_sortie_autorisation_detail (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    -- Un bit par jour, lundi = 1 … dimanche = 64. 127 : tous les jours.
    jours SMALLINT NOT NULL DEFAULT 127 CHECK (jours BETWEEN 0 AND 127),
    ecart_motif TEXT CHECK (ecart_motif IS NULL OR length(btrim(ecart_motif)) BETWEEN 1 AND 200),
    ecart_jusqu_au DATE,
    maj_par_user_id UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id),
    CONSTRAINT ent_sortie_autorisation_detail_ecart_chk CHECK ((ecart_motif IS NULL) = (ecart_jusqu_au IS NULL)),
    CONSTRAINT ent_sortie_autorisation_detail_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['ent_sortie_autorisation_detail']);
