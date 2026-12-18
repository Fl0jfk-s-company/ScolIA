-- 2945 — Socle 47 (pilotage), lot PI1 (réserve de contre-revue) : tout changement de paramètre d'indicateur (masquage, seuil k) laisse une
-- trace en ajout seul (qui, quand, avant, après). Alimenté par un déclencheur : aucun chemin d'écriture n'y échappe. Additive et rejouable.

ALTER TABLE public.pil_parametre_indicateur ADD COLUMN IF NOT EXISTS modifie_par_user_id UUID;

CREATE TABLE IF NOT EXISTS public.pil_parametre_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL REFERENCES public.ref_pil_indicateur (code),
    acteur_user_id UUID,
    masque_avant BOOLEAN,
    masque_apres BOOLEAN NOT NULL,
    k_avant SMALLINT,
    k_apres SMALLINT,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS pil_parametre_journal_idx ON public.pil_parametre_journal (etablissement_id, indicateur_code, le);

CREATE OR REPLACE FUNCTION public.ent_trg_pil_parametre_trace() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO public.pil_parametre_journal (id, etablissement_id, indicateur_code, acteur_user_id, masque_apres, k_apres)
        VALUES (gen_random_uuid(), NEW.etablissement_id, NEW.indicateur_code, NEW.modifie_par_user_id, NEW.masque, NEW.k);
    ELSE
        INSERT INTO public.pil_parametre_journal (id, etablissement_id, indicateur_code, acteur_user_id, masque_avant, masque_apres, k_avant, k_apres)
        VALUES (gen_random_uuid(), NEW.etablissement_id, NEW.indicateur_code, NEW.modifie_par_user_id, OLD.masque, NEW.masque, OLD.k, NEW.k);
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS pil_parametre_trace ON public.pil_parametre_indicateur;
CREATE TRIGGER pil_parametre_trace AFTER INSERT OR UPDATE ON public.pil_parametre_indicateur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pil_parametre_trace();

CREATE OR REPLACE FUNCTION public.ent_trg_pil_parametre_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS pil_parametre_journal_ajout_seul ON public.pil_parametre_journal;
CREATE TRIGGER pil_parametre_journal_ajout_seul BEFORE UPDATE OR DELETE ON public.pil_parametre_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pil_parametre_journal_ajout_seul();
DROP TRIGGER IF EXISTS pil_parametre_journal_sans_truncate ON public.pil_parametre_journal;
CREATE TRIGGER pil_parametre_journal_sans_truncate BEFORE TRUNCATE ON public.pil_parametre_journal
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_pil_parametre_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['pil_parametre_journal']);
