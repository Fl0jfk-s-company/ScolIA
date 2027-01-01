-- Socle 24, F15 (FAC-245, FAC-246, R-F35, S-185) : comptes protégés (motif obligatoire, direction prévenue).
CREATE TABLE IF NOT EXISTS public.ent_fin_compte_protege (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 300),
    pose_par UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_par UUID,
    leve_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_compte_protege_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_compte_protege_actif_uq
    ON public.ent_fin_compte_protege (etablissement_id, compte_id) WHERE leve_le IS NULL;

-- Les familles du personnel sont protégées d'office ; l'établissement peut le désactiver.
CREATE TABLE IF NOT EXISTS public.ent_fin_protection_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    familles_personnel BOOLEAN NOT NULL DEFAULT TRUE,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT ent_rls_poser(ARRAY['ent_fin_compte_protege', 'ent_fin_protection_reglage']);
