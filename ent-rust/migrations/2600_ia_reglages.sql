-- 2600 — Socle 30 (assistant IA), lot CH1 : réglages de l'IA de l'établissement.
--
-- Conception : docs/socles/30_ASSISTANT_IA.md §26.1, plage 2600–2619. Cinq tables : le réglage de l'établissement (une ligne, coupe-circuit
-- `actif`), la liste blanche des fournisseurs autorisés (aucune clé ici : secrets d'exploitation), les tâches ouvertes par profil, l'ouverture
-- aux familles et aux élèves, les langues de traduction.
-- Désactivée par défaut : sans ligne, ou ligne `actif = false`, aucune tâche de l'IA ne s'exécute (l'ENT reste complet, §12 du cœur).
-- Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).
-- 2610 (actions `ia.*` au catalogue) : le catalogue est dans le code (`ent-auth`) ; ce numéro est libéré.

CREATE TABLE IF NOT EXISTS public.ent_ia_reglage (
    etablissement_id            UUID PRIMARY KEY,
    actif                       BOOLEAN NOT NULL DEFAULT false,      -- coupe-circuit : false = tout l'assistant est coupé, rien n'est effacé
    conservation_jours          SMALLINT NOT NULL DEFAULT 30,
    mention_retirable           BOOLEAN NOT NULL DEFAULT true,
    formation_obligatoire       BOOLEAN NOT NULL DEFAULT true,
    plafond_mensuel_centimes    INTEGER NOT NULL DEFAULT 5000,       -- 50 €, obligatoire (§19)
    quota_personnel_jour        SMALLINT NOT NULL DEFAULT 60,
    quota_famille_jour          SMALLINT NOT NULL DEFAULT 20,
    quota_eleve_jour            SMALLINT NOT NULL DEFAULT 15,
    aipd_attestee_le            TIMESTAMPTZ,
    aipd_attestee_par           UUID,
    aipd_revue_avant            DATE,
    lecture_juridique_public_le TIMESTAMPTZ,
    modifie_par                 UUID,
    created_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_reglage_conservation_chk CHECK (conservation_jours BETWEEN 0 AND 30),
    CONSTRAINT ent_ia_reglage_plafond_chk CHECK (plafond_mensuel_centimes BETWEEN 0 AND 10000000),
    CONSTRAINT ent_ia_reglage_quotas_chk CHECK (quota_personnel_jour BETWEEN 0 AND 1000
        AND quota_famille_jour BETWEEN 0 AND 1000 AND quota_eleve_jour BETWEEN 0 AND 1000),
    -- La date et la personne de l'attestation vont ensemble.
    CONSTRAINT ent_ia_reglage_aipd_chk CHECK ((aipd_attestee_le IS NULL) = (aipd_attestee_par IS NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_ia_fournisseur_autorise (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    classe             TEXT NOT NULL,
    fournisseur_code   TEXT NOT NULL,       -- liste blanche du code (ent-ia-fournisseurs, CH8), jamais une clé
    modele_code        TEXT NOT NULL,
    actif_du           TIMESTAMPTZ NOT NULL DEFAULT now(),
    actif_au           TIMESTAMPTZ,
    reference_contrat  TEXT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_fournisseur_classe_chk CHECK (classe IN ('standard', 'sensible', 'local')),
    CONSTRAINT ent_ia_fournisseur_codes_chk CHECK (char_length(fournisseur_code) BETWEEN 1 AND 60
        AND char_length(modele_code) BETWEEN 1 AND 100),
    CONSTRAINT ent_ia_fournisseur_periode_chk CHECK (actif_au IS NULL OR actif_au > actif_du),
    CONSTRAINT ent_ia_fournisseur_etab_id_uniq UNIQUE (etablissement_id, id)
);
-- Un seul fournisseur en vigueur par classe de traitement (pas de repli, §10.3 du cœur).
CREATE UNIQUE INDEX IF NOT EXISTS ent_ia_fournisseur_vigueur_uniq
    ON public.ent_ia_fournisseur_autorise (etablissement_id, classe) WHERE actif_au IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_ia_tache_ouverte (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    tache_code         TEXT NOT NULL,       -- registre compilé de ent-ia, une tâche inconnue est ignorée à la lecture
    profil             TEXT NOT NULL,
    ouverte            BOOLEAN NOT NULL,
    niveau_minimal     TEXT,                -- l'établissement peut monter la confirmation (N1 → N3), jamais la descendre
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_tache_ouverte_profil_chk CHECK (profil IN ('personnel', 'responsable', 'eleve_majeur', 'eleve_mineur')),
    CONSTRAINT ent_ia_tache_ouverte_niveau_chk CHECK (niveau_minimal IS NULL OR niveau_minimal IN ('N1', 'N2', 'N3')),
    CONSTRAINT ent_ia_tache_ouverte_code_chk CHECK (char_length(tache_code) BETWEEN 1 AND 80),
    CONSTRAINT ent_ia_tache_ouverte_uniq UNIQUE (etablissement_id, tache_code, profil),
    CONSTRAINT ent_ia_tache_ouverte_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_ia_ouverture (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    public_vise        TEXT NOT NULL,
    ouverte_le         TIMESTAMPTZ NOT NULL,
    ouverte_par        UUID NOT NULL,
    notice_version_id  UUID,
    info_instance_le   TIMESTAMPTZ,
    suspendue_le       TIMESTAMPTZ,
    motif_suspension   TEXT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_ouverture_public_chk CHECK (public_vise IN ('responsables', 'eleves_majeurs', 'eleves_mineurs')),
    CONSTRAINT ent_ia_ouverture_motif_chk CHECK (motif_suspension IS NULL OR motif_suspension IN
        ('incident', 'decision_etablissement', 'juridique', 'autre')),
    -- Un motif suppose une suspension, et une suspension ne précède pas l'ouverture.
    CONSTRAINT ent_ia_ouverture_suspension_chk CHECK (motif_suspension IS NULL OR suspendue_le IS NOT NULL),
    CONSTRAINT ent_ia_ouverture_ordre_chk CHECK (suspendue_le IS NULL OR suspendue_le >= ouverte_le),
    CONSTRAINT ent_ia_ouverture_uniq UNIQUE (etablissement_id, public_vise),
    CONSTRAINT ent_ia_ouverture_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_ia_langue (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    code_langue        TEXT NOT NULL,       -- BCP 47 (« fr », « ar », « zh-Hans »)
    ordre              SMALLINT NOT NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_langue_code_chk CHECK (code_langue ~ '^[a-z]{2,3}(-[A-Za-z0-9]{2,8}){0,3}$'),
    CONSTRAINT ent_ia_langue_ordre_chk CHECK (ordre BETWEEN 1 AND 50),
    CONSTRAINT ent_ia_langue_code_uniq UNIQUE (etablissement_id, code_langue),
    CONSTRAINT ent_ia_langue_ordre_uniq UNIQUE (etablissement_id, ordre),
    CONSTRAINT ent_ia_langue_etab_id_uniq UNIQUE (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_ia_reglage', 'ent_ia_fournisseur_autorise', 'ent_ia_tache_ouverte', 'ent_ia_ouverture', 'ent_ia_langue']);
