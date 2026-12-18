-- 3068 — Socle 49 (paie), lot RH13a : absences, maintien de salaire, IJSS (`docs/socles/49_PAIE.md` §34 ; R-RH6, R-RH41).
--
-- * `ent_paie_maintien_regle` : par nature d'absence du socle 15, la MÉTHODE de retenue (heures réelles, jours ouvrés, jours
--   calendaires) et le maintien de salaire applicable (aucun, légal). Choix de l'employeur sur avis de l'expert paie (À CONFIRMER) :
--   jamais de valeur par défaut, une nature sans règle bloque le calcul d'une absence en jours.
-- * `ent_paie_ijss` : relevé d'indemnités journalières de la Sécurité sociale d'un salarié sur une période d'arrêt (dates et montant
--   seulement : AUCUNE donnée médicale, R-RH6) ; avec ou sans subrogation (l'employeur avance puis perçoit) et rapprochement à la
--   réception des IJSS (`percue_le`).
-- * Valeurs légales du maintien de salaire en cas de maladie, déposées au référentiel daté (RH11) à l'état « saisi » : jamais
--   appliquées sans validation par une autre personne (R-RH53). La convention collective EPNL (chapitre 7) n'est pas codée : ses
--   règles ne sont pas connues, à saisir quand elles seront sourcées.
-- Montants en centimes. Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('regle_absence_definie,ijss_saisie,ijss_percue');

CREATE TABLE IF NOT EXISTS public.ent_paie_maintien_regle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature_code TEXT NOT NULL CHECK (nature_code ~ '^[a-z][a-z0-9_]{1,59}$'),
    methode_retenue TEXT NOT NULL CHECK (methode_retenue IN ('heures_reelles', 'jours_ouvres', 'jours_calendaires')),
    maintien TEXT NOT NULL CHECK (maintien IN ('aucun', 'legal')),
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_maintien_regle_uq UNIQUE (etablissement_id, nature_code)
);

CREATE TABLE IF NOT EXISTS public.ent_paie_ijss (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0 AND montant_centimes <= 100000000),
    subrogation BOOLEAN NOT NULL DEFAULT false,
    percue_le DATE,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_ijss_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_ijss_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_ijss_dates_chk CHECK (au >= du AND au - du <= 366),
    CONSTRAINT ent_paie_ijss_percue_chk CHECK (percue_le IS NULL OR subrogation)
);
CREATE INDEX IF NOT EXISTS ent_paie_ijss_salarie_idx ON public.ent_paie_ijss (etablissement_id, salarie_id, du);

SELECT ent_rls_poser(ARRAY['ent_paie_maintien_regle', 'ent_paie_ijss']);

WITH v (code, cle, valeur, unite, source_texte) AS (
    VALUES
    ('maintien_legal_taux_1', '', 900000, 'millioniemes', 'Code du travail, art. D1226-1 : indemnité complémentaire de maladie, 90 % de la rémunération brute pendant la première période.'),
    ('maintien_legal_taux_2', '', 666667, 'millioniemes', 'Code du travail, art. D1226-1 : indemnité complémentaire de maladie, deux tiers de la rémunération brute pendant la seconde période (666 667 millionièmes).'),
    ('maintien_legal_jours_base', '', 30, 'nombre', 'Code du travail, art. D1226-2 : chaque période d''indemnisation dure 30 jours avant majoration d''ancienneté.'),
    ('maintien_legal_carence_jours', '', 7, 'nombre', 'Code du travail, art. D1226-3 : 7 jours de carence en maladie non professionnelle (aucune en accident du travail ni maladie professionnelle).'),
    ('maintien_legal_anciennete_min', '', 1, 'nombre', 'Code du travail, art. L1226-1 : un an d''ancienneté minimale (en années).'),
    ('maintien_legal_jours_par_5_ans', '', 10, 'nombre', 'Code du travail, art. D1226-2 : 10 jours de plus par période entière de 5 ans d''ancienneté au-delà d''un an.'),
    ('maintien_legal_jours_max', '', 90, 'nombre', 'Code du travail, art. D1226-2 : chaque période est plafonnée à 90 jours.')
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, NULL, 1, v.valeur, v.unite, DATE '2017-01-01', NULL, v.source_texte, NULL, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-13 22:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL
);
