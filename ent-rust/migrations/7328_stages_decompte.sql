-- 7328 — Socle 39, lot ST5 : semaines de stage dues par classe (libellé porté par la fiche élève) et décompte certifié par élève (STG-287, STG-288).
-- Le décompte est calculé depuis les attestations signées ; chaque certification ajoute une ligne (historique).

CREATE TABLE IF NOT EXISTS public.ent_stage_semaines_dues (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    classe TEXT NOT NULL CHECK (char_length(btrim(classe)) BETWEEN 1 AND 40),
    semaines SMALLINT NOT NULL CHECK (semaines BETWEEN 1 AND 60),
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_semaines_dues_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_semaines_dues_classe_uq UNIQUE (etablissement_id, classe)
);

CREATE TABLE IF NOT EXISTS public.ent_stage_decompte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    semaines_dixiemes INTEGER NOT NULL CHECK (semaines_dixiemes >= 0),
    jours_effectifs INTEGER NOT NULL CHECK (jours_effectifs >= 0),
    semaines_dues SMALLINT,
    attestations UUID[] NOT NULL DEFAULT '{}',
    certifie_par UUID NOT NULL,
    certifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_decompte_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_decompte_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_decompte_eleve_idx
    ON public.ent_stage_decompte (etablissement_id, eleve_id, certifie_le DESC);

SELECT ent_rls_poser(ARRAY['ent_stage_semaines_dues', 'ent_stage_decompte']);
