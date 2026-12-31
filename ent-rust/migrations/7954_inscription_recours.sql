-- Socle 3, INS-66 (R-I12) : recours contre une décision (refus, liste d'attente, non-réinscription).
-- Enregistré et suivi ; la réponse est une décision humaine motivée.

CREATE TABLE IF NOT EXISTS ent_inscription_recours (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL REFERENCES ent_inscription_dossier (id) ON DELETE CASCADE,
    recu_le DATE NOT NULL,
    auteur TEXT NOT NULL CHECK (length(btrim(auteur)) BETWEEN 1 AND 160),
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 3 AND 2000),
    reponse_avant DATE NOT NULL,
    reponse TEXT CHECK (reponse IS NULL OR length(btrim(reponse)) BETWEEN 3 AND 2000),
    repondu_le TIMESTAMPTZ,
    repondu_par UUID,
    enregistre_par UUID,
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inscription_recours_reponse_chk CHECK ((reponse IS NULL) = (repondu_le IS NULL))
);

CREATE INDEX IF NOT EXISTS ent_inscription_recours_dossier_idx
    ON ent_inscription_recours (etablissement_id, dossier_id);

SELECT ent_rls_poser(ARRAY['ent_inscription_recours']);
