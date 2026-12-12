-- 2987 — Socle 49 (paie), lot RH3b : règles d'acquisition paramétrées, heures du salarié (demande, validation),
-- régularisation de fin de période d'annualisation (`docs/socles/49_PAIE.md` §25 ; RHP-145 à 150, RHP-154 ; R-RH14, R-RH23).
-- Quantités d'heures en CENTIÈMES entiers (`duree_centi`), de compteur en MILLIÈMES entiers : jamais de flottant.
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable. RLS posée dans cette migration.
-- Les valeurs réglementaires (acquisition pendant une maladie, plafond, report, CET) sont des PARAMÈTRES sourcés, jamais du code [NV].

-- ───────────────────────── 1. Gestes du journal RH : union, indépendante de l'ordre des migrations ─────────────────────────
-- Plusieurs lots du socle 49 étendent la liste des gestes. Plutôt que de recopier la liste d'un lot concurrent, on lit celle
-- de la contrainte en place et on y ajoute les gestes demandés (idempotent ; aucune ligne de journal n'est jamais supprimée).
CREATE OR REPLACE FUNCTION public.ent_rh_journal_autoriser(p_gestes TEXT) RETURNS void AS $$
DECLARE
    def TEXT;
    liste TEXT;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO def
      FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_rh_journal'::regclass AND c.conname = 'ent_rh_journal_action_check';
    -- Gestes déjà permis (entre apostrophes dans la définition) ∪ gestes demandés (séparés par des virgules).
    SELECT string_agg(quote_literal(g), ', ' ORDER BY g) INTO liste FROM (
        SELECT (regexp_matches(COALESCE(def, ''), '''([a-z0-9_]+)''', 'g'))[1] AS g
        UNION
        SELECT btrim(x) FROM regexp_split_to_table(p_gestes, ',') AS x WHERE btrim(x) <> ''
    ) u;
    ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
    EXECUTE 'ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (' || liste || '))';
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

SELECT public.ent_rh_journal_autoriser('regle_acquisition_definie,acquisition_mensuelle,conge_decompte,conge_recredite,heure_demandee,heure_validee,heure_refusee,heure_annulee,heure_attestee,regularisation_proposee,regularisation_appliquee,regularisation_refusee');

-- ───────────────────────── 2. Règle d'acquisition paramétrée (RHP-150) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_regle_acquisition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    -- Acquis pour un mois entier de présence au contrat (millièmes de l'unité du compteur).
    quantite_mensuelle_milli BIGINT NOT NULL CHECK (quantite_mensuelle_milli BETWEEN 1 AND 100000000),
    -- Plafond du solde (NULL : aucun) ; au-delà, l'acquisition est rognée, jamais refusée.
    plafond_milli BIGINT CHECK (plafond_milli IS NULL OR plafond_milli BETWEEN 1 AND 1000000000),
    -- Les absences sont-elles assimilées à du travail effectif pour l'acquisition ? Paramètre [NV] du juriste (Q-RH5).
    assimile_absences BOOLEAN NOT NULL DEFAULT true,
    source_texte TEXT NOT NULL CHECK (char_length(btrim(source_texte)) BETWEEN 3 AND 300),
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_regle_acq_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_regle_acq_type_fk FOREIGN KEY (etablissement_id, type_id)
        REFERENCES public.ent_rh_compteur_type (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_regle_acq_dates_chk CHECK (au IS NULL OR au >= du)
);
DO $$ BEGIN
    ALTER TABLE public.ent_rh_regle_acquisition ADD CONSTRAINT ent_rh_regle_acq_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, type_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

-- Idempotence (R-RH14) : un mouvement d'acquisition par (salarié, type, mois) ; une prise par (type, absence).
-- La clé de fait d'une acquisition est dérivée de (salarié, type, mois) ; celle d'une prise est l'identifiant de l'absence.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_compteur_mvt_fait_uq
    ON public.ent_rh_compteur_mvt (etablissement_id, type_id, source_id)
    WHERE source_id IS NOT NULL AND origine IN ('acquisition', 'prise');

