-- 8109 — Socle 49 (paie), RH4 : nuits et astreintes de l'internat lues du socle 41 (R-RH50, RHP-278), temps partiel
-- thérapeutique avec reprise à signaler (RHP-277). Aucune donnée médicale : dates et quotité seulement. Rejouable.

SELECT public.ent_rh_journal_autoriser('tpt_declare,tpt_reprise_signalee');

ALTER TABLE public.ent_rh_variable DROP CONSTRAINT IF EXISTS ent_rh_variable_source_type_check;
ALTER TABLE public.ent_rh_variable ADD CONSTRAINT ent_rh_variable_source_type_check
    CHECK (source_type IN ('absp_element', 'rh_heure', 'decision', 'manuelle', 'internat_nuit', 'internat_astreinte', 'tpt'));
ALTER TABLE public.ent_rh_variable DROP CONSTRAINT IF EXISTS ent_rh_variable_source_chk;
ALTER TABLE public.ent_rh_variable ADD CONSTRAINT ent_rh_variable_source_chk
    CHECK ((source_type IN ('absp_element', 'rh_heure', 'internat_nuit', 'internat_astreinte', 'tpt')) = (source_id IS NOT NULL));

CREATE TABLE IF NOT EXISTS public.ent_rh_tpt (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    -- Part du temps de travail effectuée, en millionièmes (500000 = 50 %).
    quotite_pm INT NOT NULL CHECK (quotite_pm BETWEEN 100000 AND 900000),
    reprise_signalee_le DATE,
    declare_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_tpt_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_tpt_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_tpt_dates_chk CHECK (au >= du AND au - du <= 1100)
);

SELECT ent_rls_poser(ARRAY['ent_rh_tpt']);
