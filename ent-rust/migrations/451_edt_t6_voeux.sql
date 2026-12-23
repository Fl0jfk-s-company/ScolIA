-- 451 — Socle 10 (emploi du temps), lot T6 : campagnes de vœux et vœux des professeurs (docs/socles/10_EMPLOI_DU_TEMPS.md
-- §12.1 à §12.3, §12.5, §21.2, EDT-140 à EDT-146, EDT-197).
--
-- * `ent_edt_voeu_campagne` : une campagne par année en préparation (dates, consignes, plafond de vœux, défaut 5). États :
--   `brouillon` → `ouverte` → `close` (vœux figés pour la génération, EDT-146). Au plus UNE campagne non close par année.
-- * `ent_edt_voeu` : indisponibilités, préférences, créneaux de disponibilité pour le remplacement de courte durée (RCD, R-05).
--   Le motif d'une indisponibilité est un CODE parmi cinq (`service_partage`, `temps_partiel`, `decharge`, `formation`,
--   `autre`) : jamais de motif de santé ou de vie privée, ni demandé ni stocké (R-E29) ; `temps_partiel` ne distingue jamais un
--   temps partiel thérapeutique, `decharge` ne dit jamais « syndicale ». Le commentaire libre (300 caractères) n'est lu que par
--   la direction et le secrétariat (et par son auteur). Un professeur ne lit JAMAIS les vœux d'un collègue (service).
--   Une indisponibilité à motif statutaire est dure d'emblée (R-E28) et ne consomme pas le budget de vœux ; avec le motif
--   `autre`, c'est un vœu fort, arbitré par la direction (EDT-144).
--   `satisfaction` et `raison_code` sont posés après publication par la génération (§12.3) : la raison est un code de
--   structure, jamais le nom d'un collègue ni sa contrainte (R-E31).
-- * `ent_edt_voeu_journal` : faits de la campagne et des arbitrages, en AJOUT SEUL ; sans le texte des commentaires.
-- La nature `aucun` est la RÉPONSE « rien à demander » : elle compte comme réponse (pas de relance) et ne consomme pas le budget.
-- Un vœu retiré reste en base (`retire_le`). Aucun JSON ni tableau (D-036). Additive, rejouable (E8). RLS en 456.

CREATE TABLE IF NOT EXISTS ent_edt_voeu_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    consignes TEXT NOT NULL DEFAULT '' CHECK (char_length(consignes) <= 600),
    plafond SMALLINT NOT NULL DEFAULT 5 CHECK (plafond BETWEEN 1 AND 20),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'ouverte', 'close')),
    -- Date limite (jour de l'établissement) ; la relance automatique part avant.
    limite_le DATE,
    ouverte_le TIMESTAMPTZ,
    ouverte_par UUID,
    close_le TIMESTAMPTZ,
    close_par UUID,
    derniere_relance_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_vc_ouverte_chk CHECK (etat = 'brouillon' OR (ouverte_le IS NOT NULL AND ouverte_par IS NOT NULL)),
    CONSTRAINT ent_edt_vc_close_chk CHECK ((etat = 'close') = (close_le IS NOT NULL AND close_par IS NOT NULL))
);

CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_vc_unique_en_cours_uq ON ent_edt_voeu_campagne (etablissement_id, annee_id)
    WHERE etat IN ('brouillon', 'ouverte');
CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_vc_etab_id_uq ON ent_edt_voeu_campagne (id, etablissement_id);

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_edt_vc_annee_fk') THEN
        ALTER TABLE ent_edt_voeu_campagne ADD CONSTRAINT ent_edt_vc_annee_fk
            FOREIGN KEY (annee_id, etablissement_id) REFERENCES ent_annee_scolaire (id, etablissement_id);
    END IF;
END
$$;

