-- 6810 — Facturation : tarif d'un élève corrigé à la main (motif, trace) et accord du payeur avant de déduire une avance.
-- Additive et rejouable.

ALTER TABLE ent_fin_parametres ADD COLUMN IF NOT EXISTS accord_payeur_credit BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS public.ent_fin_tarif_force (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_scolaire TEXT NOT NULL,
    eleve_id UUID NOT NULL,
    article_id UUID NOT NULL REFERENCES public.ent_fin_article (id),
    montant_annuel_centimes BIGINT NOT NULL CHECK (montant_annuel_centimes BETWEEN 1 AND 100000000),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_par UUID,
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_tarif_force_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_tarif_force_actif_uq
    ON public.ent_fin_tarif_force (etablissement_id, annee_scolaire, eleve_id, article_id) WHERE retire_le IS NULL;
SELECT public.ent_rls_poser(ARRAY['ent_fin_tarif_force']);

-- Accord d'un foyer pour que ses avances soient déduites de ses factures (retirable à tout moment).
CREATE TABLE IF NOT EXISTS public.ent_fin_credit_accord (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    donne_par UUID NOT NULL,
    donne_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    par_le_service BOOLEAN NOT NULL,
    PRIMARY KEY (etablissement_id, foyer_id),
    CONSTRAINT ent_fin_credit_accord_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE CASCADE
);
SELECT public.ent_rls_poser(ARRAY['ent_fin_credit_accord']);
