-- Socle 3, I10 : contacts (familles intéressées sans dossier) et leur entonnoir. Données minimales, purgées après
-- trois ans sans geste (`inscriptions_contacts.rs`).

CREATE TABLE IF NOT EXISTS ent_inscription_contact (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 100),
    prenom TEXT CHECK (prenom IS NULL OR length(prenom) <= 100),
    email TEXT CHECK (email IS NULL OR length(email) <= 254),
    telephone TEXT CHECK (telephone IS NULL OR length(telephone) <= 30),
    enfant_prenom TEXT CHECK (enfant_prenom IS NULL OR length(enfant_prenom) <= 100),
    niveau_vise TEXT CHECK (niveau_vise IS NULL OR length(niveau_vise) <= 20),
    annee_visee TEXT CHECK (annee_visee IS NULL OR length(annee_visee) <= 9),
    origine TEXT NOT NULL CHECK (origine IN ('porte_ouverte', 'site', 'telephone', 'visite', 'recommandation', 'autre')),
    note TEXT CHECK (note IS NULL OR length(note) <= 1000),
    etape TEXT NOT NULL DEFAULT 'nouveau' CHECK (etape IN ('nouveau', 'recontacte', 'visite', 'abandonne')),
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inscription_contact_moyen_chk CHECK (email IS NOT NULL OR telephone IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS ent_inscription_contact_etab_idx
    ON ent_inscription_contact (etablissement_id, cree_le DESC);

SELECT ent_rls_poser(ARRAY['ent_inscription_contact']);
