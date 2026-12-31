-- 8108 — Socle 49 (paie), RH2 et RH6 : autorisation de cumul d'un agent public (R-RH44, RHP-273) et périodes de protection
-- (R-RH43, RHP-272). Aucune donnée médicale : un motif codé et des dates (R-RH6). Rejouable.

SELECT public.ent_rh_journal_autoriser('cumul_autorisation_enregistree,periode_protegee_declaree,periode_protegee_avis,periode_protegee_annulee');

CREATE TABLE IF NOT EXISTS public.ent_rh_cumul_autorisation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    piece_ref TEXT NOT NULL CHECK (char_length(btrim(piece_ref)) BETWEEN 3 AND 160),
    enregistre_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_cumul_autorisation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_cumul_autorisation_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_cumul_autorisation_dates_chk CHECK (au >= du)
);

CREATE TABLE IF NOT EXISTS public.ent_rh_periode_protegee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (motif IN ('maternite', 'paternite', 'at_mp', 'mandat', 'autre')),
    du DATE NOT NULL,
    fin_fait DATE NOT NULL,
    fin_protection DATE NOT NULL,
    avis_juridique TEXT CHECK (avis_juridique IS NULL OR char_length(btrim(avis_juridique)) BETWEEN 10 AND 500),
    avis_par_user_id UUID REFERENCES public.ent_user (id),
    avis_le TIMESTAMPTZ,
    declaree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    declaree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ,
    CONSTRAINT ent_rh_periode_protegee_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_periode_protegee_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_periode_protegee_dates_chk CHECK (fin_fait >= du AND fin_protection >= fin_fait),
    CONSTRAINT ent_rh_periode_protegee_avis_chk CHECK ((avis_juridique IS NULL) = (avis_le IS NULL))
);

SELECT ent_rls_poser(ARRAY['ent_rh_cumul_autorisation', 'ent_rh_periode_protegee']);
