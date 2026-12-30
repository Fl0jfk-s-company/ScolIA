-- 8455 — Socle 44 : fournitures suivies en quantité (RSM-119) et états des lieux d'une chambre ou d'un local, avec
-- constat contradictoire d'un second personnel (RSM-198, 263). Aucune donnée d'élève. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_materiel_stock (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    libelle           TEXT NOT NULL,
    lieu              TEXT NOT NULL DEFAULT '',
    quantite          INTEGER NOT NULL DEFAULT 0,
    seuil             INTEGER NOT NULL DEFAULT 0,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_stock_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_materiel_stock_lieu_chk CHECK (char_length(lieu) <= 120),
    CONSTRAINT ent_materiel_stock_quantite_chk CHECK (quantite BETWEEN 0 AND 1000000),
    CONSTRAINT ent_materiel_stock_seuil_chk CHECK (seuil BETWEEN 0 AND 1000000),
    CONSTRAINT ent_materiel_stock_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE TABLE IF NOT EXISTS public.ent_materiel_stock_mouvement (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    stock_id          UUID NOT NULL,
    delta             INTEGER NOT NULL,
    motif             TEXT NOT NULL DEFAULT '',
    par_user_id       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_stock_mouvement_motif_chk CHECK (char_length(motif) <= 200),
    CONSTRAINT ent_materiel_stock_mouvement_stock_fkey FOREIGN KEY (etablissement_id, stock_id)
        REFERENCES public.ent_materiel_stock (etablissement_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS public.ent_materiel_etat_lieux (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    lieu              TEXT NOT NULL,
    moment            TEXT NOT NULL,
    observations      TEXT NOT NULL,
    fait_par          UUID NOT NULL,
    fait_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    contre_signe_par  UUID,
    contre_signe_le   TIMESTAMPTZ,
    CONSTRAINT ent_materiel_etat_lieux_lieu_chk CHECK (char_length(btrim(lieu)) BETWEEN 1 AND 120),
    CONSTRAINT ent_materiel_etat_lieux_moment_chk CHECK (moment IN ('entree', 'sortie')),
    CONSTRAINT ent_materiel_etat_lieux_obs_chk CHECK (char_length(btrim(observations)) BETWEEN 1 AND 2000),
    CONSTRAINT ent_materiel_etat_lieux_contre_chk CHECK (contre_signe_par IS NULL OR contre_signe_par <> fait_par)
);
CREATE INDEX IF NOT EXISTS ent_materiel_etat_lieux_lieu_idx ON public.ent_materiel_etat_lieux (etablissement_id, lieu, fait_le DESC);

SELECT ent_rls_poser(ARRAY['ent_materiel_stock', 'ent_materiel_stock_mouvement', 'ent_materiel_etat_lieux']);
