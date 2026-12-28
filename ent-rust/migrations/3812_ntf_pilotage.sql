-- Socle 8, lot N13 (pilotage et conformité) : durées de conservation réglables, gels de purge, passages de purge,
-- budget SMS. Rejouable. Aucune durée n'est appliquée tant que l'établissement ne les a pas validées (Q-N20).

CREATE TABLE IF NOT EXISTS ent_ntf_conservation (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    purge_active BOOLEAN NOT NULL DEFAULT false,
    texte_jours INTEGER NOT NULL DEFAULT 90 CHECK (texte_jours BETWEEN 30 AND 3650),
    preuve_jours INTEGER NOT NULL DEFAULT 730 CHECK (preuve_jours BETWEEN 365 AND 3650),
    metadonnees_jours INTEGER NOT NULL DEFAULT 730 CHECK (metadonnees_jours BETWEEN 365 AND 3650),
    sms_entrant_jours INTEGER NOT NULL DEFAULT 365 CHECK (sms_entrant_jours BETWEEN 30 AND 1095),
    validee_par UUID,
    validee_le TIMESTAMPTZ,
    maj_par UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_conservation_ordre_chk CHECK (preuve_jours >= texte_jours AND metadonnees_jours >= preuve_jours),
    CONSTRAINT ent_ntf_conservation_validee_chk CHECK (NOT purge_active OR validee_le IS NOT NULL)
);

CREATE TABLE IF NOT EXISTS ent_ntf_purge_gel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    avis_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    jusqu_au DATE NOT NULL,
    pose_par UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_par UUID,
    leve_le TIMESTAMPTZ,
    CONSTRAINT ent_ntf_purge_gel_leve_chk CHECK ((leve_le IS NULL) = (leve_par IS NULL)),
    CONSTRAINT ent_ntf_purge_gel_avis_cfk FOREIGN KEY (etablissement_id, avis_id)
        REFERENCES ent_ntf_avis (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_purge_gel_actif_uq
    ON ent_ntf_purge_gel (etablissement_id, avis_id) WHERE leve_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_ntf_purge_passage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    execute_le TIMESTAMPTZ NOT NULL,
    lance_par UUID,
    textes_effaces INTEGER NOT NULL DEFAULT 0,
    avis_supprimes INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS ent_ntf_purge_passage_idx ON ent_ntf_purge_passage (etablissement_id, execute_le DESC);

CREATE TABLE IF NOT EXISTS ent_ntf_budget (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sms_mensuel INTEGER CHECK (sms_mensuel IS NULL OR sms_mensuel BETWEEN 0 AND 1000000),
    reserve_pct SMALLINT NOT NULL DEFAULT 10 CHECK (reserve_pct BETWEEN 5 AND 50),
    alerte_pct SMALLINT NOT NULL DEFAULT 80 CHECK (alerte_pct BETWEEN 50 AND 100),
    maj_par UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT ent_rls_poser(ARRAY[
    'ent_ntf_conservation',
    'ent_ntf_purge_gel',
    'ent_ntf_purge_passage',
    'ent_ntf_budget'
]);
