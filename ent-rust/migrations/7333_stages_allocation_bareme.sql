-- 7331 — Socle 39, lot ST6 : barème de l'allocation de PFMP (`39_STAGES.md` §5.5 et §15.1, STG-108). Référence
-- versionnée par niveau et année d'entrée dans le niveau, et versions saisies par l'établissement en ajout seul (elles
-- priment). Montants en centimes, repris de la conception (arrêté du 11-08-2023 modifié le 29-11-2025). Un plafond
-- absent n'est pas connu : il reste vide, jamais inventé. Additive, rejouable.

CREATE TABLE IF NOT EXISTS public.ref_stage_bareme (
    niveau TEXT NOT NULL CHECK (niveau ~ '^[a-z][a-z0-9_]{1,19}$'),
    annee_entree SMALLINT NOT NULL CHECK (annee_entree BETWEEN 2020 AND 2200),
    forfait_centimes INTEGER NOT NULL CHECK (forfait_centimes BETWEEN 0 AND 100000),
    plafond_centimes INTEGER CHECK (plafond_centimes IS NULL OR plafond_centimes BETWEEN 0 AND 10000000),
    texte_source TEXT NOT NULL CHECK (length(texte_source) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (niveau, annee_entree)
);

INSERT INTO ref_stage_bareme (niveau, annee_entree, forfait_centimes, plafond_centimes, texte_source) VALUES
    ('cap_1', 2023, 1000, 35000, 'Arrêté du 11-08-2023 modifié le 29-11-2025'),
    ('cap_2', 2023, 1500, 52500, 'Arrêté du 11-08-2023 modifié le 29-11-2025'),
    ('cap_un_an', 2023, 1500, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('bac_2de', 2023, 1000, 30000, 'Arrêté du 11-08-2023 modifié le 29-11-2025'),
    ('bac_1re', 2023, 1500, 60000, 'Arrêté du 11-08-2023 modifié le 29-11-2025'),
    ('bac_tle', 2024, 2000, 120000, 'Arrêté du 29-11-2025, entrée en terminale à la rentrée 2024'),
    ('bac_tle', 2025, 2000, 100000, 'Arrêté du 29-11-2025, entrée en terminale à la rentrée 2025'),
    ('bac_tle', 2026, 2000, 80000, 'Arrêté du 29-11-2025, entrée en terminale à la rentrée 2026'),
    ('bac_un_an', 2023, 2000, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('bma_1', 2023, 1500, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('bma_2', 2023, 2000, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('cs_3', 2023, 1500, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('cs_4', 2023, 2000, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('fcil_3', 2023, 1500, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier'),
    ('fcil_4', 2023, 2000, NULL, 'Arrêté du 11-08-2023 modifié le 29-11-2025, plafond à vérifier')
ON CONFLICT (niveau, annee_entree) DO NOTHING;

CREATE TABLE IF NOT EXISTS public.ent_stage_bareme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    niveau TEXT NOT NULL CHECK (niveau ~ '^[a-z][a-z0-9_]{1,19}$'),
    annee_entree SMALLINT NOT NULL CHECK (annee_entree BETWEEN 2020 AND 2200),
    version INTEGER NOT NULL CHECK (version >= 1),
    forfait_centimes INTEGER NOT NULL CHECK (forfait_centimes BETWEEN 0 AND 100000),
    plafond_centimes INTEGER CHECK (plafond_centimes IS NULL OR plafond_centimes BETWEEN 0 AND 10000000),
    texte_source TEXT NOT NULL CHECK (length(btrim(texte_source)) BETWEEN 1 AND 300),
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_bareme_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_bareme_version_uq UNIQUE (etablissement_id, niveau, annee_entree, version)
);

SELECT ent_rls_poser(ARRAY['ent_stage_bareme']);
