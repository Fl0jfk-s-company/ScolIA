-- 3085 — Socle 49 (paie) : solde de tout compte d'un contrat qui finit (indemnité de fin de CDD, congés payés restants,
-- indemnité de rupture, préavis). Les montants d'indemnité de CDD et de congés sont calculés au mois de sortie (ils dépendent
-- du brut de ce mois) ; la ligne garde les entrées saisies et le minimum légal. Annulable tant que le mois n'est pas calculé,
-- jamais supprimé. Valeurs légales déposées au référentiel à l'état « saisi » : une seconde personne les valide. Rejouable.

SELECT public.ent_rh_journal_autoriser('solde_sortie_etabli,solde_sortie_annule');

CREATE TABLE IF NOT EXISTS public.ent_paie_solde_sortie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    contrat_id UUID NOT NULL,
    fin_le DATE NOT NULL,
    motif TEXT NOT NULL CHECK (motif ~ '^[a-z_]{4,30}$'),
    precarite_due BOOLEAN NOT NULL,
    anciennete_mois INT NOT NULL CHECK (anciennete_mois >= 0),
    salaire_reference_centimes BIGINT NOT NULL CHECK (salaire_reference_centimes >= 0),
    minimum_legal_centimes BIGINT NOT NULL CHECK (minimum_legal_centimes >= 0),
    indemnite_rupture_centimes BIGINT NOT NULL CHECK (indemnite_rupture_centimes >= 0),
    indemnite_rupture_soumise BOOLEAN NOT NULL,
    preavis_centimes BIGINT NOT NULL CHECK (preavis_centimes >= 0),
    cp_jours_precedents_milli BIGINT NOT NULL CHECK (cp_jours_precedents_milli BETWEEN 0 AND 100000),
    cp_jours_en_cours_milli BIGINT NOT NULL CHECK (cp_jours_en_cours_milli BETWEEN 0 AND 100000),
    cp_jours_acquis_en_cours_milli BIGINT NOT NULL CHECK (cp_jours_acquis_en_cours_milli BETWEEN 0 AND 100000),
    brut_hors_scolia_centimes BIGINT NOT NULL CHECK (brut_hors_scolia_centimes >= 0),
    brut_hors_scolia_en_cours_centimes BIGINT NOT NULL CHECK (brut_hors_scolia_en_cours_centimes >= 0),
    brut_hors_scolia_precedent_centimes BIGINT NOT NULL CHECK (brut_hors_scolia_precedent_centimes >= 0),
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_paie_solde_sortie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_solde_sortie_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_solde_sortie_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_solde_sortie_annule_chk CHECK ((annule_le IS NULL) = (annule_par IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_paie_solde_sortie_vivant_uq
    ON public.ent_paie_solde_sortie (etablissement_id, contrat_id) WHERE annule_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_paie_solde_sortie_salarie_idx ON public.ent_paie_solde_sortie (etablissement_id, salarie_id);

DROP TRIGGER IF EXISTS ent_paie_solde_sortie_sans_suppression ON public.ent_paie_solde_sortie;
CREATE TRIGGER ent_paie_solde_sortie_sans_suppression BEFORE DELETE ON public.ent_paie_solde_sortie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_paie_solde_sortie']);

WITH v (code, cle, valeur, unite, source_texte) AS (
    VALUES
    ('cdd_taux_precarite', '', 100000, 'millioniemes', 'Code du travail, art. L1243-8 : indemnité de fin de contrat d''au moins 10 % de la rémunération brute totale.'),
    ('cp_precarite_dans_assiette', '', 1, 'nombre', 'À CONFIRMER : indemnité de fin de CDD comprise dans la base de l''indemnité compensatrice de congés (1 = oui, 0 = non), Code du travail art. L3141-24 à vérifier par l''expert paie.'),
    ('licenciement_anciennete_min_mois', '', 8, 'nombre', 'Code du travail, art. L1234-9 : 8 mois d''ancienneté ininterrompus (service-public F987).'),
    ('licenciement_fraction_1', '', 250000, 'millioniemes', 'Code du travail, art. R1234-2 : un quart de mois par année jusqu''à dix ans.'),
    ('licenciement_fraction_2', '', 333333, 'millioniemes', 'Code du travail, art. R1234-2 : un tiers de mois par année au-delà de dix ans.'),
    ('licenciement_palier_annees', '', 10, 'nombre', 'Code du travail, art. R1234-2 : palier de dix ans.'),
    ('retraite_depart_mois', '10', 500000, 'millioniemes', 'Départ volontaire à la retraite : un demi-mois après 10 ans (service-public F36804, art. D1237-1).'),
    ('retraite_depart_mois', '15', 1000000, 'millioniemes', 'Départ volontaire à la retraite : un mois après 15 ans (service-public F36804, art. D1237-1).'),
    ('retraite_depart_mois', '20', 1500000, 'millioniemes', 'Départ volontaire à la retraite : un mois et demi après 20 ans (service-public F36804, art. D1237-1).'),
    ('retraite_depart_mois', '30', 2000000, 'millioniemes', 'Départ volontaire à la retraite : deux mois après 30 ans (service-public F36804, art. D1237-1).'),
    ('indemnite_rupture_exoneration_max', '', 9612000, 'centimes', 'Exonération de cotisations des indemnités de rupture limitée à 96 120 € en 2026 (service-public F987), Code de la sécurité sociale art. L242-1 à vérifier par l''expert paie.')
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, NULL, 1, v.valeur, v.unite, DATE '2026-01-01', NULL, v.source_texte, NULL, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-26 09:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL
);