CREATE TABLE IF NOT EXISTS ent_edt_voeu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    agent_user_id UUID NOT NULL REFERENCES ent_user (id),
    nature TEXT NOT NULL CHECK (nature IN (
        'indisponibilite', 'demi_journee_libre', 'pas_premiere_heure', 'pas_derniere_heure', 'regrouper_jours',
        'trous_max', 'pause', 'salle_preferee', 'rcd_disponibilite', 'aucun', 'autre')),
    jour_semaine SMALLINT CHECK (jour_semaine IS NULL OR jour_semaine BETWEEN 1 AND 7),
    creneau_code TEXT CHECK (creneau_code IS NULL OR char_length(btrim(creneau_code)) BETWEEN 1 AND 20),
    creneau_fin_code TEXT CHECK (creneau_fin_code IS NULL OR char_length(btrim(creneau_fin_code)) BETWEEN 1 AND 20),
    demi_journee TEXT CHECK (demi_journee IS NULL OR demi_journee IN ('matin', 'apres_midi')),
    -- Nombre de jours (regrouper), de trous (plafond) ou minutes (pause), selon la nature.
    valeur SMALLINT CHECK (valeur IS NULL OR valeur BETWEEN 0 AND 1440),
    salle_id UUID REFERENCES ent_salle (id),
    priorite SMALLINT NOT NULL DEFAULT 3 CHECK (priorite BETWEEN 1 AND 5),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN
        ('service_partage', 'temps_partiel', 'decharge', 'formation', 'autre')),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) <= 300),
    -- Vœu dur d'emblée (indisponibilité statutaire) : ne consomme pas le budget de vœux (R-E28).
    statutaire BOOLEAN NOT NULL DEFAULT false,
    arbitrage TEXT NOT NULL DEFAULT 'en_attente' CHECK (arbitrage IN ('en_attente', 'accepte_dur', 'souple', 'refuse')),
    arbitre_par UUID,
    arbitre_le TIMESTAMPTZ,
    reponse TEXT CHECK (reponse IS NULL OR char_length(reponse) <= 300),
    satisfaction TEXT CHECK (satisfaction IS NULL OR satisfaction IN ('oui', 'partiel', 'non')),
    raison_code TEXT CHECK (raison_code IS NULL OR raison_code IN
        ('alignement', 'grille', 'salle', 'plage_interdite', 'contrainte_autre_service', 'volume_horaire', 'autre')),
    -- Vœu d'une campagne précédente dont celui-ci est la reconduction (EDT-197) : un vœu ne se reconduit qu'une fois.
    reconduit_de_voeu_id UUID,
    retire_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_voeu_motif_chk CHECK (
        (nature = 'indisponibilite') = (motif_code IS NOT NULL)),
    CONSTRAINT ent_edt_voeu_statutaire_chk CHECK (
        NOT statutaire OR (nature = 'indisponibilite' AND motif_code IS NOT NULL AND motif_code <> 'autre')),
    CONSTRAINT ent_edt_voeu_arbitre_chk CHECK ((arbitre_par IS NULL) = (arbitre_le IS NULL) OR arbitrage = 'accepte_dur'),
    CONSTRAINT ent_edt_voeu_forme_chk CHECK (CASE nature
        WHEN 'indisponibilite' THEN jour_semaine IS NOT NULL OR demi_journee IS NOT NULL
        WHEN 'demi_journee_libre' THEN jour_semaine IS NOT NULL AND demi_journee IS NOT NULL
        WHEN 'pas_premiere_heure' THEN jour_semaine IS NOT NULL
        WHEN 'pas_derniere_heure' THEN jour_semaine IS NOT NULL
        WHEN 'regrouper_jours' THEN valeur IS NOT NULL AND valeur BETWEEN 1 AND 7
        WHEN 'trous_max' THEN valeur IS NOT NULL
        WHEN 'pause' THEN valeur IS NOT NULL AND valeur > 0
        WHEN 'salle_preferee' THEN salle_id IS NOT NULL
        WHEN 'rcd_disponibilite' THEN jour_semaine IS NOT NULL AND creneau_code IS NOT NULL
        ELSE true END)
);

