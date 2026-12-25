-- 6910 — Socle 15 : familles déjà prévenues depuis la fiche d'une absence (une fois par absence et par compte).
-- Le message lui-même est dans les notifications. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_absp_avis_famille (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    absence_id UUID NOT NULL,
    user_id UUID NOT NULL,
    envoye_par_user_id UUID NOT NULL,
    envoye_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, absence_id, user_id),
    CONSTRAINT ent_absp_avis_famille_absence_fk FOREIGN KEY (etablissement_id, absence_id)
        REFERENCES ent_absp_absence (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_absp_avis_famille']);
