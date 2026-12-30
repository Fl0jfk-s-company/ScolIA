-- Socle 5, lot S8 : cycle de vie complet de l'année (STR-16, 17, 20, 95, 96). Additif et idempotent.

-- Réouverture temporaire d'une année clôturée (STR-20) : tant qu'elle court, `cloturee_le` est vide (les
-- écritures sont de nouveau admises) mais l'année reste affichée « clôturée » et ne peut pas être « ouverte ».
ALTER TABLE ent_annee_scolaire ADD COLUMN IF NOT EXISTS reouverte_jusqu_au TIMESTAMPTZ;

CREATE OR REPLACE FUNCTION ent_trg_annee_statut() RETURNS trigger
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.cloturee_le IS NOT NULL THEN
        NEW.statut := 'cloturee';
        NEW.courante := false;
    ELSIF NEW.courante THEN
        NEW.statut := 'courante';
    ELSIF NEW.reouverte_jusqu_au IS NOT NULL THEN
        NEW.statut := 'cloturee';
    ELSE
        NEW.statut := 'preparation';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql;

-- La garde « une année clôturée ne se rouvre pas » reste entière, sauf pour les deux commandes qui posent
-- le drapeau transactionnel `ent.reouverture` (réouverture bornée et annulation d'ouverture).
CREATE OR REPLACE FUNCTION ent_trg_annee_garde() RETURNS trigger
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF OLD.cloturee_le IS NOT NULL AND NEW.cloturee_le IS NULL
       AND coalesce(current_setting('ent.reouverture', true), '') <> 'on' THEN
        RAISE EXCEPTION 'annee_cloturee_non_rouvrable' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql;

-- Ouvertures d'année : programmées (STR-16/17) et exécutées (ce qu'il faut pour les annuler, STR-95).
CREATE TABLE IF NOT EXISTS ent_annee_ouverture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES ent_annee_scolaire (id),
    annee_precedente_id UUID REFERENCES ent_annee_scolaire (id),
    etat TEXT NOT NULL CHECK (etat IN ('programmee', 'executee', 'annulee', 'echec')),
    prevue_le TIMESTAMPTZ,
    motif_echec TEXT,
    demandee_par UUID NOT NULL,
    demandee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    executee_le TIMESTAMPTZ,
    annulee_le TIMESTAMPTZ,
    CONSTRAINT ent_annee_ouverture_prevue_chk CHECK (etat <> 'programmee' OR prevue_le IS NOT NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_annee_ouverture_programmee_uq
    ON ent_annee_ouverture (etablissement_id) WHERE etat = 'programmee';

-- État des fiches élèves juste avant l'ouverture, pour que l'annulation le restitue exactement.
CREATE TABLE IF NOT EXISTS ent_annee_ouverture_eleve (
    ouverture_id UUID NOT NULL REFERENCES ent_annee_ouverture (id) ON DELETE CASCADE,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    classe TEXT,
    classe_id UUID,
    regime TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (ouverture_id, eleve_id)
);

-- Journal des réouvertures temporaires (STR-20). La date de clôture d'origine est rendue à la fermeture.
CREATE TABLE IF NOT EXISTS ent_annee_reouverture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES ent_annee_scolaire (id),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 500),
    cloturee_le_initiale TIMESTAMPTZ NOT NULL,
    ouverte_par UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    jusqu_au TIMESTAMPTZ NOT NULL,
    refermee_le TIMESTAMPTZ,
    refermee_par UUID
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_annee_reouverture_active_uq
    ON ent_annee_reouverture (etablissement_id, annee_id) WHERE refermee_le IS NULL;

-- Informations de rentrée publiées aux familles avant l'ouverture (STR-96), une par niveau (NULL = tous).
CREATE TABLE IF NOT EXISTS ent_rentree_information (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES ent_annee_scolaire (id),
    niveau_id UUID REFERENCES ent_niveau (id),
    date_rentree DATE NOT NULL,
    heure TIME,
    message TEXT CHECK (message IS NULL OR length(message) <= 1000),
    publiee_par UUID NOT NULL,
    publiee_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_rentree_information_uq ON ent_rentree_information
    (etablissement_id, annee_id, coalesce(niveau_id, '00000000-0000-0000-0000-000000000000'::uuid));

SELECT public.ent_rls_poser(ARRAY['ent_annee_ouverture', 'ent_annee_ouverture_eleve',
    'ent_annee_reouverture', 'ent_rentree_information']);