CREATE INDEX IF NOT EXISTS ent_edt_voeu_campagne_idx ON ent_edt_voeu (etablissement_id, campagne_id, agent_user_id)
    WHERE retire_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_voeu_reconduction_uq
    ON ent_edt_voeu (etablissement_id, campagne_id, reconduit_de_voeu_id)
    WHERE reconduit_de_voeu_id IS NOT NULL AND retire_le IS NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_edt_voeu_campagne_fk') THEN
        ALTER TABLE ent_edt_voeu ADD CONSTRAINT ent_edt_voeu_campagne_fk
            FOREIGN KEY (campagne_id, etablissement_id) REFERENCES ent_edt_voeu_campagne (id, etablissement_id);
    END IF;
END
$$;

CREATE TABLE IF NOT EXISTS ent_edt_voeu_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    voeu_id UUID,
    agent_user_id UUID,
    evenement TEXT NOT NULL CHECK (evenement IN (
        'campagne_creee', 'campagne_ouverte', 'relance', 'campagne_close', 'voeu_pose', 'voeu_modifie', 'voeu_retire',
        'arbitrage', 'reconduit')),
    -- Valeur d'arbitrage ou de nature, jamais le texte d'un commentaire.
    code TEXT CHECK (code IS NULL OR char_length(code) <= 40),
    par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_edt_voeu_journal_idx ON ent_edt_voeu_journal (etablissement_id, campagne_id, le);

CREATE OR REPLACE FUNCTION ent_edt_voeu_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'ent_edt_voeu_journal est en ajout seul (% interdit)', TG_OP USING ERRCODE = '23514';
END
$$;

DROP TRIGGER IF EXISTS ent_edt_voeu_journal_ajout_seul_tg ON ent_edt_voeu_journal;
CREATE TRIGGER ent_edt_voeu_journal_ajout_seul_tg BEFORE UPDATE OR DELETE ON ent_edt_voeu_journal
    FOR EACH ROW EXECUTE FUNCTION ent_edt_voeu_journal_ajout_seul();

-- Une campagne close ne reçoit plus de vœu ni de modification : vœux figés pour la génération (EDT-146), sauf `satisfaction`
-- et `raison_code` (posées après publication, §12.3).
CREATE OR REPLACE FUNCTION ent_edt_voeu_fige_apres_cloture() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_etat TEXT;
BEGIN
    SELECT etat INTO v_etat FROM ent_edt_voeu_campagne WHERE id = NEW.campagne_id AND etablissement_id = NEW.etablissement_id;
    IF v_etat = 'close' THEN
        IF TG_OP = 'INSERT' THEN
            RAISE EXCEPTION 'campagne de vœux close : aucun vœu ne s''ajoute' USING ERRCODE = '23514';
        END IF;
        IF (NEW.nature, NEW.jour_semaine, NEW.creneau_code, NEW.creneau_fin_code, NEW.demi_journee, NEW.valeur, NEW.salle_id,
            NEW.priorite, NEW.motif_code, NEW.commentaire, NEW.statutaire, NEW.arbitrage, NEW.retire_le)
           IS DISTINCT FROM
           (OLD.nature, OLD.jour_semaine, OLD.creneau_code, OLD.creneau_fin_code, OLD.demi_journee, OLD.valeur, OLD.salle_id,
            OLD.priorite, OLD.motif_code, OLD.commentaire, OLD.statutaire, OLD.arbitrage, OLD.retire_le) THEN
            RAISE EXCEPTION 'campagne de vœux close : les vœux sont figés' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_edt_voeu_fige_apres_cloture_tg ON ent_edt_voeu;
CREATE TRIGGER ent_edt_voeu_fige_apres_cloture_tg BEFORE INSERT OR UPDATE ON ent_edt_voeu
    FOR EACH ROW EXECUTE FUNCTION ent_edt_voeu_fige_apres_cloture();