-- ───────────────────────── 3. Heures du salarié (RHP-145 à 147) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_heure (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    le DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('complementaire', 'supplementaire')),
    -- Centièmes d'heure : 1 h 30 = 150.
    duree_centi INTEGER NOT NULL CHECK (duree_centi BETWEEN 1 AND 2400),
    etat TEXT NOT NULL DEFAULT 'demandee' CHECK (etat IN ('demandee', 'validee', 'refusee', 'annulee')),
    -- Heure non constatée par ailleurs, attestée par le responsable (RHP-147).
    attestee BOOLEAN NOT NULL DEFAULT false,
    demande_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif_refus TEXT CHECK (motif_refus IS NULL OR char_length(btrim(motif_refus)) BETWEEN 3 AND 200),
    CONSTRAINT ent_rh_heure_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_heure_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_heure_decision_chk CHECK (
        (etat <> 'demandee' OR decide_par_user_id IS NULL) AND (etat NOT IN ('validee', 'refusee') OR decide_par_user_id IS NOT NULL)),
    CONSTRAINT ent_rh_heure_refus_chk CHECK ((etat = 'refusee') = (motif_refus IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_rh_heure_salarie_idx ON public.ent_rh_heure (etablissement_id, salarie_id, le);
-- Une même heure ne se demande pas deux fois (même salarié, jour, nature) tant qu'elle est vivante.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_heure_vivante_uq
    ON public.ent_rh_heure (etablissement_id, salarie_id, le, nature) WHERE etat IN ('demandee', 'validee');

-- Le contenu d'une demande ne se réécrit jamais ; seule la décision (demandee → validee/refusee/annulee) est permise,
-- une validée peut être annulée (elle sort de la paie), rien d'autre ne revient en arrière. Aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_heure_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_rh_heure : une heure ne se supprime pas (annulation motivée)';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.salarie_id <> OLD.salarie_id
       OR NEW.le <> OLD.le OR NEW.nature <> OLD.nature OR NEW.duree_centi <> OLD.duree_centi
       OR NEW.attestee <> OLD.attestee OR NEW.demande_par_user_id <> OLD.demande_par_user_id THEN
        RAISE EXCEPTION 'ent_rh_heure : le contenu d''une demande est immuable';
    END IF;
    IF NOT (OLD.etat = NEW.etat OR (OLD.etat = 'demandee' AND NEW.etat IN ('validee', 'refusee', 'annulee'))
            OR (OLD.etat = 'validee' AND NEW.etat = 'annulee')) THEN
        RAISE EXCEPTION 'ent_rh_heure : transition % -> % interdite', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_heure_garde ON public.ent_rh_heure;
CREATE TRIGGER ent_rh_heure_garde BEFORE UPDATE OR DELETE ON public.ent_rh_heure
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_heure_garde();

-- ───────────────────────── 4. Régularisation de fin de période d'annualisation (RHP-149) ─────────────────────────
-- Proposée par le calcul, jamais appliquée seule : la gestion l'applique ou la refuse, avec motif.
CREATE TABLE IF NOT EXISTS public.ent_rh_regularisation_periode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    regime_id UUID NOT NULL,
    heures_annuelles_milli BIGINT NOT NULL CHECK (heures_annuelles_milli BETWEEN 1000 AND 3000000),
    heures_faites_milli BIGINT NOT NULL CHECK (heures_faites_milli >= 0),
    -- Positif : heures dues par le salarié ; négatif : heures à rémunérer en plus. Egal à annuel − faites.
    ecart_milli BIGINT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'appliquee', 'refusee')),
    propose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 3 AND 200),
    CONSTRAINT ent_rh_regul_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_regul_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_regul_regime_fk FOREIGN KEY (etablissement_id, regime_id)
        REFERENCES public.ent_rh_regime_temps (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_regul_ecart_chk CHECK (ecart_milli = heures_annuelles_milli - heures_faites_milli),
    CONSTRAINT ent_rh_regul_decision_chk CHECK ((etat = 'proposee') = (decide_par_user_id IS NULL))
);
-- Une seule régularisation par période de régime.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_regul_regime_uq ON public.ent_rh_regularisation_periode (etablissement_id, regime_id);

CREATE OR REPLACE FUNCTION public.ent_trg_rh_regul_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_rh_regularisation_periode : une régularisation ne se supprime pas';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.salarie_id <> OLD.salarie_id
       OR NEW.regime_id <> OLD.regime_id OR NEW.heures_annuelles_milli <> OLD.heures_annuelles_milli
       OR NEW.heures_faites_milli <> OLD.heures_faites_milli OR NEW.ecart_milli <> OLD.ecart_milli THEN
        RAISE EXCEPTION 'ent_rh_regularisation_periode : la proposition est immuable';
    END IF;
    IF OLD.etat <> 'proposee' AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_rh_regularisation_periode : une décision prise ne se reprend pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_regul_garde ON public.ent_rh_regularisation_periode;
CREATE TRIGGER ent_rh_regul_garde BEFORE UPDATE OR DELETE ON public.ent_rh_regularisation_periode
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_regul_garde();

SELECT ent_rls_poser(ARRAY['ent_rh_regle_acquisition', 'ent_rh_heure', 'ent_rh_regularisation_periode']);
