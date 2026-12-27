-- 7329 — Socle 39, lot ST5 : évaluation de l'accueil par l'élève (C. éduc. L124-4, STG-289). Sans effet sur son
-- évaluation ; lue seulement en agrégat par organisme, jamais par l'organisme.

CREATE TABLE IF NOT EXISTS public.ent_stage_avis_accueil (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    accueil SMALLINT NOT NULL CHECK (accueil BETWEEN 1 AND 4),
    encadrement SMALLINT NOT NULL CHECK (encadrement BETWEEN 1 AND 4),
    activites SMALLINT NOT NULL CHECK (activites BETWEEN 1 AND 4),
    securite SMALLINT NOT NULL CHECK (securite BETWEEN 1 AND 4),
    recommande BOOLEAN NOT NULL,
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) <= 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_avis_accueil_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_avis_accueil_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_avis_accueil_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_stage_avis_accueil_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_stage_avis_accueil']);
