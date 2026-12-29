-- 8552 — Socle 16, lot M10f (`docs/socles/16_MESSAGERIE.md` §14, MSG-221, MSG-252, MSG-333, R-M60) : signalement d'un
-- comportement par un personnel, et revue des gels. Additive, rejouable.

CREATE TABLE IF NOT EXISTS ent_msg_comportement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    signale_par_user_id UUID NOT NULL,
    vise_user_id UUID NOT NULL,
    fil_id UUID,
    motif TEXT NOT NULL CHECK (motif IN ('harcelement', 'injures', 'volume_excessif', 'menaces', 'autre')),
    description TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 10 AND 2000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'traite')),
    decision TEXT CHECK (decision IN ('classe', 'restriction', 'transmis')),
    traite_par_user_id UUID,
    traite_le TIMESTAMPTZ,
    FOREIGN KEY (etablissement_id, fil_id) REFERENCES ent_msg_fil (etablissement_id, id),
    CONSTRAINT ent_msg_comportement_traite_chk CHECK (
        (etat = 'traite') = (decision IS NOT NULL) AND (etat = 'traite') = (traite_par_user_id IS NOT NULL)
        AND (etat = 'traite') = (traite_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_msg_comportement_ouvert_idx
    ON ent_msg_comportement (etablissement_id, cree_le) WHERE etat = 'ouvert';

-- Maintien motivé d'un gel à la revue annuelle : ajout seul.
CREATE TABLE IF NOT EXISTS ent_msg_gel_revue (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 10 AND 1000),
    decide_par_user_id UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, fil_id) REFERENCES ent_msg_fil (etablissement_id, id)
);
DROP TRIGGER IF EXISTS ent_msg_gel_revue_ajout_seul ON ent_msg_gel_revue;
CREATE TRIGGER ent_msg_gel_revue_ajout_seul BEFORE UPDATE OR DELETE ON ent_msg_gel_revue
    FOR EACH ROW EXECUTE FUNCTION ent_msg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_msg_comportement', 'ent_msg_gel_revue']);
