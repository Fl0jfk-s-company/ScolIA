-- 7243 — Socle 40, lot R8 : paniers et repas hors self : commandes de groupe (examen, journée banalisée, réunion),
-- paniers famille remis, et accusé de réception par la restauration des commandes de sortie du socle 42.

CREATE TABLE IF NOT EXISTS public.ent_repas_commande_groupe (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    jour              DATE NOT NULL,
    nature            TEXT NOT NULL,
    motif             TEXT NOT NULL,
    libelle           TEXT NOT NULL,
    nombre            INTEGER NOT NULL,
    nb_vegetarien     INTEGER NOT NULL DEFAULT 0,
    nb_sans_porc      INTEGER NOT NULL DEFAULT 0,
    centre_cout       TEXT,
    statut            TEXT NOT NULL DEFAULT 'demandee',
    demandee_par      UUID NOT NULL,
    confirmee_par     UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_commande_groupe_nature_chk CHECK (nature IN ('sur_place', 'panier')),
    CONSTRAINT ent_repas_commande_groupe_motif_chk CHECK (
        motif IN ('examen', 'journee_banalisee', 'reunion', 'jury', 'autre')),
    CONSTRAINT ent_repas_commande_groupe_statut_chk CHECK (statut IN ('demandee', 'confirmee', 'annulee')),
    CONSTRAINT ent_repas_commande_groupe_libelle_chk CHECK (
        char_length(btrim(libelle)) BETWEEN 1 AND 120 AND (centre_cout IS NULL OR char_length(centre_cout) <= 60)),
    CONSTRAINT ent_repas_commande_groupe_nombre_chk CHECK (
        nombre BETWEEN 1 AND 2000 AND nb_vegetarien >= 0 AND nb_sans_porc >= 0 AND nb_vegetarien + nb_sans_porc <= nombre)
);

CREATE INDEX IF NOT EXISTS ent_repas_commande_groupe_jour_idx
    ON public.ent_repas_commande_groupe (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_panier_remis (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    jour              DATE NOT NULL,
    activite_id       UUID NOT NULL,
    remis_par         UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_panier_remis_uniq UNIQUE (etablissement_id, eleve_id, jour, activite_id),
    CONSTRAINT ent_repas_panier_remis_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repas_panier_remis_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_reception_sortie (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    commande_id       UUID NOT NULL,
    numero_avis       INTEGER NOT NULL,
    confirmee_par     UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_reception_sortie_uniq UNIQUE (commande_id, numero_avis),
    CONSTRAINT ent_repas_reception_sortie_commande_fkey
        FOREIGN KEY (etablissement_id, commande_id) REFERENCES public.ent_sortie_repas_commande (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_repas_commande_groupe', 'ent_repas_panier_remis', 'ent_repas_reception_sortie']);
