-- 7321 — Socle 39, lot ST4 : visites et contacts de suivi d'un stage (`39_STAGES.md` §13.5, STG-270, 273, 276 à 279).
-- Une visite est prévue, faite (avec son compte rendu court) ou annulée (avec son motif) : rien ne s'efface.
-- Additive, rejouable, RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_stage_visite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('debut', 'suivi', 'rencontre', 'evaluation', 'supplementaire')),
    modalite TEXT NOT NULL CHECK (modalite IN ('sur_place', 'telephone', 'visio')),
    statut TEXT NOT NULL DEFAULT 'prevue' CHECK (statut IN ('prevue', 'faite', 'annulee')),
    prevue_le DATE NOT NULL,
    faite_le DATE,
    motif_supplement TEXT CHECK (motif_supplement IS NULL OR char_length(motif_supplement) <= 500),
    motif_distance TEXT CHECK (motif_distance IS NULL OR char_length(motif_distance) <= 500),
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR char_length(motif_annulation) <= 500),
    compte_rendu TEXT CHECK (compte_rendu IS NULL OR char_length(compte_rendu) <= 3000),
    presence_constatee BOOLEAN,
    securite_ok BOOLEAN,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    faite_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_visite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_visite_faite_chk CHECK ((statut = 'faite') = (faite_le IS NOT NULL)),
    CONSTRAINT ent_stage_visite_supplement_chk CHECK (type <> 'supplementaire' OR motif_supplement IS NOT NULL),
    CONSTRAINT ent_stage_visite_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_visite_stage_idx ON public.ent_stage_visite (etablissement_id, stage_id, prevue_le);
CREATE INDEX IF NOT EXISTS ent_stage_visite_prevues_idx
    ON public.ent_stage_visite (etablissement_id, prevue_le) WHERE statut = 'prevue';

SELECT ent_rls_poser(ARRAY['ent_stage_visite']);
