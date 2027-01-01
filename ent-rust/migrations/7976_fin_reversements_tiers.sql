-- Socle 24, lot F9 (FAC-240) : ce qui a été reversé à l'organisme pour le compte duquel l'établissement encaisse (APEL,
-- assurance). Une ligne par reversement, jamais modifiée. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_fin_reversement_tiers (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    article_id UUID NOT NULL REFERENCES public.ent_fin_article (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    verse_le DATE NOT NULL,
    reference TEXT NOT NULL CHECK (length(btrim(reference)) BETWEEN 1 AND 120),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_fin_reversement_tiers_idx
    ON public.ent_fin_reversement_tiers (etablissement_id, article_id);

CREATE OR REPLACE FUNCTION public.ent_fin_reversement_tiers_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_fin_reversement_tiers : ajout seul' USING ERRCODE = '23514';
END $$;

DROP TRIGGER IF EXISTS ent_fin_reversement_tiers_garde_trg ON public.ent_fin_reversement_tiers;
CREATE TRIGGER ent_fin_reversement_tiers_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_reversement_tiers
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_reversement_tiers_garde();

SELECT public.ent_rls_poser(ARRAY['ent_fin_reversement_tiers']);
