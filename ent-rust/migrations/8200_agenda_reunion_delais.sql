-- 8200 — Socle 19, lot AG7 : délai de convocation réglable par type de réunion (R-AG10), motif d'urgence et
-- relance des participants sans réponse. Additive, rejouable.

CREATE TABLE IF NOT EXISTS ent_reunion_delai (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_reunion TEXT NOT NULL CHECK (type_reunion IN (
        'equipe', 'conseil_pedagogique', 'equipe_educative', 'parents', 'instance', 'autre')),
    delai_jours SMALLINT NOT NULL CHECK (delai_jours BETWEEN 0 AND 60),
    -- Délai minimal en urgence motivée ; NULL : pas d'urgence possible sous le délai.
    urgence_jours SMALLINT CHECK (urgence_jours IS NULL OR (urgence_jours >= 0 AND urgence_jours <= delai_jours)),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, type_reunion)
);

ALTER TABLE ent_reunion ADD COLUMN IF NOT EXISTS urgence_motif TEXT
    CHECK (urgence_motif IS NULL OR length(urgence_motif) <= 300);
ALTER TABLE ent_reunion ADD COLUMN IF NOT EXISTS relancee_le TIMESTAMPTZ;

SELECT ent_rls_poser(ARRAY['ent_reunion_delai']);
