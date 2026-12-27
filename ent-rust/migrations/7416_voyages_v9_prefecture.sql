-- 7416 — Socle 42, lot V9 « étranger » (2/2) : dossier préfecture des élèves de pays tiers (VOY-235). Additive, rejouable.
-- Source manquante : la nationalité de l'élève et son titre de séjour n'existent nulle part dans le dossier élève. Le lot
-- ajoute le MINIMUM, par participant et pour cette sortie seulement (jamais une donnée d'identité de l'élève lui-même),
-- supprimé avec le participant ou la sortie (catégorie « dossier », §21.3). Aucune donnée de santé.

CREATE TABLE IF NOT EXISTS ent_sortie_prefecture_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    participant_id UUID NOT NULL,
    nationalite TEXT NOT NULL CHECK (length(btrim(nationalite)) BETWEEN 2 AND 80),
    titre_nature TEXT CHECK (titre_nature IS NULL OR titre_nature IN ('titre_sejour', 'visa', 'recepisse', 'autre')),
    titre_numero TEXT CHECK (titre_numero IS NULL OR length(btrim(titre_numero)) BETWEEN 1 AND 40),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_prefecture_ligne_uq UNIQUE (participant_id),
    CONSTRAINT ent_sortie_prefecture_ligne_titre_chk CHECK ((titre_nature IS NULL) = (titre_numero IS NULL)),
    CONSTRAINT ent_sortie_prefecture_ligne_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_prefecture_ligne_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_sortie_prefecture_ligne_sortie_idx
    ON ent_sortie_prefecture_ligne (etablissement_id, sortie_id);

-- « Transmis à la préfecture le » : geste humain, en ajout seul (la plus récente ligne fait foi).
CREATE TABLE IF NOT EXISTS ent_sortie_prefecture_transmission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    transmis_le DATE NOT NULL,
    nb_eleves INTEGER NOT NULL CHECK (nb_eleves >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_prefecture_transmission_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_sortie_prefecture_transmission_sortie_idx
    ON ent_sortie_prefecture_transmission (etablissement_id, sortie_id, cree_le DESC);
DROP TRIGGER IF EXISTS ent_sortie_prefecture_transmission_immuable ON ent_sortie_prefecture_transmission;
CREATE TRIGGER ent_sortie_prefecture_transmission_immuable
    BEFORE UPDATE ON ent_sortie_prefecture_transmission
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

-- Nouveaux rappels (jamais aux familles) : le dossier préfecture est à préparer à J-35 (porteur et direction) ; un accompagnateur
-- sans avis d'honorabilité reçu à J-3 (direction seule).
DO $$
BEGIN
    ALTER TABLE ent_sortie_rappel DROP CONSTRAINT IF EXISTS ent_sortie_rappel_code_check;
    ALTER TABLE ent_sortie_rappel DROP CONSTRAINT IF EXISTS ent_sortie_rappel_code_v3_chk;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_rappel_code_v9_chk') THEN
        ALTER TABLE ent_sortie_rappel ADD CONSTRAINT ent_sortie_rappel_code_v9_chk CHECK (code IN (
            'reunion_parents', 'dossier_bloque', 'effectif', 'liste_car', 'communication_parents',
            'signatures_en_attente', 'dossier_prefecture', 'fijais_avis'));
    END IF;
END $$;

SELECT ent_rls_poser(ARRAY['ent_sortie_prefecture_ligne', 'ent_sortie_prefecture_transmission']);
