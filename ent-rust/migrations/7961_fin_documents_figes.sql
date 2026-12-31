-- Socle 24, lot F5 (R-F16) : le document d'une pièce émise est rendu une fois, conservé avec son empreinte, et le
-- duplicata est ce même document. Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_fin_document (
    facture_id UUID PRIMARY KEY REFERENCES ent_fac_facture (id) ON DELETE RESTRICT,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contenu BYTEA NOT NULL,
    empreinte TEXT NOT NULL,
    -- Adresse imprimée : si elle n'est plus celle que tous les payeurs partagent, le document n'est plus servi tel quel.
    adresse TEXT,
    rendu_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE ent_fin_document ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_fin_document FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_fin_document;
CREATE POLICY ent_rls_etablissement ON ent_fin_document FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));

-- Un document conservé ne se réécrit pas et ne s'efface pas.
CREATE OR REPLACE FUNCTION ent_trg_fin_document_fige() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'ent_fin_document %: un document émis ne se modifie pas', OLD.facture_id
        USING ERRCODE = 'restrict_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_fin_document_fige ON ent_fin_document;
CREATE TRIGGER ent_fin_document_fige BEFORE UPDATE OR DELETE ON ent_fin_document
    FOR EACH ROW EXECUTE FUNCTION ent_trg_fin_document_fige();
