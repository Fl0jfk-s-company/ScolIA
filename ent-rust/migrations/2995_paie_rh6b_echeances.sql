-- 2995 — Socle 49 (paie), lot RH6b : tableau des échéances du personnel, persistance (`docs/socles/49_PAIE.md` §25, RHP-199).
-- Les dates sont calculées par la crate pure `ent-rh-echeances` (RH6a) ; cette table les mémorise, une fois par fait
-- (`nature` + `cle`), pour trier, suivre et clore. Aucune donnée de santé (R-RH6), aucune colonne JSON ni tableau (D-036).
-- Une échéance « faite » est définitive ; une échéance close (contrat terminé, fait disparu) peut être rouverte par un recalcul.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID,
    contrat_id UUID,
    nature TEXT NOT NULL CHECK (nature IN (
        'dpae', 'fin_essai', 'fin_cdd', 'visite', 'entretien_parcours', 'bilan_8_ans', 'titre_sejour', 'signalement_dsn',
        'dsn_mensuelle')),
    -- Clé du fait générateur : identifiant du contrat, ou « AAAA-MM » pour la DSN mensuelle de l'établissement.
    cle TEXT NOT NULL CHECK (char_length(cle) BETWEEN 1 AND 64),
    date_echeance DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'faite', 'close')),
    close_motif TEXT CHECK (close_motif IS NULL OR close_motif IN ('contrat_termine', 'plus_applicable')),
    faite_le TIMESTAMPTZ,
    faite_par_user_id UUID REFERENCES public.ent_user (id),
    preuve_document_id UUID,
    preuve_note TEXT CHECK (preuve_note IS NULL OR char_length(btrim(preuve_note)) BETWEEN 3 AND 300),
    calculee_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_echeance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_echeance_fait_uq UNIQUE (etablissement_id, nature, cle),
    CONSTRAINT ent_rh_echeance_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_echeance_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_echeance_document_fk FOREIGN KEY (etablissement_id, preuve_document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    -- Une échéance de salarié a son contrat ; celle de l'établissement (DSN mensuelle) n'a ni l'un ni l'autre.
    CONSTRAINT ent_rh_echeance_portee_chk CHECK ((salarie_id IS NULL) = (contrat_id IS NULL)),
    CONSTRAINT ent_rh_echeance_dsn_chk CHECK ((nature = 'dsn_mensuelle') = (salarie_id IS NULL) OR nature = 'signalement_dsn'),
    -- « Faite » : qui, quand, et une preuve (document ou note).
    CONSTRAINT ent_rh_echeance_faite_chk CHECK (
        (etat = 'faite') = (faite_le IS NOT NULL AND faite_par_user_id IS NOT NULL)
        AND (etat <> 'faite' OR preuve_document_id IS NOT NULL OR preuve_note IS NOT NULL)),
    CONSTRAINT ent_rh_echeance_close_chk CHECK ((etat = 'close') = (close_motif IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_rh_echeance_tableau_idx ON public.ent_rh_echeance (etablissement_id, etat, date_echeance);
CREATE INDEX IF NOT EXISTS ent_rh_echeance_salarie_idx ON public.ent_rh_echeance (etablissement_id, salarie_id);

CREATE OR REPLACE FUNCTION public.ent_trg_rh_echeance_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'échéance : suppression interdite (on la clôt)';
    END IF;
    IF OLD.etat = 'faite' THEN
        RAISE EXCEPTION 'échéance faite : définitive';
    END IF;
    IF NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.salarie_id IS DISTINCT FROM OLD.salarie_id
       OR NEW.contrat_id IS DISTINCT FROM OLD.contrat_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.cle IS DISTINCT FROM OLD.cle THEN
        RAISE EXCEPTION 'échéance : fait générateur immuable';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_rh_echeance_garde ON public.ent_rh_echeance;
CREATE TRIGGER ent_rh_echeance_garde BEFORE UPDATE OR DELETE ON public.ent_rh_echeance
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_echeance_garde();

SELECT ent_rls_poser(ARRAY['ent_rh_echeance']);
