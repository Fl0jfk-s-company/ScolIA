-- Socle 6, lot P8 (PRS-51, PRS-127 à PRS-132 ; R-P11, R-P17) : préparation de l'année suivante. Additif.
-- Rien ici ne donne de droit : les services de l'année suivante restent « prévus » jusqu'à leur ouverture.

-- ── Vœux de service ─────────────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS ent_voeu_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    ouverte_du DATE NOT NULL,
    ouverte_au DATE NOT NULL,
    consigne TEXT CHECK (consigne IS NULL OR char_length(consigne) BETWEEN 1 AND 1000),
    cree_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_voeu_campagne_annee_uq UNIQUE (etablissement_id, annee_id),
    CONSTRAINT ent_voeu_campagne_dates_chk CHECK (ouverte_au >= ouverte_du AND ouverte_au - ouverte_du <= 200),
    CONSTRAINT ent_voeu_campagne_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_agent_voeu_service (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    agent_id UUID NOT NULL,
    niveau_ids UUID[] NOT NULL DEFAULT '{}' CHECK (cardinality(niveau_ids) <= 30),
    matiere_ids UUID[] NOT NULL DEFAULT '{}' CHECK (cardinality(matiere_ids) <= 30),
    options TEXT CHECK (options IS NULL OR char_length(options) BETWEEN 1 AND 500),
    heures_sup_acceptees NUMERIC(4, 2) CHECK (heures_sup_acceptees IS NULL OR heures_sup_acceptees BETWEEN 0 AND 20),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) BETWEEN 1 AND 500),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agent_voeu_service_uq UNIQUE (etablissement_id, annee_id, agent_id),
    CONSTRAINT ent_agent_voeu_service_campagne_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES ent_voeu_campagne (etablissement_id, annee_id) ON DELETE CASCADE,
    CONSTRAINT ent_agent_voeu_service_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_agent_voeu_service_agent_idx ON ent_agent_voeu_service (etablissement_id, agent_id);

