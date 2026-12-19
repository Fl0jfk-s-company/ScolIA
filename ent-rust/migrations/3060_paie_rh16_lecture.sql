-- 3060 — Socle 49 (paie), lot RH16 : journal de lecture des bulletins de paie par le salarié (R-RH35 : qui a ouvert quoi, quand).
-- Ajout seul. Aucune donnée du bulletin n'est recopiée ici (seulement l'identifiant). Aucune colonne JSON (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin_lecture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL,
    lu_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    lu_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_bulletin_lecture_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_bulletin_lecture_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_paie_bulletin_lecture_idx ON public.ent_paie_bulletin_lecture (etablissement_id, bulletin_id, lu_le);

DROP TRIGGER IF EXISTS ent_paie_bulletin_lecture_ajout_seul ON public.ent_paie_bulletin_lecture;
CREATE TRIGGER ent_paie_bulletin_lecture_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_paie_bulletin_lecture
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_paie_bulletin_lecture_sans_truncate ON public.ent_paie_bulletin_lecture;
CREATE TRIGGER ent_paie_bulletin_lecture_sans_truncate BEFORE TRUNCATE ON public.ent_paie_bulletin_lecture
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_paie_bulletin_lecture']);
