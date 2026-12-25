-- 6912 — Annuaire téléphonique « Qui appeler ? » : postes, lignes directes et portables professionnels, et
-- numéros d'urgence propres à l'établissement. Jamais de numéro personnel. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_annuaire_tel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (length(libelle) BETWEEN 1 AND 120),
    categorie TEXT NOT NULL DEFAULT 'service' CHECK (categorie IN ('urgence', 'service', 'personne')),
    poste TEXT CHECK (poste IS NULL OR length(poste) <= 20),
    ligne_directe TEXT CHECK (ligne_directe IS NULL OR length(ligne_directe) <= 30),
    portable TEXT CHECK (portable IS NULL OR length(portable) <= 30),
    -- Mots par lesquels on cherche aussi cette entrée (« vie scolaire, CPE, absences »).
    synonymes TEXT CHECK (synonymes IS NULL OR length(synonymes) <= 300),
    agent_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_annuaire_tel_numero_chk CHECK (coalesce(poste, ligne_directe, portable) IS NOT NULL),
    CONSTRAINT ent_annuaire_tel_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_annuaire_tel_libelle_uq
    ON ent_annuaire_tel (etablissement_id, lower(libelle));

SELECT ent_rls_poser(ARRAY['ent_annuaire_tel']);
