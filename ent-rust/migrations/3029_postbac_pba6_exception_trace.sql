-- 3029 — Socle 51, lot PBA6 (correctif de la contre-revue) : une exception individuelle d'alternance qui en remplace une autre du même
-- jour ne l'efface plus sans trace. Journal en ajout seul alimenté par un déclencheur (aucun chemin d'écriture n'y échappe).
-- Additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_alternance_exception_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    jour DATE NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('pose', 'remplace', 'retire')),
    lieu_avant TEXT,
    lieu_apres TEXT,
    motif_avant TEXT,
    motif_apres TEXT,
    acteur_user_id UUID,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_alternance_exception_journal_idx
    ON public.ent_alternance_exception_journal (etablissement_id, eleve_id, jour, le);

CREATE OR REPLACE FUNCTION public.ent_trg_alternance_exception_trace() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO public.ent_alternance_exception_journal
            (id, etablissement_id, eleve_id, jour, action, lieu_apres, motif_apres, acteur_user_id)
        VALUES (gen_random_uuid(), NEW.etablissement_id, NEW.eleve_id, NEW.jour, 'pose', NEW.lieu, NEW.motif, NEW.cree_par_user_id);
        RETURN NEW;
    ELSIF TG_OP = 'UPDATE' THEN
        INSERT INTO public.ent_alternance_exception_journal
            (id, etablissement_id, eleve_id, jour, action, lieu_avant, lieu_apres, motif_avant, motif_apres, acteur_user_id)
        VALUES (gen_random_uuid(), NEW.etablissement_id, NEW.eleve_id, NEW.jour, 'remplace', OLD.lieu, NEW.lieu, OLD.motif, NEW.motif, NEW.cree_par_user_id);
        RETURN NEW;
    END IF;
    INSERT INTO public.ent_alternance_exception_journal
        (id, etablissement_id, eleve_id, jour, action, lieu_avant, motif_avant)
    VALUES (gen_random_uuid(), OLD.etablissement_id, OLD.eleve_id, OLD.jour, 'retire', OLD.lieu, OLD.motif);
    RETURN OLD;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_alternance_exception_trace ON public.ent_alternance_exception;
CREATE TRIGGER ent_alternance_exception_trace AFTER INSERT OR UPDATE OR DELETE ON public.ent_alternance_exception
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_alternance_exception_trace();

CREATE OR REPLACE FUNCTION public.ent_trg_alternance_exception_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_alternance_exception_journal_ajout_seul ON public.ent_alternance_exception_journal;
CREATE TRIGGER ent_alternance_exception_journal_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_alternance_exception_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_alternance_exception_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_alternance_exception_journal_sans_truncate ON public.ent_alternance_exception_journal;
CREATE TRIGGER ent_alternance_exception_journal_sans_truncate BEFORE TRUNCATE ON public.ent_alternance_exception_journal
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_alternance_exception_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_alternance_exception_journal']);
