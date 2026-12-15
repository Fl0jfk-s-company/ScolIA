-- 3069 — Socle 49 (paie), lot RH13b : indemnité de congés payés (comparaison maintien / dixième, R-RH59) et provision de congés payés
-- (`docs/socles/49_PAIE.md` §34 ; 48 §35.3 ; K-RH8).
--
-- * `ent_paie_cp_indemnite` : chaque calcul d'indemnité de congés d'un salarié, en AJOUT SEUL : brut de la période de référence,
--   jours pris, maintien, dixième, montant retenu (le plus favorable) et base retenue. Une erreur se corrige par un nouveau calcul.
-- * `ent_paie_provision_cp` : la provision de congés payés et de charges à une date, AGRÉGÉE par employeur (aucune ligne par personne),
--   en ajout seul : effectif, jours, indemnités et charges.
-- * Valeurs légales (dixième, droit annuel) déposées au référentiel daté (RH11) à l'état « saisi » ; le diviseur du jour ouvrable est
--   « À CONFIRMER ». Jamais appliquées sans validation par une autre personne (R-RH53).
-- Montants en centimes, jours en millièmes. Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('indemnite_conges_calculee,provision_cp_calculee');

CREATE TABLE IF NOT EXISTS public.ent_paie_cp_indemnite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    ref_debut DATE NOT NULL,
    ref_fin DATE NOT NULL,
    brut_reference_centimes BIGINT NOT NULL CHECK (brut_reference_centimes >= 0),
    jours_pris_milli BIGINT NOT NULL CHECK (jours_pris_milli > 0 AND jours_pris_milli <= 100000),
    maintien_centimes BIGINT NOT NULL CHECK (maintien_centimes >= 0),
    dixieme_centimes BIGINT NOT NULL CHECK (dixieme_centimes >= 0),
    retenu_centimes BIGINT NOT NULL CHECK (retenu_centimes >= 0),
    base_retenue TEXT NOT NULL CHECK (base_retenue IN ('maintien', 'dixieme')),
    calcule_par UUID NOT NULL REFERENCES public.ent_user (id),
    calcule_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_cp_indemnite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_cp_indemnite_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_cp_indemnite_ref_chk CHECK (ref_fin > ref_debut AND ref_fin - ref_debut <= 366)
);
CREATE INDEX IF NOT EXISTS ent_paie_cp_indemnite_salarie_idx ON public.ent_paie_cp_indemnite (etablissement_id, salarie_id, calcule_le);

CREATE TABLE IF NOT EXISTS public.ent_paie_provision_cp (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    au DATE NOT NULL,
    nb_salaries INT NOT NULL CHECK (nb_salaries >= 0),
    jours_milli BIGINT NOT NULL,
    indemnites_centimes BIGINT NOT NULL CHECK (indemnites_centimes >= 0),
    taux_charges_pm BIGINT NOT NULL CHECK (taux_charges_pm BETWEEN 0 AND 1000000),
    charges_centimes BIGINT NOT NULL CHECK (charges_centimes >= 0),
    calcule_par UUID NOT NULL REFERENCES public.ent_user (id),
    calcule_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_provision_cp_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_paie_provision_cp_idx ON public.ent_paie_provision_cp (etablissement_id, employeur_id, au);

DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_paie_cp_indemnite', 'ent_paie_provision_cp'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_sans_truncate', t);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_paie_cp_indemnite', 'ent_paie_provision_cp']);

WITH v (code, cle, valeur, unite, source_texte) AS (
    VALUES
    ('cp_taux_dixieme', '', 100000, 'millioniemes', 'Code du travail, art. L3141-24 : l''indemnité de congés est au moins égale au dixième de la rémunération brute totale de la période de référence.'),
    ('cp_jours_droit_annuel', '', 30, 'nombre', 'Code du travail, art. L3141-3 : 2,5 jours ouvrables de congés par mois de travail, soit 30 jours ouvrables par an.'),
    ('cp_diviseur_jour_ouvrable', '', 26, 'nombre', 'À CONFIRMER : usage de 26 jours ouvrables par mois pour valoriser un jour de congé en maintien de salaire (art. L3141-24, I, méthode du maintien) ; à faire valider par l''expert paie.')
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, NULL, 1, v.valeur, v.unite, DATE '2017-01-01', NULL, v.source_texte, NULL, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-13 23:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL
);
