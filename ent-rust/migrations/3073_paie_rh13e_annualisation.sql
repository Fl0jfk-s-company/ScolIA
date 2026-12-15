-- 3073 — Socle 49 (paie), lot RH13e : annualisation du temps de travail et régularisation de fin de période (`49_PAIE.md` §34).
--
-- * `ent_paie_annualisation` : la période d'annualisation d'un salarié (dates), annulable en cas d'erreur de saisie. Pendant la période
--   la rémunération mensuelle est LISSÉE : le bulletin paie chaque mois le salaire de base du contrat, quelles que soient les heures
--   réellement faites ce mois-là (aucune variable d'heures n'est nécessaire pour le lissage).
-- * `ent_paie_regularisation` : à la fin de la période, comparaison des heures effectuées (saisies par le gestionnaire de paie) aux
--   heures dues (durée annuelle du référentiel, proratisée par l'horaire du contrat), en AJOUT SEUL. Le résultat est une PROPOSITION :
--   heures au-delà du dû à payer en majoré, ou manque à constater. Rien n'est appliqué au bulletin automatiquement : le gestionnaire
--   pose la variable correspondante par les voies habituelles (RH4), après avis de l'expert paie.
-- * Valeur déposée au référentiel à l'état « saisi » : durée annuelle de travail (1 607 heures, À CONFIRMER). Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('annualisation_declaree,annualisation_annulee,regularisation_calculee');

CREATE TABLE IF NOT EXISTS public.ent_paie_annualisation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    declare_par UUID NOT NULL REFERENCES public.ent_user (id),
    declare_le TIMESTAMPTZ NOT NULL,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_paie_annualisation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_annualisation_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_annualisation_dates_chk CHECK (au > du AND au - du <= 400),
    CONSTRAINT ent_paie_annualisation_annule_chk CHECK ((annule_le IS NULL) = (annule_par IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_paie_annualisation_salarie_idx ON public.ent_paie_annualisation (etablissement_id, salarie_id, du);

CREATE TABLE IF NOT EXISTS public.ent_paie_regularisation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annualisation_id UUID NOT NULL,
    heures_effectuees_centiemes BIGINT NOT NULL CHECK (heures_effectuees_centiemes BETWEEN 0 AND 400000),
    heures_dues_centiemes BIGINT NOT NULL CHECK (heures_dues_centiemes >= 0),
    taux_horaire_centimes BIGINT NOT NULL CHECK (taux_horaire_centimes >= 0),
    majoration_pm BIGINT NOT NULL CHECK (majoration_pm BETWEEN 0 AND 1000000),
    sens TEXT NOT NULL CHECK (sens IN ('a_payer', 'manque', 'neutre')),
    ecart_centiemes BIGINT NOT NULL CHECK (ecart_centiemes >= 0),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes >= 0),
    calcule_par UUID NOT NULL REFERENCES public.ent_user (id),
    calcule_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_regularisation_annualisation_fk FOREIGN KEY (etablissement_id, annualisation_id)
        REFERENCES public.ent_paie_annualisation (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_paie_regularisation_idx ON public.ent_paie_regularisation (etablissement_id, annualisation_id, calcule_le);

DO $$
DECLARE t TEXT := 'ent_paie_regularisation';
BEGIN
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
    EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                   t || '_ajout_seul', t);
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
    EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                   t || '_sans_truncate', t);
END $$;

SELECT ent_rls_poser(ARRAY['ent_paie_annualisation', 'ent_paie_regularisation']);

WITH v (code, cle, valeur, unite, source_texte) AS (
    VALUES
    ('annualisation_heures_annuelles', '', 160700, 'nombre', 'À CONFIRMER : durée annuelle de travail de 1 607 heures (35 heures hebdomadaires, journée de solidarité comprise), Code du travail art. L3121-27 et L3133-7 ; à faire valider par l''expert paie, la convention collective pouvant prévoir une autre base.')
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, NULL, 1, v.valeur, v.unite, DATE '2017-01-01', NULL, v.source_texte, NULL, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-14 09:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL
);
