-- 3036 — Socle 51, lot PBA14 : reprise des données d'un logiciel de CFA par une zone TRANSITOIRE (lots et lignes colonne/valeur en
-- texte, détruits à 60 jours), convertie en propositions d'import (PBA8) sans jamais créer de contrat seule
-- (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §25 ; PBA-262, 263 ; R-PBA6, R-PBA7). Idempotente et rejouable : un lot déjà déposé
-- (même empreinte) n'est pas redéposé. Aucune colonne JSON ni tableau ; les fonctions fixent leur `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_reprise_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    depose_par_user_id UUID NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_reprise_lot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_apprentissage_reprise_lot_empreinte_uq UNIQUE (etablissement_id, empreinte)
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_reprise_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    colonne TEXT NOT NULL CHECK (char_length(btrim(colonne)) BETWEEN 1 AND 60),
    valeur TEXT NOT NULL CHECK (char_length(valeur) <= 500),
    statut TEXT NOT NULL DEFAULT 'attente' CHECK (statut IN ('attente', 'repris', 'rejete')),
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_reprise_ligne_uq UNIQUE (lot_id, numero, colonne),
    CONSTRAINT ent_apprentissage_reprise_ligne_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_apprentissage_reprise_lot (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_reprise_ligne_idx ON public.ent_apprentissage_reprise_ligne (etablissement_id, lot_id, numero);

SELECT ent_rls_poser(ARRAY['ent_apprentissage_reprise_lot', 'ent_apprentissage_reprise_ligne']);
