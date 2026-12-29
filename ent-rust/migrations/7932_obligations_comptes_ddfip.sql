-- 7932 — Envoi du compte de résultat à la direction des finances publiques (code de l'éducation, art. R442-18 :
-- établissements sous contrat d'association, dans les trois mois de la clôture de l'exercice). L'organisme gestionnaire
-- envoie lui-même ; l'ENT garde la trace (quand, référence, qui). Ajout seul. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_envoi_ddfip (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    envoye_le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 1 AND 80),
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_envoi_ddfip_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_cg_envoi_ddfip_idx ON public.ent_cg_envoi_ddfip (etablissement_id, exercice_id);

CREATE OR REPLACE FUNCTION public.ent_cg_envoi_ddfip_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'envois à la direction des finances publiques : ajout seul' USING ERRCODE = '23514';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_envoi_ddfip_ajout_seul ON public.ent_cg_envoi_ddfip;
CREATE TRIGGER ent_cg_envoi_ddfip_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_envoi_ddfip
    FOR EACH ROW EXECUTE FUNCTION public.ent_cg_envoi_ddfip_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_cg_envoi_ddfip']);
