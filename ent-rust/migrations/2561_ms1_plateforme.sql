-- Socle 28, lot MS1a — migration 2561 : tables de la plateforme (opérateurs, contrat de l'établissement, lien « même
-- organisme »). Réf. : docs/socles/28_MISE_EN_SERVICE.md §6.1, §13, §16 (2561).
--
-- Tables de PLATEFORME (« P ») : pas d'`etablissement_id` filtré par RLS d'établissement, jamais lues par un utilisateur
-- d'établissement. Elles ne portent aucune donnée de la vie scolaire : l'opérateur de la plateforme n'a aucune
-- visibilité sur les données d'un établissement (D-013) ; il connaît seulement son contrat et son identité.
--
-- * `plt_operateur` : qui, parmi les comptes, peut agir comme opérateur ou support de la plateforme (jamais un rôle
--   d'établissement). Un opérateur désactivé reste en base (traçabilité).
-- * `plt_etablissement_contrat` : un contrat par établissement (état, offre, dates, prix, sous-traitance art. 28,
--   version de la clause de réversibilité). Jamais supprimé.
-- * `plt_etablissement_organisme` : lien « même organisme » (OGEC, réseau) : aucune visibilité croisée, seulement le
--   rattachement pour des tableaux consolidés prévus ailleurs. Un établissement appartient à un seul organisme.
-- * Unicité de l'UAI : un UAI ne désigne qu'un seul établissement (index unique partiel posé seulement s'il n'y a pas
--   déjà de doublon, pour ne jamais faire échouer une base existante).
-- Aucune colonne JSON ni tableau (D-036). Migration additive et rejouable.

CREATE TABLE IF NOT EXISTS plt_operateur (
    -- Un opérateur est un compte réel (authentification forte du socle 1) ; il n'a aucun rôle d'établissement.
    user_id UUID PRIMARY KEY REFERENCES ent_user (id),
    role TEXT NOT NULL CHECK (role IN ('operateur', 'support', 'equipe')),
    confidentialite_signee_le TIMESTAMPTZ,
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Un compte actif a signé l'engagement de confidentialité (R-MSE : pas d'accès sans engagement).
    CONSTRAINT plt_operateur_confidentialite_chk CHECK (NOT actif OR confidentialite_signee_le IS NOT NULL)
);

CREATE TABLE IF NOT EXISTS plt_etablissement_contrat (
    etablissement_id UUID PRIMARY KEY REFERENCES ent_etablissement (id),
    etat TEXT NOT NULL CHECK (etat IN ('pilote', 'essai', 'actif', 'preavis', 'termine', 'suspendu')),
    offre_code TEXT CHECK (offre_code IS NULL OR offre_code ~ '^[a-z0-9_]{1,40}$'),
    debut_le DATE,
    fin_le DATE,
    preavis_le DATE,
    prix_centimes BIGINT CHECK (prix_centimes IS NULL OR prix_centimes >= 0),
    periodicite TEXT CHECK (periodicite IS NULL OR periodicite IN ('mensuelle', 'trimestrielle', 'annuelle')),
    -- Contrat de sous-traitance (RGPD art. 28) : sans lui, la porte « données réelles » reste fermée (27 RGP-184).
    sous_traitance_etat TEXT NOT NULL DEFAULT 'absent' CHECK (sous_traitance_etat IN ('absent', 'en_cours', 'signe')),
    sous_traitance_document_id UUID,
    reversibilite_clause_version INTEGER CHECK (reversibilite_clause_version IS NULL OR reversibilite_clause_version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT plt_contrat_dates_chk CHECK (fin_le IS NULL OR debut_le IS NULL OR fin_le >= debut_le),
    CONSTRAINT plt_contrat_signe_chk CHECK (sous_traitance_etat <> 'signe' OR sous_traitance_document_id IS NOT NULL
                                           OR etat = 'pilote'),
    -- Un contrat commercial (essai, actif, préavis) porte une offre.
    CONSTRAINT plt_contrat_offre_chk CHECK (etat IN ('pilote', 'termine', 'suspendu') OR offre_code IS NOT NULL)
);

CREATE OR REPLACE FUNCTION plt_contrat_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'plt_etablissement_contrat : un contrat ne se supprime jamais' USING ERRCODE = '23514';
    END IF;
    IF NEW.etablissement_id <> OLD.etablissement_id OR NEW.cree_le <> OLD.cree_le THEN
        RAISE EXCEPTION 'plt_etablissement_contrat : l''établissement et la date de création sont figés' USING ERRCODE = '23514';
    END IF;
    -- Un contrat terminé ne revient pas en arrière (une nouvelle relation = un nouvel établissement ou une décision tracée).
    IF OLD.etat = 'termine' AND NEW.etat <> 'termine' THEN
        RAISE EXCEPTION 'plt_etablissement_contrat : un contrat terminé ne se rouvre pas' USING ERRCODE = '23514';
    END IF;
    NEW.modifie_le := now();
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS plt_contrat_garde_trg ON plt_etablissement_contrat;
CREATE TRIGGER plt_contrat_garde_trg BEFORE UPDATE OR DELETE ON plt_etablissement_contrat
    FOR EACH ROW EXECUTE FUNCTION plt_contrat_garde();

CREATE TABLE IF NOT EXISTS plt_etablissement_organisme (
    organisme_id UUID NOT NULL,
    etablissement_id UUID NOT NULL UNIQUE REFERENCES ent_etablissement (id),
    lie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (organisme_id, etablissement_id)
);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM ent_etablissement_profil WHERE uai IS NOT NULL GROUP BY uai HAVING count(*) > 1
    ) THEN
        CREATE UNIQUE INDEX IF NOT EXISTS ent_etablissement_profil_uai_uq
            ON ent_etablissement_profil (uai) WHERE uai IS NOT NULL;
    ELSE
        RAISE WARNING 'ent_etablissement_profil : UAI en double, l''index unique n''est pas posé ; corriger les doublons puis le créer';
    END IF;
END $$;
