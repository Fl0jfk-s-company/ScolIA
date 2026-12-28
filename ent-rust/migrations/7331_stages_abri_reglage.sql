-- 7331 — Socle 39, lot ST3a : réglages de la mise à l'abri (numéro national affiché à l'élève, astreinte de
-- l'établissement, STG-333). Sans ligne : 119, pas d'astreinte. Additive, rejouable, RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_stage_abri_reglage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero_national TEXT NOT NULL DEFAULT '119' CHECK (numero_national IN ('119', '3018', '3919')),
    astreinte_courriel TEXT CHECK (astreinte_courriel IS NULL OR char_length(astreinte_courriel) <= 254),
    astreinte_telephone TEXT CHECK (astreinte_telephone IS NULL OR char_length(astreinte_telephone) <= 30),
    modifie_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_abri_reglage_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_abri_reglage_etab_uq UNIQUE (etablissement_id)
);

SELECT ent_rls_poser(ARRAY['ent_stage_abri_reglage']);
