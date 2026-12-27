-- Socle 32, lots ET9 et ET11 : quota ajusté à la main, réglage de conservation, gel pour contentieux et effacements
-- programmés (proposés par une personne, validés par une autre). Rien ne s'efface seul. Additif, rejouable.

ALTER TABLE public.ent_espace ADD COLUMN IF NOT EXISTS quota_manuel BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS public.ent_espace_conservation_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mois_apres_archivage INTEGER NOT NULL DEFAULT 12 CHECK (mois_apres_archivage BETWEEN 1 AND 120),
    regle_par UUID NOT NULL,
    regle_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_espace_contentieux (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    espace_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    pose_par UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_par UUID,
    leve_le TIMESTAMPTZ
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_espace_contentieux_actif_uq
    ON public.ent_espace_contentieux (etablissement_id, espace_id) WHERE leve_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_espace_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    propose_par UUID NOT NULL,
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN ('propose', 'execute', 'annule')),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    CONSTRAINT ent_espace_lot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_espace_lot_double_validation CHECK (etat <> 'execute' OR traite_par <> propose_par)
);

CREATE TABLE IF NOT EXISTS public.ent_espace_lot_cible (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    espace_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, lot_id, espace_id),
    CONSTRAINT ent_espace_lot_cible_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_espace_lot (etablissement_id, id) ON DELETE CASCADE
);

SELECT public.ent_rls_poser(ARRAY[
    'ent_espace_conservation_reglage', 'ent_espace_contentieux', 'ent_espace_lot', 'ent_espace_lot_cible']);
