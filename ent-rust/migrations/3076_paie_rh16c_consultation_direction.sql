-- 3076 — Socle 49 (paie), lot RH16c : journal des consultations d'un bulletin individuel par la direction (RHP-193, R-RH35).
-- La direction ne lit un bulletin qu'une personne à la fois, avec un motif obligatoire, et le salarié peut voir qui a lu son bulletin.
-- Ajout seul. Aucune donnée du bulletin n'est recopiée ici (identifiant et motif seulement). Aucune colonne JSON (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin_consultation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL,
    consulte_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 10 AND 500),
    consulte_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_bulletin_consultation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_bulletin_consultation_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_paie_bulletin_consultation_bulletin_idx
    ON public.ent_paie_bulletin_consultation (etablissement_id, bulletin_id, consulte_le);
CREATE INDEX IF NOT EXISTS ent_paie_bulletin_consultation_acteur_idx
    ON public.ent_paie_bulletin_consultation (etablissement_id, consulte_par_user_id, consulte_le);

DROP TRIGGER IF EXISTS ent_paie_bulletin_consultation_ajout_seul ON public.ent_paie_bulletin_consultation;
CREATE TRIGGER ent_paie_bulletin_consultation_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_paie_bulletin_consultation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_paie_bulletin_consultation_sans_truncate ON public.ent_paie_bulletin_consultation;
CREATE TRIGGER ent_paie_bulletin_consultation_sans_truncate BEFORE TRUNCATE ON public.ent_paie_bulletin_consultation
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_paie_bulletin_consultation']);
