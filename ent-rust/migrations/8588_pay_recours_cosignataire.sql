-- Socle 25, lot P13, seconde partie (PAY-212, 24 R-F29, CF-73 et CF-98) : recours contre un co-signataire solidaire, et décès
-- constaté d'un co-signataire. Rien n'est envoyé par le logiciel : la direction décide, une personne constate l'envoi de
-- l'avis. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_pay_cosignataire_deces (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    personne_id UUID NOT NULL,
    date_deces DATE NOT NULL,
    constate_par UUID NOT NULL REFERENCES public.ent_user (id),
    constate_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, personne_id)
);

CREATE TABLE IF NOT EXISTS public.ent_pay_recours (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    eleve_id UUID NOT NULL,
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    personne_id UUID NOT NULL,
    dossier_id UUID NOT NULL REFERENCES public.ent_pay_dossier (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    periode_du DATE NOT NULL,
    periode_au DATE NOT NULL,
    statut TEXT NOT NULL DEFAULT 'propose' CHECK (statut IN ('propose', 'decide', 'refuse', 'avise', 'annule')),
    propose_par UUID NOT NULL REFERENCES public.ent_user (id),
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(btrim(motif_decision)) BETWEEN 1 AND 300),
    avis_mode TEXT CHECK (avis_mode IS NULL OR avis_mode IN ('lrar', 'simple', 'remise_en_main')),
    avis_reference TEXT CHECK (avis_reference IS NULL OR length(btrim(avis_reference)) BETWEEN 1 AND 120),
    avise_par UUID REFERENCES public.ent_user (id),
    avise_le TIMESTAMPTZ,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(btrim(annule_motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_pay_recours_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_recours_periode_chk CHECK (periode_au >= periode_du),
    CONSTRAINT ent_pay_recours_decision_chk CHECK (statut NOT IN ('decide', 'refuse', 'avise') OR (decide_par IS NOT NULL AND decide_le IS NOT NULL AND motif_decision IS NOT NULL AND decide_par <> propose_par)),
    CONSTRAINT ent_pay_recours_avis_chk CHECK ((statut <> 'avise') OR (avise_par IS NOT NULL AND avise_le IS NOT NULL AND avis_mode IS NOT NULL AND avis_reference IS NOT NULL)),
    CONSTRAINT ent_pay_recours_annule_chk CHECK ((statut = 'annule') = (annule_le IS NOT NULL AND annule_par IS NOT NULL AND annule_motif IS NOT NULL))
);
-- Un seul recours vivant par contrat, foyer défaillant et co-signataire.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_recours_vivant_uq
    ON public.ent_pay_recours (etablissement_id, foyer_id, eleve_id, annee_scolaire, personne_id)
    WHERE statut IN ('propose', 'decide', 'avise');

CREATE OR REPLACE FUNCTION public.ent_pay_recours_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_recours : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('refuse', 'annule') THEN
        RAISE EXCEPTION 'ent_pay_recours : un recours clos ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.eleve_id <> OLD.eleve_id OR NEW.annee_scolaire <> OLD.annee_scolaire OR NEW.dossier_id <> OLD.dossier_id
       OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.periode_du <> OLD.periode_du OR NEW.periode_au <> OLD.periode_au
       OR NEW.propose_par <> OLD.propose_par OR NEW.propose_le <> OLD.propose_le THEN
        RAISE EXCEPTION 'ent_pay_recours : le contenu de la proposition est figé' USING ERRCODE = '23514';
    END IF;
    IF NEW.statut <> OLD.statut AND NOT (
        (OLD.statut = 'propose' AND NEW.statut IN ('decide', 'refuse', 'annule'))
        OR (OLD.statut = 'decide' AND NEW.statut IN ('avise', 'annule'))
        OR (OLD.statut = 'avise' AND NEW.statut = 'annule')) THEN
        RAISE EXCEPTION 'ent_pay_recours : transition interdite' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_recours_garde_trg ON public.ent_pay_recours;
CREATE TRIGGER ent_pay_recours_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_recours
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_recours_garde();

SELECT public.ent_rls_poser(ARRAY['ent_pay_cosignataire_deces', 'ent_pay_recours']);
