-- Socle 23, lot B6 : suivi de la distribution des bulletins (BUL-207 et BUL-208). Additive et rejouable.
-- Ouverture : la première fois qu'un destinataire figé lit la version publiée. Remise : bulletin remis en main propre.
CREATE TABLE IF NOT EXISTS eva_v15_ouverture (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL REFERENCES ent_bulletin (id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (bulletin_id, user_id)
);
CREATE INDEX IF NOT EXISTS eva_v15_ouverture_etab_idx ON eva_v15_ouverture (etablissement_id, bulletin_id);

CREATE TABLE IF NOT EXISTS eva_v15_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL REFERENCES ent_bulletin (id) ON DELETE CASCADE,
    qualite TEXT NOT NULL CHECK (qualite IN ('responsable', 'eleve')),
    -- Compte du destinataire servi ; vide : remis à tous ceux de cette qualité.
    user_id UUID,
    remis_le DATE NOT NULL,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS eva_v15_remise_bulletin_idx ON eva_v15_remise (etablissement_id, bulletin_id);
CREATE UNIQUE INDEX IF NOT EXISTS eva_v15_remise_uq
    ON eva_v15_remise (bulletin_id, qualite, COALESCE(user_id, '00000000-0000-0000-0000-000000000000'::uuid), remis_le);

-- Ouvrir un document du dossier cherche s'il s'agit d'un bulletin (même fichier).
CREATE INDEX IF NOT EXISTS ent_bulletin_fichier_idx ON ent_bulletin (etablissement_id, storage_key);

-- Relances envoyées : la règle « une par semaine au plus » se lit ici, à l'heure du serveur métier.
CREATE TABLE IF NOT EXISTS eva_v15_relance (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL REFERENCES ent_bulletin (id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    relance_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (bulletin_id, user_id, relance_le)
);

SELECT public.ent_rls_poser(ARRAY['eva_v15_ouverture', 'eva_v15_remise', 'eva_v15_relance']);
