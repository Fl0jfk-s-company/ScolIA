-- 7232 — Socle 40, lot R3 (prévision et production) : instantanés d'effectif, prestataire, commande, servi.
--
-- Aucune donnée nominative : des nombres. Un instantané J-7, J-1 ou J0 est figé une seule fois.

CREATE TABLE IF NOT EXISTS public.ent_repas_prevision (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    instant           TEXT NOT NULL,
    total             INTEGER NOT NULL,
    forfait           INTEGER NOT NULL,
    reserves          INTEGER NOT NULL,
    retires           INTEGER NOT NULL,
    paniers_famille   INTEGER NOT NULL,
    fige_par          UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_prevision_instant_chk CHECK (instant IN ('j_moins_7', 'j_moins_1', 'j0', 'manuel')),
    CONSTRAINT ent_repas_prevision_nombres_chk CHECK (
        total >= 0 AND forfait >= 0 AND reserves >= 0 AND retires >= 0 AND paniers_famille >= 0),
    CONSTRAINT ent_repas_prevision_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_prevision_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_prevision_instant_uq
    ON public.ent_repas_prevision (etablissement_id, activite_id, jour, instant) WHERE instant <> 'manuel';
CREATE INDEX IF NOT EXISTS ent_repas_prevision_jour_idx ON public.ent_repas_prevision (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_prestataire (
    etablissement_id        UUID PRIMARY KEY,
    raison_sociale          TEXT NOT NULL,
    courriel_commande       TEXT NOT NULL,
    heure_commande          TIME,
    contrat_sous_traitance_le DATE,
    cree_le                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_prestataire_nom_chk CHECK (char_length(btrim(raison_sociale)) BETWEEN 1 AND 200),
    CONSTRAINT ent_repas_prestataire_courriel_chk CHECK (char_length(courriel_commande) BETWEEN 3 AND 254)
);

CREATE TABLE IF NOT EXISTS public.ent_repas_commande (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    total             INTEGER NOT NULL,
    texte             TEXT NOT NULL,
    creee_par         UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    transmise_le      TIMESTAMPTZ,
    transmise_par     UUID,
    CONSTRAINT ent_repas_commande_total_chk CHECK (total >= 0),
    CONSTRAINT ent_repas_commande_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_commande_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_commande_jour_idx ON public.ent_repas_commande (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_servi (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    servis            INTEGER NOT NULL,
    saisi_par         UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_servi_nombre_chk CHECK (servis BETWEEN 0 AND 100000),
    CONSTRAINT ent_repas_servi_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_servi_uniq UNIQUE (etablissement_id, activite_id, jour),
    CONSTRAINT ent_repas_servi_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_repas_prevision', 'ent_repas_prestataire', 'ent_repas_commande', 'ent_repas_servi']);
