-- 6937 — Sorties : images de signature (une par signataire) et de cachet (une par établissement),
-- document « Bon pour accord » et pièce jointe supplémentaire de l'envoi de la commande.

CREATE TABLE IF NOT EXISTS ent_sortie_image_signature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('signature', 'cachet')),
    -- Titulaire de la signature ; absent pour le cachet, qui est celui de l'établissement.
    user_id UUID,
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) BETWEEN 1 AND 300),
    mime TEXT NOT NULL CHECK (mime IN ('image/png', 'image/jpeg')),
    taille INTEGER NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    depose_par_user_id UUID NOT NULL,
    -- Une image remplacée ou retirée n'est pas effacée : on sait ce qui a pu être apposé.
    retiree_le TIMESTAMPTZ,
    CONSTRAINT ent_sortie_image_signature_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_image_signature_titulaire_chk CHECK ((nature = 'signature') = (user_id IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sortie_image_signature_active_uq
    ON ent_sortie_image_signature (etablissement_id, nature, coalesce(user_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE retiree_le IS NULL;

DO $$
BEGIN
    -- v1 (648) et v3 (748, liste officielle) sont remplacées : sinon l'une refuserait le bon pour accord.
    -- Retrait à chaque passage (au rejeu, 648 et 748 les reposent avant ce fichier).
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_v1_chk;
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_v3_chk;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v2_chk') THEN
        ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v2_chk CHECK (
            type IN ('budget', 'circulaire', 'demande_devis', 'devis', 'bon_commande', 'avenant',
                     'ordre_mission', 'autorisation_adulte', 'liste_nominative', 'liste_officielle',
                     'bon_pour_accord'));
    END IF;
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                    WHERE table_schema = 'public' AND table_name = 'ent_sortie_envoi'
                      AND column_name = 'document_joint_id') THEN
        ALTER TABLE ent_sortie_envoi ADD COLUMN document_joint_id UUID;
        ALTER TABLE ent_sortie_envoi ADD CONSTRAINT ent_sortie_envoi_document_joint_fk
            FOREIGN KEY (etablissement_id, document_joint_id)
            REFERENCES ent_sortie_document (etablissement_id, id);
    END IF;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_sortie_image_signature']);
