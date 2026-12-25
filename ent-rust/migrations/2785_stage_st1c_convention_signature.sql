-- Socle 39 (stages), lot ST1 (c) : la convention d'un dossier (document et circuit de signature du socle 7) et le
-- lien personnel de signature conservé **scellé** pour pouvoir le renvoyer (l'empreinte seule reste la clé d'entrée).

ALTER TABLE ent_doc_signataire ADD COLUMN IF NOT EXISTS lien_scelle TEXT
    CHECK (lien_scelle IS NULL OR length(lien_scelle) <= 1000);

CREATE TABLE IF NOT EXISTS ent_stage_convention (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    document_id UUID NOT NULL,
    circuit_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'a_signer' CHECK (etat IN ('a_signer', 'signee', 'annulee')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_personne_id UUID,
    signee_le TIMESTAMPTZ,
    CONSTRAINT ent_stage_convention_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_convention_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_convention_document_fk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_convention_circuit_fk FOREIGN KEY (etablissement_id, circuit_id)
        REFERENCES ent_doc_circuit (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule convention en vigueur par dossier : une nouvelle suppose l'annulation de la précédente.
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_convention_active_uq
    ON ent_stage_convention (etablissement_id, stage_id) WHERE etat <> 'annulee';
CREATE INDEX IF NOT EXISTS ent_stage_convention_stage_idx ON ent_stage_convention (etablissement_id, stage_id, cree_le);
CREATE INDEX IF NOT EXISTS ent_stage_convention_circuit_idx ON ent_stage_convention (etablissement_id, circuit_id);

SELECT ent_rls_poser(ARRAY['ent_stage_convention']);
