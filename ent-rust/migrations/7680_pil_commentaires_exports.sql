-- 7680 — Socle 47 (pilotage), lot PI5 : commentaires de contexte sur une période et journal des exports (`47_PILOTAGE.md` §10.3, IND-225 à 227).
-- Un commentaire se retire, il ne s'efface pas. Le journal des exports est en ajout seul : qui, quand, quel indicateur, jamais les valeurs.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.pil_commentaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    indicateur_code TEXT CHECK (indicateur_code IS NULL OR char_length(indicateur_code) BETWEEN 1 AND 80),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    retire_par_user_id UUID,
    CONSTRAINT pil_commentaire_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS pil_commentaire_periode_idx ON public.pil_commentaire (etablissement_id, periode_id);

CREATE TABLE IF NOT EXISTS public.pil_export (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    periode_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_export_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS pil_export_idx ON public.pil_export (etablissement_id, cree_le DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_pil_export_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'pil_export est en ajout seul';
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS pil_export_ajout_seul ON public.pil_export;
CREATE TRIGGER pil_export_ajout_seul BEFORE UPDATE OR DELETE ON public.pil_export
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pil_export_ajout_seul();

SELECT ent_rls_poser(ARRAY['pil_commentaire', 'pil_export']);
