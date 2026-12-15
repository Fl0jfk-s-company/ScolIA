-- 3071 — Socle 49 (paie), lot RH19b : taxe sur les salaires (`docs/socles/49_PAIE.md` §34 ; R-RH53, R-RH41).
--
-- * `ent_paie_taxe_salaires` : chaque calcul annuel de la taxe sur les salaires d'un employeur, en AJOUT SEUL et AGRÉGÉ (aucune ligne
--   par personne) : rémunérations brutes des bulletins validés de l'année, coefficient d'assujettissement saisi par l'employeur,
--   taxe brute par tranches (barème appliqué à la rémunération annuelle de chaque salarié), abattement, taxe due.
-- * Taux du barème (CGI art. 231) déposés au référentiel daté à l'état « saisi » ; **seuils des tranches, abattement des associations
--   et coefficient d'assujettissement NON déposés** : valeurs indexées chaque année ou propres à l'employeur, à saisir et à faire
--   valider par une autre personne (R-RH53) ; tant que ce n'est pas fait, le calcul refuse.
-- Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('taxe_salaires_calculee');

CREATE TABLE IF NOT EXISTS public.ent_paie_taxe_salaires (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    annee INT NOT NULL CHECK (annee BETWEEN 2000 AND 2200),
    nb_salaries INT NOT NULL CHECK (nb_salaries >= 0),
    brut_annuel_centimes BIGINT NOT NULL CHECK (brut_annuel_centimes >= 0),
    coefficient_pm BIGINT NOT NULL CHECK (coefficient_pm BETWEEN 0 AND 1000000),
    base_centimes BIGINT NOT NULL CHECK (base_centimes >= 0),
    taxe_brute_centimes BIGINT NOT NULL CHECK (taxe_brute_centimes >= 0),
    abattement_centimes BIGINT NOT NULL CHECK (abattement_centimes >= 0),
    taxe_centimes BIGINT NOT NULL CHECK (taxe_centimes >= 0),
    calcule_par UUID NOT NULL REFERENCES public.ent_user (id),
    calcule_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_taxe_salaires_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_paie_taxe_salaires_idx ON public.ent_paie_taxe_salaires (etablissement_id, employeur_id, annee);

DO $$
DECLARE t TEXT := 'ent_paie_taxe_salaires';
BEGIN
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
    EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                   t || '_ajout_seul', t);
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
    EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                   t || '_sans_truncate', t);
END $$;

SELECT ent_rls_poser(ARRAY['ent_paie_taxe_salaires']);

WITH v (code, cle, valeur, unite, source_texte) AS (
    VALUES
    ('taxe_salaires_taux_1', '', 42500, 'millioniemes', 'Code général des impôts, art. 231 : taux normal de la taxe sur les salaires, 4,25 %. À faire valider par l''expert paie ou comptable.'),
    ('taxe_salaires_taux_2', '', 85000, 'millioniemes', 'Code général des impôts, art. 231 : taux majoré de 8,5 % sur la fraction de rémunération annuelle de chaque salarié comprise entre les deux seuils. À faire valider par l''expert paie ou comptable.'),
    ('taxe_salaires_taux_3', '', 136000, 'millioniemes', 'Code général des impôts, art. 231 : taux majoré de 13,6 % sur la fraction de rémunération annuelle de chaque salarié au-delà du second seuil. À faire valider par l''expert paie ou comptable.')
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, NULL, 1, v.valeur, v.unite, DATE '2000-01-01', NULL, v.source_texte, NULL, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-14 08:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL
);
