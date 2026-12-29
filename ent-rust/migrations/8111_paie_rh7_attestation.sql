-- 8111 — Socle 49 (paie), RH7 (RHP-266) : attestation trimestrielle santé et sécurité au travail, du directeur au président.
-- Des comptes agrégés seulement, aucune personne. Rejouable.

SELECT public.ent_rh_journal_autoriser('attestation_sst_signee,attestation_sst_recue');

CREATE TABLE IF NOT EXISTS public.ent_rh_sst_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee INT NOT NULL CHECK (annee BETWEEN 2020 AND 2200),
    trimestre INT NOT NULL CHECK (trimestre BETWEEN 1 AND 4),
    duerp_date DATE,
    accidents BIGINT NOT NULL CHECK (accidents >= 0),
    accidents_non_declares BIGINT NOT NULL CHECK (accidents_non_declares >= 0),
    visites_en_retard BIGINT NOT NULL CHECK (visites_en_retard >= 0),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) BETWEEN 3 AND 800),
    signee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    signee_le TIMESTAMPTZ NOT NULL,
    recue_par_user_id UUID REFERENCES public.ent_user (id),
    recue_le TIMESTAMPTZ,
    CONSTRAINT ent_rh_sst_attestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_sst_attestation_trimestre_uq UNIQUE (etablissement_id, annee, trimestre),
    CONSTRAINT ent_rh_sst_attestation_deux_chk CHECK (recue_par_user_id IS NULL OR recue_par_user_id <> signee_par_user_id)
);

SELECT ent_rls_poser(ARRAY['ent_rh_sst_attestation']);
