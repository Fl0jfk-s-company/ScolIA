-- Mentions légales et informations de confidentialité affichées sans session (obligation légale : LCEN art. 6).
-- Rien n'est prérempli : ce que l'établissement ne saisit pas reste absent de la page. Le nom, l'adresse et les
-- contacts généraux restent dans `ent_etablissement_profil` (source unique) ; cette table ne porte que ce qui est
-- propre aux mentions. Migration additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_etablissement_mentions (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    editeur_nom TEXT CHECK (editeur_nom IS NULL OR length(editeur_nom) <= 200),
    forme_juridique TEXT CHECK (forme_juridique IS NULL OR length(forme_juridique) <= 120),
    siret TEXT CHECK (siret IS NULL OR siret ~ '^[0-9]{14}$'),
    directeur_publication TEXT CHECK (directeur_publication IS NULL OR length(directeur_publication) <= 200),
    hebergeur_nom TEXT CHECK (hebergeur_nom IS NULL OR length(hebergeur_nom) <= 200),
    hebergeur_adresse TEXT CHECK (hebergeur_adresse IS NULL OR length(hebergeur_adresse) <= 400),
    hebergeur_telephone TEXT CHECK (hebergeur_telephone IS NULL OR length(hebergeur_telephone) <= 32),
    complement_mentions TEXT CHECK (complement_mentions IS NULL OR length(complement_mentions) <= 4000),
    complement_confidentialite TEXT
        CHECK (complement_confidentialite IS NULL OR length(complement_confidentialite) <= 8000),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE ent_etablissement_mentions ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_etablissement_mentions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_etablissement_mentions;
CREATE POLICY ent_rls_etablissement ON ent_etablissement_mentions FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
