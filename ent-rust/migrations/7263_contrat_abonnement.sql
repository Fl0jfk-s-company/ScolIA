-- Socle 28, lots MS12 et MS13 : vie du contrat (préavis, suspension, fin), journal, factures de l'abonnement. Additif et rejouable.
-- Tables de plateforme : écrites par la console de l'opérateur ; l'établissement ne lit que ses propres lignes (droit `contrat.lire`).

ALTER TABLE plt_etablissement_contrat
    -- Durée du préavis, taux de TVA en centièmes de pour cent (2000 = 20 %), adresse de facturation.
    ADD COLUMN IF NOT EXISTS preavis_jours SMALLINT NOT NULL DEFAULT 90 CHECK (preavis_jours BETWEEN 0 AND 730),
    ADD COLUMN IF NOT EXISTS tva_centiemes INTEGER NOT NULL DEFAULT 2000 CHECK (tva_centiemes BETWEEN 0 AND 10000),
    ADD COLUMN IF NOT EXISTS facturation_nom TEXT CHECK (facturation_nom IS NULL OR char_length(btrim(facturation_nom)) BETWEEN 1 AND 200),
    ADD COLUMN IF NOT EXISTS facturation_adresse TEXT
        CHECK (facturation_adresse IS NULL OR char_length(btrim(facturation_adresse)) BETWEEN 1 AND 400),
    ADD COLUMN IF NOT EXISTS facturation_courriel TEXT
        CHECK (facturation_courriel IS NULL OR facturation_courriel ~ '^[^[:space:]@]+@[^[:space:]@]+$'),
    -- État d'avant la suspension, pour réactiver au bon endroit.
    ADD COLUMN IF NOT EXISTS etat_avant_suspension TEXT
        CHECK (etat_avant_suspension IS NULL OR etat_avant_suspension IN ('pilote', 'essai', 'actif', 'preavis')),
    ADD COLUMN IF NOT EXISTS suspendu_motif TEXT CHECK (suspendu_motif IS NULL OR char_length(btrim(suspendu_motif)) BETWEEN 3 AND 500);

CREATE TABLE IF NOT EXISTS plt_facture_abonnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL REFERENCES ent_etablissement (id),
    -- Numérotation continue par année d'émission, sans trou (attribuée sous verrou, dans la transaction d'émission).
    annee SMALLINT NOT NULL CHECK (annee BETWEEN 2026 AND 2200),
    rang INTEGER NOT NULL CHECK (rang >= 1),
    -- `avoir` : annule une facture émise, qui ne se modifie ni ne s'efface.
    nature TEXT NOT NULL DEFAULT 'facture' CHECK (nature IN ('facture', 'avoir')),
    annule_id UUID REFERENCES plt_facture_abonnement (id),
    periode_debut DATE NOT NULL,
    periode_fin DATE NOT NULL,
    emise_le DATE NOT NULL,
    echeance_le DATE NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    ht_centimes BIGINT NOT NULL CHECK (ht_centimes >= 0),
    tva_centiemes INTEGER NOT NULL CHECK (tva_centiemes BETWEEN 0 AND 10000),
    tva_centimes BIGINT NOT NULL CHECK (tva_centimes >= 0),
    -- Mentions figées au jour de l'émission.
    emetteur_nom TEXT NOT NULL,
    emetteur_adresse TEXT NOT NULL,
    emetteur_siret TEXT NOT NULL CHECK (emetteur_siret ~ '^[0-9]{14}$'),
    emetteur_tva TEXT,
    client_nom TEXT NOT NULL,
    client_adresse TEXT,
    payee_le DATE,
    relances SMALLINT NOT NULL DEFAULT 0 CHECK (relances BETWEEN 0 AND 3),
    relancee_le DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT plt_facture_numero_uq UNIQUE (annee, rang),
    CONSTRAINT plt_facture_periode_chk CHECK (periode_fin >= periode_debut AND echeance_le >= emise_le),
    CONSTRAINT plt_facture_avoir_chk CHECK ((nature = 'avoir') = (annule_id IS NOT NULL))
);
-- Une période ne se facture qu'une fois ; une facture annulée par un avoir libère sa période (contrôle en code, sous verrou).
CREATE UNIQUE INDEX IF NOT EXISTS plt_facture_avoir_uq ON plt_facture_abonnement (annule_id) WHERE annule_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS plt_facture_etab_idx ON plt_facture_abonnement (etablissement_id, emise_le DESC);

CREATE OR REPLACE FUNCTION plt_facture_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'plt_facture_abonnement : une facture ne se supprime jamais' USING ERRCODE = '23514';
    END IF;
    -- Seuls le paiement et les relances changent après l'émission.
    IF (NEW.id, NEW.etablissement_id, NEW.annee, NEW.rang, NEW.nature, NEW.annule_id, NEW.periode_debut, NEW.periode_fin, NEW.emise_le,
        NEW.echeance_le, NEW.libelle, NEW.ht_centimes, NEW.tva_centiemes, NEW.tva_centimes, NEW.emetteur_nom, NEW.emetteur_adresse,
        NEW.emetteur_siret, NEW.emetteur_tva, NEW.client_nom, NEW.client_adresse, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.annee, OLD.rang, OLD.nature, OLD.annule_id, OLD.periode_debut, OLD.periode_fin, OLD.emise_le,
        OLD.echeance_le, OLD.libelle, OLD.ht_centimes, OLD.tva_centiemes, OLD.tva_centimes, OLD.emetteur_nom, OLD.emetteur_adresse,
        OLD.emetteur_siret, OLD.emetteur_tva, OLD.client_nom, OLD.client_adresse, OLD.cree_le)
    THEN
        RAISE EXCEPTION 'plt_facture_abonnement : une facture émise ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS plt_facture_garde_trg ON plt_facture_abonnement;
CREATE TRIGGER plt_facture_garde_trg BEFORE UPDATE OR DELETE ON plt_facture_abonnement
    FOR EACH ROW EXECUTE FUNCTION plt_facture_garde();
