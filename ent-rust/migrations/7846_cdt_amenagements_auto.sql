-- Socle 20, CDT-266 : les aménagements de délai s'appliquent par défaut à chaque travail publié (réglage de l'établissement),
-- et le professeur les lève pour un élève sur un travail.
ALTER TABLE ent_cdt_reglage ADD COLUMN IF NOT EXISTS amenagements_auto BOOLEAN NOT NULL DEFAULT true;

CREATE TABLE IF NOT EXISTS ent_cdt_amenagement_leve (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    travail_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    par_user_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (travail_id, eleve_id),
    CONSTRAINT ent_cdt_amenagement_leve_travail_fk FOREIGN KEY (etablissement_id, travail_id)
        REFERENCES ent_cdt_travail (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cdt_amenagement_leve_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES ent_eleve (id, etablissement_id) ON DELETE RESTRICT
);
SELECT ent_rls_poser(ARRAY['ent_cdt_amenagement_leve']);
