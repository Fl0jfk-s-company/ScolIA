-- Socle 18, lot FO3 (écrans de signature) — migration 7208 : la demande de signature d'un accord par la famille.
--
-- Quand un accord exige une preuve, la famille prépare depuis son écran le document qu'elle signe avec la brique du
-- socle 7 (lot D6). Cette table retient **ce qui a été mis dans le document** (version et choix), pour que la décision
-- enregistrée après la signature soit exactement celle qui a été signée. Ajout seul. Additif, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS ent_acc_signature_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_id UUID NOT NULL,
    version_id UUID NOT NULL,
    sujet_eleve_id UUID NOT NULL,
    demandeur_user_id UUID NOT NULL,
    document_id UUID NOT NULL,
    signataire_id UUID NOT NULL,
    -- `code=1` ou `code=0`, triés, séparés par des virgules.
    choix TEXT NOT NULL CHECK (choix ~ '^[a-z][a-z0-9_]{1,39}=[01](,[a-z][a-z0-9_]{1,39}=[01]){0,39}$'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_acc_signature_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acc_signature_demande_version_cfk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES ent_acc_version (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_acc_signature_demande_idx
    ON ent_acc_signature_demande (etablissement_id, demandeur_user_id, version_id, sujet_eleve_id);

SELECT ent_rls_poser(ARRAY['ent_acc_signature_demande']);
