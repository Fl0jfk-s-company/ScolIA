-- 8754 — Socle 25 (P7) : une caution ne se rend qu'à hauteur de ce qui a été reçu. Une caution reçue hors de l'ENT (ancien
-- logiciel, chèque conservé sans être encaissé) est **déclarée reçue** par une personne habilitée, avec son motif. Ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_pay_caution_declaree (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0 AND montant_centimes <= 100000000),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    declare_par UUID NOT NULL REFERENCES public.ent_user (id),
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_pay_caution_declaree_foyer_idx ON public.ent_pay_caution_declaree (etablissement_id, foyer_id);

CREATE OR REPLACE FUNCTION public.ent_pay_caution_declaree_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_pay_caution_declaree : ajout seul' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_caution_declaree_ajout_seul_trg ON public.ent_pay_caution_declaree;
CREATE TRIGGER ent_pay_caution_declaree_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_pay_caution_declaree
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_caution_declaree_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_pay_caution_declaree']);
