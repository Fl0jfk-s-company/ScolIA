-- 731 — Socle 42, lot V10a : programmation annuelle des sorties et voyages (conception 42 §4, VOY-103, V10).
-- Une programmation est un PROJET de l'année (titre, forme, destination, budget prévisionnel global, effectif prévu) soumis à la
-- validation de la direction (privé) ou au vote du conseil d'administration (public : date et référence de la délibération).
-- Elle ne contient aucune donnée d'élève. Une programmation validée se relie à la sortie réelle qui la réalise.
-- Additive ; deux tables : le projet (modifié par versions) et son historique en ajout seul. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_programmation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 1 AND 200),
    forme TEXT NOT NULL CHECK (forme IN ('sans_nuitee', 'voyage')),
    destination TEXT NOT NULL CHECK (destination IN ('proximite', 'france', 'frontalier', 'etranger')),
    public_vise TEXT CHECK (public_vise IS NULL OR length(btrim(public_vise)) BETWEEN 1 AND 500),
    objectifs TEXT CHECK (objectifs IS NULL OR length(btrim(objectifs)) BETWEEN 1 AND 2000),
    effectif_prevu INTEGER CHECK (effectif_prevu IS NULL OR effectif_prevu BETWEEN 1 AND 2000),
    budget_previsionnel_centimes BIGINT NOT NULL DEFAULT 0
        CHECK (budget_previsionnel_centimes BETWEEN 0 AND 100000000000),
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'validee', 'refusee', 'retiree', 'realisee')),
    propose_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    -- Décision (validation, refus) : date et référence de la délibération du conseil d'administration dans le public.
    decide_par_user_id UUID,
    decide_le TIMESTAMPTZ,
    deliberation_le DATE,
    reference_decision TEXT CHECK (reference_decision IS NULL OR length(btrim(reference_decision)) BETWEEN 1 AND 60),
    decision_motif TEXT CHECK (decision_motif IS NULL OR length(btrim(decision_motif)) BETWEEN 1 AND 1000),
    -- La sortie qui réalise le projet (état « realisee »).
    sortie_id UUID,
    CONSTRAINT ent_sortie_programmation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_programmation_sortie_uq UNIQUE (etablissement_id, sortie_id),
    CONSTRAINT ent_sortie_programmation_decision_chk CHECK (
        (etat IN ('validee', 'refusee', 'realisee') AND decide_par_user_id IS NOT NULL AND decide_le IS NOT NULL)
        OR etat IN ('proposee', 'retiree')),
    CONSTRAINT ent_sortie_programmation_refus_chk CHECK (etat <> 'refusee' OR decision_motif IS NOT NULL),
    CONSTRAINT ent_sortie_programmation_realisee_chk CHECK ((etat = 'realisee') = (sortie_id IS NOT NULL)),
    CONSTRAINT ent_sortie_programmation_annee_fk FOREIGN KEY (etablissement_id, annee_id) REFERENCES ent_annee_scolaire (etablissement_id, id),
    CONSTRAINT ent_sortie_programmation_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_programmation_annee_idx
    ON ent_sortie_programmation (etablissement_id, annee_id, etat);

CREATE TABLE IF NOT EXISTS ent_sortie_programmation_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    programmation_id UUID NOT NULL,
    a TIMESTAMPTZ NOT NULL DEFAULT now(),
    acteur_user_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('proposee', 'modifiee', 'validee', 'refusee', 'retiree', 'realisee')),
    etat_avant TEXT,
    etat_apres TEXT NOT NULL,
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 1000),
    CONSTRAINT ent_sortie_programmation_fait_fk FOREIGN KEY (etablissement_id, programmation_id)
        REFERENCES ent_sortie_programmation (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_programmation_fait_idx
    ON ent_sortie_programmation_fait (etablissement_id, programmation_id, a);

DROP TRIGGER IF EXISTS ent_sortie_programmation_fait_immuable ON ent_sortie_programmation_fait;
CREATE TRIGGER ent_sortie_programmation_fait_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_programmation_fait
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_programmation', 'ent_sortie_programmation_fait']);
