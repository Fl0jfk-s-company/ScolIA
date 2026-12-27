-- 7242 — Socle 40, lot R7 : commensaux (personnels, stagiaires, intervenants, invités), leurs repas, préférences
-- alimentaires NON médicales des élèves (catalogue fermé, neutre) et réglage de la restauration.

CREATE TABLE IF NOT EXISTS public.ent_repas_reglage_preference (
    id                   UUID PRIMARY KEY,
    etablissement_id     UUID NOT NULL,
    preferences_actives  BOOLEAN NOT NULL DEFAULT true,
    cree_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_reglage_preference_etab_uniq UNIQUE (etablissement_id)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_preference (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    code              TEXT NOT NULL,
    du                DATE NOT NULL,
    au                DATE,
    declaree_par      UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_preference_code_chk CHECK (code IN ('vegetarien', 'sans_viande', 'sans_porc', 'sans_poisson')),
    CONSTRAINT ent_repas_preference_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_repas_preference_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);

CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_preference_active_uq
    ON public.ent_repas_preference (etablissement_id, eleve_id, code) WHERE au IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_repas_commensal (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    user_id             UUID,
    nom                 TEXT NOT NULL,
    prenom              TEXT NOT NULL DEFAULT '',
    qualite             TEXT NOT NULL,
    qualite_employeur   TEXT NOT NULL DEFAULT 'autre',
    categorie_tarif     TEXT,
    service_invitant    TEXT,
    du                  DATE NOT NULL,
    au                  DATE,
    actif               BOOLEAN NOT NULL DEFAULT true,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_commensal_nom_chk CHECK (char_length(btrim(nom)) BETWEEN 1 AND 120 AND char_length(prenom) <= 120),
    CONSTRAINT ent_repas_commensal_qualite_chk CHECK (
        qualite IN ('personnel', 'stagiaire', 'intervenant', 'invite', 'eleve_externe')),
    CONSTRAINT ent_repas_commensal_employeur_chk CHECK (
        qualite_employeur IN ('salarie_organisme', 'agent_public', 'autre')),
    CONSTRAINT ent_repas_commensal_textes_chk CHECK (
        (categorie_tarif IS NULL OR char_length(categorie_tarif) <= 60)
        AND (service_invitant IS NULL OR char_length(service_invitant) <= 120)),
    CONSTRAINT ent_repas_commensal_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_repas_commensal_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_commensal_user_uq
    ON public.ent_repas_commensal (etablissement_id, user_id) WHERE user_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_repas_commensal_repas (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    commensal_id      UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    saisi_par         UUID NOT NULL,
    servi_le          TIMESTAMPTZ,
    annule_le         TIMESTAMPTZ,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_commensal_repas_etat_chk CHECK (servi_le IS NULL OR annule_le IS NULL),
    CONSTRAINT ent_repas_commensal_repas_commensal_fkey
        FOREIGN KEY (etablissement_id, commensal_id) REFERENCES public.ent_repas_commensal (etablissement_id, id),
    CONSTRAINT ent_repas_commensal_repas_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_commensal_repas_actif_uq
    ON public.ent_repas_commensal_repas (etablissement_id, commensal_id, activite_id, jour) WHERE annule_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_repas_commensal_repas_jour_idx
    ON public.ent_repas_commensal_repas (etablissement_id, jour);

SELECT ent_rls_poser(ARRAY['ent_repas_reglage_preference', 'ent_repas_preference', 'ent_repas_commensal', 'ent_repas_commensal_repas']);
