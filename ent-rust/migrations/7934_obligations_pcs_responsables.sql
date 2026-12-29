-- 7934 — Profession des responsables d'élèves : catégorie socioprofessionnelle (codes de la fiche de renseignements de
-- l'Éducation nationale, dérivés de la PCS de l'Insee), qui sert à l'indice de position sociale de l'établissement.
-- Donnée facultative, corrigeable et effaçable ; une ligne par personne. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_personne_pcs (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    personne_id UUID NOT NULL REFERENCES public.ent_personne (id) ON DELETE CASCADE,
    code SMALLINT NOT NULL CHECK (code BETWEEN 10 AND 99),
    profession TEXT CHECK (profession IS NULL OR char_length(btrim(profession)) BETWEEN 1 AND 120),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, personne_id)
);

SELECT public.ent_rls_poser(ARRAY['ent_personne_pcs']);
