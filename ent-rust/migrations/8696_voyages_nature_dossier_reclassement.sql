-- 8696 — Socle 42 : nature de demande (liste réglable par établissement), dossier comptable déposé dans les documents
-- de la sortie, écriture de reclassement d'une facture validée après coup. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_sortie_natures (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelles TEXT[] NOT NULL CHECK (cardinality(libelles) BETWEEN 1 AND 30),
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT ent_rls_poser(ARRAY['ent_sortie_natures']);

ALTER TABLE public.ent_sortie ADD COLUMN IF NOT EXISTS nature_demande TEXT CHECK (char_length(nature_demande) <= 80);
ALTER TABLE public.ent_sortie_facture ADD COLUMN IF NOT EXISTS reclassement_ecriture_id UUID;

DO $$
BEGIN
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_v2_chk;
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_v3_chk;
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_check;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v4_chk') THEN
        ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v4_chk CHECK (
            type IN ('budget', 'circulaire', 'demande_devis', 'devis', 'bon_commande', 'avenant',
                     'ordre_mission', 'autorisation_adulte', 'liste_nominative', 'liste_officielle',
                     'bon_pour_accord', 'dossier_comptable'));
    END IF;
END $$;