-- ── Scénarios et propositions de répartition ────────────────────────────────────────────────────────────────────────
-- Un scénario de la direction n'a pas de discipline ; une proposition de coordinateur en a une.
CREATE TABLE IF NOT EXISTS ent_repartition_scenario (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 80),
    note TEXT CHECK (note IS NULL OR char_length(note) BETWEEN 1 AND 1000),
    discipline_code TEXT CHECK (discipline_code IS NULL OR discipline_code ~ '^[a-z][a-z0-9_]{1,59}$'),
    propose_par_agent_id UUID,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'propose', 'retenu', 'ecarte')),
    motif_arbitrage TEXT CHECK (motif_arbitrage IS NULL OR char_length(motif_arbitrage) BETWEEN 1 AND 500),
    arbitre_le TIMESTAMPTZ,
    arbitre_par_user_id UUID REFERENCES ent_user (id),
    cree_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repartition_scenario_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repartition_scenario_auteur_chk CHECK ((discipline_code IS NULL) = (propose_par_agent_id IS NULL)),
    CONSTRAINT ent_repartition_scenario_arbitre_chk CHECK ((arbitre_le IS NULL) = (arbitre_par_user_id IS NULL)),
    CONSTRAINT ent_repartition_scenario_retenu_chk CHECK (etat <> 'retenu' OR arbitre_le IS NOT NULL),
    CONSTRAINT ent_repartition_scenario_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_repartition_scenario_agent_fk FOREIGN KEY (etablissement_id, propose_par_agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_repartition_scenario_annee_idx ON ent_repartition_scenario (etablissement_id, annee_id);
-- Un seul scénario retenu par année, une seule proposition retenue par discipline.
CREATE UNIQUE INDEX IF NOT EXISTS ent_repartition_scenario_retenu_uq
    ON ent_repartition_scenario (etablissement_id, annee_id, coalesce(discipline_code, '')) WHERE etat = 'retenu';

CREATE TABLE IF NOT EXISTS ent_repartition_scenario_ligne (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    scenario_id UUID NOT NULL,
    service_id UUID NOT NULL,
    -- NULL : le scénario laisse ce service sans titulaire, volontairement.
    agent_id UUID,
    heures_hebdo NUMERIC(4, 2) CHECK (heures_hebdo IS NULL OR heures_hebdo BETWEEN 0 AND 40),
    PRIMARY KEY (scenario_id, service_id),
    CONSTRAINT ent_repartition_scenario_ligne_scenario_fk FOREIGN KEY (etablissement_id, scenario_id)
        REFERENCES ent_repartition_scenario (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_repartition_scenario_ligne_service_fk FOREIGN KEY (service_id, etablissement_id)
        REFERENCES ent_service_enseignement (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_repartition_scenario_ligne_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE RESTRICT
);

-- ── Publication prévisionnelle (R-P17) ──────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS ent_annee_repartition_publication (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    publiee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    publiee_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    PRIMARY KEY (etablissement_id, annee_id),
    CONSTRAINT ent_annee_repartition_publication_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id) ON DELETE CASCADE
);
-- Ce qui a été annoncé à chacun : sert à montrer ce qui a changé depuis. Aucun élève.
CREATE TABLE IF NOT EXISTS ent_annee_repartition_annonce (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    agent_id UUID NOT NULL,
    service_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(libelle) <= 300),
    heures_hebdo NUMERIC(4, 2),
    PRIMARY KEY (etablissement_id, annee_id, agent_id, service_id),
    CONSTRAINT ent_annee_repartition_annonce_pub_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES ent_annee_repartition_publication (etablissement_id, annee_id) ON DELETE CASCADE,
    CONSTRAINT ent_annee_repartition_annonce_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE CASCADE
);

-- ── Service dû : obligation et composantes. Ni grade, ni échelon, ni montant. ───────────────────────────────────────
CREATE TABLE IF NOT EXISTS ent_agent_service_du (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    obligation_hebdo NUMERIC(4, 2) NOT NULL CHECK (obligation_hebdo BETWEEN 0 AND 60),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    CONSTRAINT ent_agent_service_du_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agent_service_du_uq UNIQUE (etablissement_id, agent_id, annee_id),
    CONSTRAINT ent_agent_service_du_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_agent_service_du_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS ent_agent_service_du_composante (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    service_du_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('decharge', 'ponderation', 'reduction', 'complement_ailleurs', 'autre')),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    heures NUMERIC(4, 2) NOT NULL CHECK (heures > 0 AND heures <= 40),
    CONSTRAINT ent_agent_service_du_composante_fk FOREIGN KEY (etablissement_id, service_du_id)
        REFERENCES ent_agent_service_du (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_agent_service_du_composante_idx ON ent_agent_service_du_composante (etablissement_id, service_du_id);

-- ── État de service : version figée, signée par le module Documents ─────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS ent_etat_service (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    contenu JSONB NOT NULL CHECK (jsonb_typeof(contenu) = 'object'),
    document_id UUID,
    circuit_id UUID,
    -- Une réserve accompagne la signature, elle ne l'empêche pas.
    reserves TEXT CHECK (reserves IS NULL OR char_length(reserves) BETWEEN 1 AND 1000),
    reserves_le TIMESTAMPTZ,
    prepare_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_etat_service_version_uq UNIQUE (etablissement_id, agent_id, annee_id, version),
    CONSTRAINT ent_etat_service_reserves_chk CHECK ((reserves IS NULL) = (reserves_le IS NULL)),
    CONSTRAINT ent_etat_service_circuit_chk CHECK ((document_id IS NULL) = (circuit_id IS NULL)),
    CONSTRAINT ent_etat_service_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_etat_service_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT
);

-- Figé : seuls le rattachement du document (une fois) et les réserves (une fois) s'ajoutent.
CREATE OR REPLACE FUNCTION ent_etat_service_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_etat_service : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.agent_id, NEW.annee_id, NEW.version, NEW.contenu,
        NEW.prepare_par_user_id, NEW.prepare_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.agent_id, OLD.annee_id, OLD.version, OLD.contenu,
        OLD.prepare_par_user_id, OLD.prepare_le)
       OR (OLD.document_id IS NOT NULL AND (NEW.document_id, NEW.circuit_id) IS DISTINCT FROM (OLD.document_id, OLD.circuit_id))
       OR (OLD.reserves IS NOT NULL AND (NEW.reserves, NEW.reserves_le) IS DISTINCT FROM (OLD.reserves, OLD.reserves_le)) THEN
        RAISE EXCEPTION 'ent_etat_service : version figée' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_etat_service_garde_trg ON ent_etat_service;
CREATE TRIGGER ent_etat_service_garde_trg BEFORE UPDATE OR DELETE ON ent_etat_service
    FOR EACH ROW EXECUTE FUNCTION ent_etat_service_garde();

-- ── Rémunération indicative d'une mission (R-P11) : nature et volume, jamais de montant ─────────────────────────────
-- Dans la brique paie (`ent_rh_*`) : aucune table du personnel ne porte de colonne de rémunération (RHP-255).
CREATE TABLE IF NOT EXISTS ent_rh_mission_remuneration (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mission_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('aucune', 'imp', 'part_modulable_pp', 'pacte', 'hse', 'ogec', 'autre')),
    volume NUMERIC(6, 2) CHECK (volume IS NULL OR volume BETWEEN 0 AND 1000),
    unite TEXT CHECK (unite IS NULL OR unite IN ('heures', 'taux', 'forfait')),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    PRIMARY KEY (etablissement_id, mission_id),
    CONSTRAINT ent_rh_mission_remuneration_forme_chk CHECK (
        (volume IS NULL) = (unite IS NULL) AND (volume IS NULL OR nature <> 'aucune')),
    CONSTRAINT ent_rh_mission_remuneration_mission_fk FOREIGN KEY (etablissement_id, mission_id)
        REFERENCES ent_mission (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_voeu_campagne', 'ent_agent_voeu_service', 'ent_repartition_scenario',
    'ent_repartition_scenario_ligne', 'ent_annee_repartition_publication', 'ent_annee_repartition_annonce',
    'ent_agent_service_du', 'ent_agent_service_du_composante', 'ent_etat_service',
    'ent_rh_mission_remuneration']);
