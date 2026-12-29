-- 8352 — Socle 39, STG-232 : trace des messages groupés envoyés aux tuteurs d'une période. Écrite avant l'envoi, puis ramenée au
-- nombre de courriels partis ; RLS.
CREATE TABLE IF NOT EXISTS public.ent_stage_message (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 160),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 4000),
    destinataires INTEGER NOT NULL CHECK (destinataires >= 0),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_message_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_message_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.ent_stage_periode (etablissement_id, id) ON DELETE RESTRICT
);
SELECT public.ent_rls_poser(ARRAY['ent_stage_message']);
