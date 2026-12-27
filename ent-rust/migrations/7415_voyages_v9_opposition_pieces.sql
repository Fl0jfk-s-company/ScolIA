-- 7415 — Socle 42, lot V9 « étranger » (1/2) : opposition ou interdiction de sortie du territoire (VOY-198),
-- pièces d'identité « vues » (VOY-199) et deux exigences de plus (pièce d'identité, AST). Additive, rejouable.
-- Réf. : 42_SORTIES_VOYAGES.md §5.4, §8.2, §9.3, §16, §21.3 ; D21 (07_DOCUMENTS.md).

-- ───── Opposition (OST) ou interdiction (IST) de sortie du territoire, par élève ─────
-- Ajout seul : une ligne « posée » (type, date de décision reçue, fin éventuelle) ; une ligne « levée » (date de la levée)
-- qui renvoie à la ligne posée. AUCUN détail judiciaire : ni juridiction, ni référence, ni motif. Seule la colonne
-- `eleve_id` peut changer (fusion de deux fiches d'élève, règle 28) ; tout le reste est figé.
CREATE TABLE IF NOT EXISTS ent_eleve_opposition_sortie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('posee', 'levee')),
    type TEXT CHECK (type IS NULL OR type IN ('OST', 'IST')),
    decision_le DATE,
    fin_le DATE,
    pose_id UUID,
    levee_le DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_eleve_opposition_sortie_forme_chk CHECK (
        (action = 'posee' AND type IS NOT NULL AND decision_le IS NOT NULL AND pose_id IS NULL AND levee_le IS NULL)
        OR (action = 'levee' AND type IS NULL AND decision_le IS NULL AND fin_le IS NULL AND pose_id IS NOT NULL AND levee_le IS NOT NULL)),
    CONSTRAINT ent_eleve_opposition_sortie_fin_chk CHECK (fin_le IS NULL OR decision_le IS NULL OR fin_le >= decision_le),
    CONSTRAINT ent_eleve_opposition_sortie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_eleve_opposition_sortie_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id),
    CONSTRAINT ent_eleve_opposition_sortie_pose_fk FOREIGN KEY (etablissement_id, pose_id)
        REFERENCES ent_eleve_opposition_sortie (etablissement_id, id)
);
-- Une opposition ne se lève qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_eleve_opposition_sortie_levee_uq
    ON ent_eleve_opposition_sortie (etablissement_id, pose_id) WHERE action = 'levee';
CREATE INDEX IF NOT EXISTS ent_eleve_opposition_sortie_eleve_idx
    ON ent_eleve_opposition_sortie (etablissement_id, eleve_id, cree_le DESC);

CREATE OR REPLACE FUNCTION ent_eleve_opposition_sortie_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% est en ajout seul', TG_TABLE_NAME USING ERRCODE = '42501';
    END IF;
    -- Seul le rattachement à la fiche conservée (fusion d'élèves) est permis.
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.action IS DISTINCT FROM OLD.action OR NEW.type IS DISTINCT FROM OLD.type
       OR NEW.decision_le IS DISTINCT FROM OLD.decision_le OR NEW.fin_le IS DISTINCT FROM OLD.fin_le
       OR NEW.pose_id IS DISTINCT FROM OLD.pose_id OR NEW.levee_le IS DISTINCT FROM OLD.levee_le
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le OR NEW.cree_par_user_id IS DISTINCT FROM OLD.cree_par_user_id THEN
        RAISE EXCEPTION '% est en ajout seul', TG_TABLE_NAME USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_eleve_opposition_sortie_immuable ON ent_eleve_opposition_sortie;
CREATE TRIGGER ent_eleve_opposition_sortie_immuable
    BEFORE UPDATE OR DELETE ON ent_eleve_opposition_sortie
    FOR EACH ROW EXECUTE FUNCTION ent_eleve_opposition_sortie_garde();

-- ───── Pièce d'identité (ou AST, pièce du signataire) « vue » par un agent ─────
-- Aucune copie par défaut : la ligne dit seulement quelle pièce a été vue, quand et par qui. Une copie n'existe que si
-- l'établissement l'autorise (réglage `voyages.copie_identite_conservee`) : elle vit alors dans `ent_sortie_piece_depot`
-- (purge `copies_identite`), jamais ici. Ajout seul.
CREATE TABLE IF NOT EXISTS ent_sortie_piece_vue (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    participant_id UUID NOT NULL,
    type_piece TEXT NOT NULL CHECK (type_piece IN ('cni', 'passeport', 'titre_sejour', 'ast', 'piece_signataire')),
    vue_le DATE NOT NULL,
    valable_jusqu_au DATE,
    copie_conservee BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    agent_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_piece_vue_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_piece_vue_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_sortie_piece_vue_participant_idx
    ON ent_sortie_piece_vue (etablissement_id, sortie_id, participant_id, cree_le DESC);
DROP TRIGGER IF EXISTS ent_sortie_piece_vue_immuable ON ent_sortie_piece_vue;
CREATE TRIGGER ent_sortie_piece_vue_immuable
    BEFORE UPDATE ON ent_sortie_piece_vue
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

-- ───── Deux exigences de plus pour une sortie à l'étranger (§9.3) ─────
-- `piece_identite` (tous) et `autorisation_sortie_territoire` (mineurs). Leur état est tenu par le lot V9 : « remplie » dès
-- qu'un agent a vu la pièce ; la direction ne les déroge jamais.
DO $$
BEGIN
    ALTER TABLE ent_sortie_exigence DROP CONSTRAINT IF EXISTS ent_sortie_exigence_code_check;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_exigence_code_v9_chk') THEN
        ALTER TABLE ent_sortie_exigence ADD CONSTRAINT ent_sortie_exigence_code_v9_chk CHECK (code IN (
            'autorisation_participation', 'desaccord_titulaire', 'autorisation_soins', 'droit_image',
            'piece_identite', 'autorisation_sortie_territoire'));
    END IF;
END $$;

SELECT ent_rls_poser(ARRAY['ent_eleve_opposition_sortie', 'ent_sortie_piece_vue']);
