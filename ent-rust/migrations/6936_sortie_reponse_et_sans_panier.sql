-- 6936 — Sorties : adresse de réponse (Reply-To) des e-mails aux transporteurs et à la cuisine, réglable par
-- établissement ; « pas de panier » mémorisé (un refus n'est pas un panier non encore calculé).

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                    WHERE table_schema = 'public' AND table_name = 'ent_sortie_reglage'
                      AND column_name = 'reponse_email') THEN
        ALTER TABLE ent_sortie_reglage ADD COLUMN reponse_email TEXT
            CHECK (reponse_email IS NULL
                   OR (length(reponse_email) BETWEEN 6 AND 254
                       AND reponse_email = lower(btrim(reponse_email))
                       AND strpos(reponse_email, chr(59)) = 0
                       AND reponse_email ~ '^[^@[:space:]<>,"]+@[^@[:space:]<>,"]+\.[^@[:space:]<>,"]+$'));
    END IF;
END
$$;

-- Une personne (participant ou adulte) pour qui la commande ne prévoit explicitement aucun panier.
CREATE TABLE IF NOT EXISTS ent_sortie_repas_sans_panier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    commande_id UUID NOT NULL,
    participant_id UUID,
    encadrant_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID,
    CONSTRAINT ent_sortie_repas_sans_panier_cible_chk CHECK (
        (participant_id IS NOT NULL) <> (encadrant_id IS NOT NULL)),
    CONSTRAINT ent_sortie_repas_sans_panier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_repas_sans_panier_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES ent_sortie_repas_commande (etablissement_id, id),
    CONSTRAINT ent_sortie_repas_sans_panier_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_repas_sans_panier_encadrant_fk FOREIGN KEY (etablissement_id, encadrant_id)
        REFERENCES ent_sortie_encadrant (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sortie_repas_sans_panier_participant_uq
    ON ent_sortie_repas_sans_panier (commande_id, participant_id) WHERE participant_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_sortie_repas_sans_panier_encadrant_uq
    ON ent_sortie_repas_sans_panier (commande_id, encadrant_id) WHERE encadrant_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_sortie_repas_sans_panier']);
