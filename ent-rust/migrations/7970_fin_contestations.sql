-- Socle 24, lot F7 : une famille conteste une ligne (ou une pièce) ; la comptabilité répond. Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_fin_contestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    eleve_id UUID,
    ligne_libelle TEXT NOT NULL DEFAULT '',
    auteur UUID NOT NULL,
    message TEXT NOT NULL CHECK (length(btrim(message)) BETWEEN 3 AND 1000),
    statut TEXT NOT NULL DEFAULT 'ouverte' CHECK (statut IN ('ouverte', 'traitee')),
    reponse TEXT CHECK (reponse IS NULL OR length(btrim(reponse)) BETWEEN 3 AND 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traitee_le TIMESTAMPTZ,
    traitee_par UUID,
    CONSTRAINT ent_fin_contestation_traitee_chk CHECK ((statut = 'traitee') = (reponse IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_fin_contestation_idx
    ON ent_fin_contestation (etablissement_id, statut, cree_le);

SELECT ent_rls_poser(ARRAY['ent_fin_contestation']);
