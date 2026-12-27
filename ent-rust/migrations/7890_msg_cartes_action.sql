-- Messagerie, cartes d'action (socle 16, MSG-116 et §18) : le personnel joint à un message un raccourci vers le geste
-- attendu (justifier une absence, répondre à un formulaire, signer, prendre rendez-vous, voir une facture).
-- La carte ne porte que la nature : ni texte libre, ni identifiant d'objet. Le fil se lit par le message (une
-- fusion ou une scission déplace le message, et la carte le suit).
-- Le socle propriétaire revérifie les
-- droits quand la personne ouvre l'écran (R-M : une carte n'exécute jamais rien).

CREATE TABLE IF NOT EXISTS ent_msg_carte_action (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN
        ('justifier_absence', 'formulaire', 'signature', 'rendez_vous', 'facture')),
    ajoutee_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_msg_carte_action_uq UNIQUE (message_id, nature),
    CONSTRAINT ent_msg_carte_action_msg_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_msg (etablissement_id, id)
);
DROP TRIGGER IF EXISTS ent_msg_carte_action_ajout_seul_trg ON ent_msg_carte_action;
CREATE TRIGGER ent_msg_carte_action_ajout_seul_trg BEFORE UPDATE OR DELETE ON ent_msg_carte_action
    FOR EACH ROW EXECUTE FUNCTION ent_msg_ajout_seul();

ALTER TABLE ent_msg_carte_action ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_msg_carte_action FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_msg_carte_action;
CREATE POLICY ent_rls_etablissement ON ent_msg_carte_action FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
