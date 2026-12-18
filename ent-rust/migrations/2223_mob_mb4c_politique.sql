-- Socle 11, lot MB4c (plage 2220–2239) : politique mobile de l'établissement.
-- Réf. : docs/socles/11_MOBILE.md §26.1 (2222 de la conception), S-1101, S-1105. Additive, rejouable, RLS par `ent_rls_poser`.
-- Une ligne par établissement, créée à la première modification ; sans ligne, les valeurs par défaut du code
-- s'appliquent (la même que les défauts ci-dessous).

CREATE TABLE IF NOT EXISTS ent_mob_politique (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Délai de reverrouillage de l'appli en arrière-plan (minutes), S-1101.
    verrouillage_min SMALLINT NOT NULL DEFAULT 5 CHECK (verrouillage_min BETWEEN 1 AND 15),
    apercus_defaut TEXT NOT NULL DEFAULT 'deverrouille' CHECK (apercus_defaut IN ('aucun', 'deverrouille')),
    postes_partages BOOLEAN NOT NULL DEFAULT true,
    refuser_appareil_modifie_c2 BOOLEAN NOT NULL DEFAULT true,
    pause_eleves TEXT NOT NULL DEFAULT 'fin_des_cours' CHECK (pause_eleves IN ('fin_des_cours', 'recreation')),
    -- Délai de grâce de la présence du titulaire après un déverrouillage (secondes), S-1109 : 0 pour les familles.
    presence_grace_familles_s SMALLINT NOT NULL DEFAULT 0 CHECK (presence_grace_familles_s BETWEEN 0 AND 300),
    presence_grace_personnels_s SMALLINT NOT NULL DEFAULT 60 CHECK (presence_grace_personnels_s BETWEEN 0 AND 300),
    modifie_par UUID NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT ent_rls_poser(ARRAY['ent_mob_politique']);
