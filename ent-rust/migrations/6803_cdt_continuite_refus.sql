-- EQ104 : une proposition de suivi à distance écartée ne revient pas pour la même absence. Rejouable.
CREATE TABLE IF NOT EXISTS ent_cdt_continuite_refus (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    refuse_par_user_id UUID NOT NULL,
    refuse_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id, du),
    CONSTRAINT ent_cdt_continuite_refus_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES ent_eleve (id, etablissement_id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['ent_cdt_continuite_refus']);
