-- Socle 18, lot FO8 — migration 7205 : relances du renouvellement de rentrée (`docs/socles/18_FORMULAIRES.md` §10, FRM-209).
--
-- Une ligne par envoi : quel jour, par qui, à combien de comptes. Au plus un envoi par campagne et par jour. Aucune
-- donnée d'élève ni de destinataire : les messages eux-mêmes vivent dans les notifications (socle 8). Additif,
-- rejouable, sans JSON, sans date UTC.

CREATE TABLE IF NOT EXISTS ent_acc_relance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    jour DATE NOT NULL,
    nb_destinataires INTEGER NOT NULL CHECK (nb_destinataires >= 1),
    envoyee_par_user_id UUID NOT NULL,
    envoyee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_acc_relance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acc_relance_jour_uq UNIQUE (etablissement_id, campagne_id, jour),
    CONSTRAINT ent_acc_relance_campagne_cfk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_acc_campagne (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_acc_relance']);
