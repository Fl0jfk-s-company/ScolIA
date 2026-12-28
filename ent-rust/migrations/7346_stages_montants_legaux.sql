-- 7346 — Socle 39, lots ST2 et ST6 : montants légaux des stages, datés et modifiables. Additive, rejouable.
--
-- 1. Allocation de PFMP : plafonds manquants et niveaux absents du 7333. Sources lues le 27-12-2026 : arrêté du
--    11-08-2023 modifié par l'arrêté du 22-04-2026, annexes I et II en vigueur au 11-07-2026
--    (https://www.legifrance.gouv.fr/loda/id/JORFTEXT000047963979/), fiche et foire aux questions du ministère de
--    l'Éducation nationale, versions de l'automne 2026 (https://eduscol.education.gouv.fr/5478/).
--    Deux écarts entre ces sources : bac pro en un an (arrêté 1 000 €, foire aux questions 800 € à la rentrée 2026) et
--    BNMA en un an (arrêté 900 €, fiche 800 €). L'arrêté l'emporte, l'établissement peut saisir sa propre version.
-- 2. Gratification : 15 % du plafond horaire de la sécurité sociale (article L124-6 du code de l'éducation), par date
--    d'effet. 2027 : plafond horaire de 30 €, arrêté du 18-11-2026 (Journal officiel du 28-11-2026).

INSERT INTO ref_stage_bareme (niveau, annee_entree, forfait_centimes, plafond_centimes, texte_source) VALUES
    ('cap_un_an', 2023, 1500, 52500, 'Arrêté du 11-08-2023, annexe II'),
    ('cap3_1', 2023, 1000, 35000, 'Arrêté du 11-08-2023 , fiche du ministère de septembre 2026'),
    ('cap3_2', 2023, 1500, 52500, 'Arrêté du 11-08-2023 , plafond commun aux 2e et 3e années (fiche de septembre 2026)'),
    ('cap3_3', 2023, 1500, 52500, 'Arrêté du 11-08-2023 , plafond commun aux 2e et 3e années (fiche de septembre 2026)'),
    ('bac_tle', 2023, 2000, 80000, 'Arrêté du 11-08-2023, entrée en terminale à la rentrée 2023'),
    ('bac_un_an', 2023, 2000, 80000, 'Arrêté du 11-08-2023, rentrée 2023'),
    ('bac_un_an', 2024, 2000, 120000, 'Foire aux questions du ministère, rentrée 2024'),
    ('bac_un_an', 2025, 2000, 100000, 'Arrêté du 11-08-2023 modifié, annexe II (la foire aux questions indique 800 € à la rentrée 2026)'),
    ('bma_1', 2023, 1500, 60000, 'Arrêté du 11-08-2023, annexe II'),
    ('bma_2', 2023, 2000, 80000, 'Arrêté du 11-08-2023, annexe II'),
    ('bma_un_an', 2023, 2000, 80000, 'Arrêté du 11-08-2023, annexe II'),
    ('bnma_1', 2026, 1000, 20000, 'Arrêté du 22-04-2026 , fiche du ministère de septembre 2026'),
    ('bnma_2', 2026, 1500, 45000, 'Arrêté du 22-04-2026 , fiche du ministère de septembre 2026'),
    ('bnma_3', 2026, 2000, 80000, 'Arrêté du 22-04-2026 , fiche du ministère de septembre 2026'),
    ('bnma_un_an', 2026, 2000, 90000, 'Arrêté du 22-04-2026, annexe II (la fiche du ministère indique 800 €)'),
    ('cs_3', 2023, 1500, 135000, 'Arrêté du 11-08-2023, annexe II'),
    ('cs_4', 2023, 2000, 180000, 'Arrêté du 11-08-2023, annexe II'),
    ('fcil_3', 2023, 1500, 135000, 'Arrêté du 11-08-2023, annexe II'),
    ('fcil_4', 2023, 2000, 180000, 'Arrêté du 11-08-2023, annexe II'),
    ('avenir_3', 2023, 1500, 75000, 'Arrêté du 11-08-2023, annexe II'),
    ('avenir_4', 2023, 2000, 100000, 'Arrêté du 11-08-2023, annexe II'),
    ('capa_1', 2023, 1000, 45000, 'Arrêté du 11-08-2023, annexe II, agriculture'),
    ('capa_2', 2023, 1500, 67500, 'Arrêté du 11-08-2023, annexe II, agriculture'),
    ('capa_un_an', 2023, 1500, 67500, 'Arrêté du 11-08-2023, annexe II, agriculture'),
    ('agri_2de', 2023, 1000, 30000, 'Arrêté du 11-08-2023, annexe II, agriculture'),
    ('agri_1re', 2023, 1500, 90000, 'Arrêté du 11-08-2023, annexe II, agriculture'),
    ('agri_tle', 2023, 2000, 80000, 'Arrêté du 11-08-2023, annexe II, agriculture'),
    ('agri_un_an', 2023, 2000, 80000, 'Arrêté du 11-08-2023, annexe II, agriculture')
ON CONFLICT (niveau, annee_entree) DO UPDATE SET
    forfait_centimes = EXCLUDED.forfait_centimes, plafond_centimes = EXCLUDED.plafond_centimes,
    texte_source = EXCLUDED.texte_source;

CREATE TABLE IF NOT EXISTS public.ref_stage_gratification (
    depuis DATE PRIMARY KEY,
    horaire_min_centimes INTEGER NOT NULL CHECK (horaire_min_centimes BETWEEN 1 AND 100000),
    texte_source TEXT NOT NULL CHECK (length(texte_source) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO ref_stage_gratification (depuis, horaire_min_centimes, texte_source) VALUES
    ('2023-01-01', 405, '15 % du plafond horaire de la sécurité sociale 2023 (27 €)'),
    ('2024-01-01', 435, '15 % du plafond horaire de la sécurité sociale 2024 et 2025 (29 €)'),
    ('2026-01-01', 450, '15 % du plafond horaire de la sécurité sociale 2026 (30 €)'),
    ('2027-01-01', 450, '15 % du plafond horaire de la sécurité sociale 2027 (30 €), arrêté du 18-11-2026')
ON CONFLICT (depuis) DO NOTHING;

-- Versions de l'établissement, en ajout seul : à date d'effet égale, elles priment sur la référence.
CREATE TABLE IF NOT EXISTS public.ent_stage_gratification (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depuis DATE NOT NULL CHECK (depuis BETWEEN '2015-01-01' AND '2200-12-31'),
    version INTEGER NOT NULL CHECK (version >= 1),
    horaire_min_centimes INTEGER NOT NULL CHECK (horaire_min_centimes BETWEEN 1 AND 100000),
    texte_source TEXT NOT NULL CHECK (length(btrim(texte_source)) BETWEEN 1 AND 300),
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_gratification_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_gratification_version_uq UNIQUE (etablissement_id, depuis, version)
);

SELECT ent_rls_poser(ARRAY['ent_stage_gratification']);
