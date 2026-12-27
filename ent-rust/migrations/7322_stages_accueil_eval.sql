-- 7322 — Socle 39, lot ST4 : évaluation de l'accueil de l'organisme par le référent (`39_STAGES.md` §13.5, STG-275).
-- Une grille courte par stage (1 : insuffisant, 4 : très bien). Additive, rejouable, RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_stage_accueil_eval (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    encadrement SMALLINT NOT NULL CHECK (encadrement BETWEEN 1 AND 4),
    securite SMALLINT NOT NULL CHECK (securite BETWEEN 1 AND 4),
    activites SMALLINT NOT NULL CHECK (activites BETWEEN 1 AND 4),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) <= 1000),
    evalue_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_accueil_eval_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_accueil_eval_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_accueil_eval_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_stage_accueil_eval']);
