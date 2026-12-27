-- 7241 — Socle 40, lot R6 : le mois de restauration (quantités, jamais de montant), la demande de remise sur
-- justificatif et la fin d'inscription pour impayé décidée par la direction.
--
-- * un mois validé est une VERSION : le recalcul après correction en crée une nouvelle, l'ancienne reste ;
-- * « repas_officiel » porte ce que l'outil officiel a facturé (mode suivi pendant le doublon) ;
-- * aucun motif libre : la remise a une catégorie neutre, jamais une maladie.

CREATE TABLE IF NOT EXISTS public.ent_repas_mois (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    mois              DATE NOT NULL,
    version           INTEGER NOT NULL,
    valide_par        UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_mois_premier_chk CHECK (EXTRACT(day FROM mois) = 1),
    CONSTRAINT ent_repas_mois_version_chk CHECK (version >= 1),
    CONSTRAINT ent_repas_mois_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_mois_version_uniq UNIQUE (etablissement_id, mois, version)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_mois_ligne (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    mois_id           UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    activite_id       UUID NOT NULL,
    dus               INTEGER NOT NULL DEFAULT 0,
    reserves          INTEGER NOT NULL DEFAULT 0,
    servis            INTEGER NOT NULL DEFAULT 0,
    non_comptes       INTEGER NOT NULL DEFAULT 0,
    hors_droit        INTEGER NOT NULL DEFAULT 0,
    remises           INTEGER NOT NULL DEFAULT 0,
    repas_officiel    INTEGER,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_mois_ligne_positif_chk CHECK (
        dus >= 0 AND reserves >= 0 AND servis >= 0 AND non_comptes >= 0 AND hors_droit >= 0 AND remises >= 0
        AND (repas_officiel IS NULL OR repas_officiel >= 0)),
    CONSTRAINT ent_repas_mois_ligne_uniq UNIQUE (mois_id, eleve_id, activite_id),
    CONSTRAINT ent_repas_mois_ligne_mois_fkey
        FOREIGN KEY (etablissement_id, mois_id) REFERENCES public.ent_repas_mois (etablissement_id, id),
    CONSTRAINT ent_repas_mois_ligne_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repas_mois_ligne_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_mois_ligne_eleve_idx ON public.ent_repas_mois_ligne (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_repas_demande_remise (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    du                DATE NOT NULL,
    au                DATE NOT NULL,
    motif             TEXT NOT NULL,
    statut            TEXT NOT NULL DEFAULT 'deposee',
    demandee_par      UUID NOT NULL,
    decidee_par       UUID,
    decidee_le        TIMESTAMPTZ,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_demande_remise_periode_chk CHECK (au >= du),
    CONSTRAINT ent_repas_demande_remise_motif_chk CHECK (motif IN ('absence_justifiee', 'stage', 'depart', 'autre')),
    CONSTRAINT ent_repas_demande_remise_statut_chk CHECK (statut IN ('deposee', 'accordee', 'refusee')),
    CONSTRAINT ent_repas_demande_remise_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_demande_remise_eleve_idx
    ON public.ent_repas_demande_remise (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_repas_fin_inscription (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    date_fin          DATE NOT NULL,
    contact_le        DATE NOT NULL,
    aide_proposee     BOOLEAN NOT NULL,
    decidee_par       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_fin_inscription_aide_chk CHECK (aide_proposee),
    CONSTRAINT ent_repas_fin_inscription_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_repas_mois', 'ent_repas_mois_ligne', 'ent_repas_demande_remise', 'ent_repas_fin_inscription']);
