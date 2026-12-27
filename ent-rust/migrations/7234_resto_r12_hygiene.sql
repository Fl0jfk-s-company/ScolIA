-- 7234 — Socle 40, lot R12 : plats témoins, relevés de température, rapprochement mensuel avec le prestataire.
-- Registres en ajout seul (le plat témoin ne reçoit que sa date d'élimination). Aucune donnée d'élève.

CREATE TABLE IF NOT EXISTS public.ent_repas_plat_temoin (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    libelle           TEXT NOT NULL,
    preleve_par       UUID,
    conserve_jusqu_au DATE NOT NULL,
    elimine_le        TIMESTAMPTZ,
    elimine_par       UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_plat_temoin_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    CONSTRAINT ent_repas_plat_temoin_date_chk CHECK (conserve_jusqu_au > jour),
    CONSTRAINT ent_repas_plat_temoin_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_plat_temoin_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_plat_temoin_jour_idx ON public.ent_repas_plat_temoin (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_temperature (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    jour                DATE NOT NULL,
    point               TEXT NOT NULL,
    equipement          TEXT NOT NULL,
    dixiemes            INTEGER NOT NULL,
    conforme            BOOLEAN NOT NULL,
    action_corrective   TEXT,
    releve_par          UUID,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_temperature_point_chk CHECK (point IN ('reception', 'froid', 'congelation', 'chaud')),
    CONSTRAINT ent_repas_temperature_valeur_chk CHECK (dixiemes BETWEEN -500 AND 1500),
    CONSTRAINT ent_repas_temperature_equipement_chk CHECK (char_length(btrim(equipement)) BETWEEN 1 AND 120),
    CONSTRAINT ent_repas_temperature_action_chk CHECK (
        conforme OR char_length(btrim(COALESCE(action_corrective, ''))) BETWEEN 1 AND 500),
    CONSTRAINT ent_repas_temperature_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_temperature_jour_idx ON public.ent_repas_temperature (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_rapprochement (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    mois              DATE NOT NULL,
    repas_factures    INTEGER NOT NULL,
    repas_servis      INTEGER NOT NULL,
    valide_par        UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_rapprochement_mois_chk CHECK (EXTRACT(DAY FROM mois) = 1),
    CONSTRAINT ent_repas_rapprochement_nombres_chk CHECK (repas_factures >= 0 AND repas_servis >= 0),
    CONSTRAINT ent_repas_rapprochement_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_rapprochement_mois_uniq UNIQUE (etablissement_id, mois)
);

SELECT ent_rls_poser(ARRAY['ent_repas_plat_temoin', 'ent_repas_temperature', 'ent_repas_rapprochement']);
