-- Socle 18, lot FO8 (traductions) — migration 7209 : traduction d'un texte d'accord, saisie par l'établissement.
--
-- Une traduction est rattachée à une **version** : un nouveau texte français ne garde jamais une ancienne traduction.
-- Le français fait foi et reste toujours servi. Aucune traduction automatique. Additif, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS ent_acc_traduction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    langue TEXT NOT NULL CHECK (langue ~ '^[a-z]{2,3}$' AND langue <> 'fr'),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 20000),
    redige_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_acc_traduction_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acc_traduction_langue_uq UNIQUE (etablissement_id, version_id, langue),
    CONSTRAINT ent_acc_traduction_version_cfk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES ent_acc_version (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_acc_traduction']);
