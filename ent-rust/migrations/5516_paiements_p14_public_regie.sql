-- 5516 — Socle 25 (paiements), lot P14 « organismes publics et régie » (`25_PAIEMENTS.md` PAY-222, PAY-233 à PAY-235, R-P31, R-P33 ;
-- décret 2020-542, C. éducation R. 421-68 et R. 421-69). Établissement public (EPLE) seulement : le code refuse hors régime public.
--  * `ent_pay_regie_nomination` : le régisseur nommé, l'agrément de l'agent comptable, le plafond d'encaisse. L'ordonnateur n'est
--    jamais régisseur (contrôlé par le code) ; l'agent comptable qui agrée n'est jamais le régisseur (contrôlé ici).
--  * `ent_pay_regie_versement` : versements de la régie au comptable (ajout seul).
--  * `ent_pay_transmission_comptable` : impayé transmis à l'agent comptable sur autorisation de l'ordonnateur (R-P33).
--  * `ent_pay_organisme_attente` : somme attendue d'un organisme payeur et délai de mandatement (R-P31).
-- Aucun IBAN. Rien ne se supprime.

CREATE TABLE IF NOT EXISTS public.ent_pay_regie_nomination (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    regisseur_id UUID NOT NULL REFERENCES public.ent_user (id),
    agrement_par UUID NOT NULL REFERENCES public.ent_user (id),
    agrement_le DATE NOT NULL,
    plafond_encaisse_centimes BIGINT NOT NULL CHECK (plafond_encaisse_centimes BETWEEN 1 AND 100000000),
    debut DATE NOT NULL,
    fin DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_regie_agrement_chk CHECK (agrement_par <> regisseur_id),
    CONSTRAINT ent_pay_regie_fin_chk CHECK (fin IS NULL OR fin >= debut)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_regie_active_uq ON public.ent_pay_regie_nomination (etablissement_id) WHERE fin IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_pay_regie_versement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    nomination_id UUID NOT NULL REFERENCES public.ent_pay_regie_nomination (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    verse_le DATE NOT NULL,
    bordereau TEXT NOT NULL CHECK (length(btrim(bordereau)) BETWEEN 1 AND 60),
    par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_regie_versement_numero_uq UNIQUE (etablissement_id, numero)
);

CREATE TABLE IF NOT EXISTS public.ent_pay_transmission_comptable (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    nb_pieces INTEGER NOT NULL CHECK (nb_pieces >= 0),
    statut TEXT NOT NULL DEFAULT 'proposee' CHECK (statut IN ('proposee', 'autorisee', 'non_valeur_proposee')),
    propose_par UUID NOT NULL REFERENCES public.ent_user (id),
    proposee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decision_par UUID REFERENCES public.ent_user (id),
    decision_le TIMESTAMPTZ,
    decision_motif TEXT CHECK (decision_motif IS NULL OR length(btrim(decision_motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_pay_transmission_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_transmission_decision_chk CHECK (
        (statut = 'proposee' AND decision_par IS NULL AND decision_le IS NULL AND decision_motif IS NULL)
        OR (statut <> 'proposee' AND decision_par IS NOT NULL AND decision_le IS NOT NULL AND decision_motif IS NOT NULL))
);
-- Une seule transmission en attente de décision par foyer.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_transmission_attente_uq
    ON public.ent_pay_transmission_comptable (etablissement_id, foyer_id) WHERE statut = 'proposee';

CREATE TABLE IF NOT EXISTS public.ent_pay_organisme_attente (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    organisme TEXT NOT NULL CHECK (length(btrim(organisme)) BETWEEN 1 AND 120),
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    mandatement_attendu_le DATE NOT NULL,
    recu_le DATE,
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_organisme_numero_uq UNIQUE (etablissement_id, numero)
);

CREATE OR REPLACE FUNCTION public.ent_pay_p14_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : suppression interdite', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_pay_regie_versement' THEN
        RAISE EXCEPTION 'ent_pay_regie_versement : ajout seul' USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_pay_transmission_comptable' AND OLD.statut <> 'proposee' THEN
        RAISE EXCEPTION 'ent_pay_transmission_comptable : une décision prise ne change plus' USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_pay_regie_nomination' AND (OLD.fin IS NOT NULL OR NEW.regisseur_id <> OLD.regisseur_id
        OR NEW.agrement_par <> OLD.agrement_par OR NEW.debut <> OLD.debut) THEN
        RAISE EXCEPTION 'ent_pay_regie_nomination : seule la fin de nomination se pose' USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_pay_organisme_attente' AND (OLD.recu_le IS NOT NULL OR NEW.montant_centimes <> OLD.montant_centimes
        OR NEW.organisme <> OLD.organisme) THEN
        RAISE EXCEPTION 'ent_pay_organisme_attente : seule la réception se pose, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;

DROP TRIGGER IF EXISTS ent_pay_regie_nomination_garde_trg ON public.ent_pay_regie_nomination;
CREATE TRIGGER ent_pay_regie_nomination_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_regie_nomination
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_p14_garde();
DROP TRIGGER IF EXISTS ent_pay_regie_versement_garde_trg ON public.ent_pay_regie_versement;
CREATE TRIGGER ent_pay_regie_versement_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_regie_versement
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_p14_garde();
DROP TRIGGER IF EXISTS ent_pay_transmission_garde_trg ON public.ent_pay_transmission_comptable;
CREATE TRIGGER ent_pay_transmission_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_transmission_comptable
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_p14_garde();
DROP TRIGGER IF EXISTS ent_pay_organisme_garde_trg ON public.ent_pay_organisme_attente;
CREATE TRIGGER ent_pay_organisme_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_organisme_attente
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_p14_garde();

SELECT public.ent_rls_poser(ARRAY['ent_pay_regie_nomination', 'ent_pay_regie_versement', 'ent_pay_transmission_comptable', 'ent_pay_organisme_attente']);
