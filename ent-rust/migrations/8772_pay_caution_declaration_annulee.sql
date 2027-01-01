-- 8772 — Socle 25 (P7) : une déclaration de caution saisie à tort (faute de frappe) s'annule avec son motif. La déclaration
-- reste telle quelle ; l'annulation s'ajoute à côté, une seule fois, et ne compte plus dans ce qui peut être rendu.
CREATE TABLE IF NOT EXISTS public.ent_pay_caution_annulation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    declaration_id UUID NOT NULL REFERENCES public.ent_pay_caution_declaree (id),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    annule_par UUID NOT NULL REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_caution_annulation_uq UNIQUE (etablissement_id, declaration_id)
);

CREATE OR REPLACE FUNCTION public.ent_pay_caution_annulation_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_pay_caution_annulation : ajout seul' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_caution_annulation_ajout_seul_trg ON public.ent_pay_caution_annulation;
CREATE TRIGGER ent_pay_caution_annulation_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_pay_caution_annulation
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_caution_annulation_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_pay_caution_annulation']);
