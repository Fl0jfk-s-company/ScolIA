-- Socle 51, PBA5 : les listes CROUS s'effacent à l'échéance de conservation (3 ans par défaut, réglable).
-- La purge planifiée est le seul chemin qui supprime une liste signée et ses traces (ent.purge_postbac, le temps d'une
-- transaction) ; les gardes restent inchangées pour tout le reste.

ALTER TABLE public.ent_postbac_reglage_bourse
    ADD COLUMN IF NOT EXISTS conservation_listes_ans INTEGER NOT NULL DEFAULT 3 CHECK (conservation_listes_ans BETWEEN 1 AND 10);


CREATE OR REPLACE FUNCTION public.ent_trg_postbac_liste_figee() RETURNS trigger AS $$
DECLARE v_liste UUID; v_etab UUID; v_signe TIMESTAMPTZ;
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.purge_postbac', true) = 'on' THEN RETURN OLD; END IF;
    IF TG_TABLE_NAME = 'ent_postbac_liste_crous' THEN
        IF TG_OP = 'DELETE' THEN
            IF OLD.signe_le IS NOT NULL THEN RAISE EXCEPTION 'liste CROUS signée : suppression interdite'; END IF;
            RETURN OLD;
        END IF;
        IF OLD.signe_le IS NOT NULL AND (
            NEW.signe_le IS DISTINCT FROM OLD.signe_le OR NEW.signe_par_user_id IS DISTINCT FROM OLD.signe_par_user_id
            OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.prepare_le IS DISTINCT FROM OLD.prepare_le
            OR (OLD.transmis_le IS NOT NULL AND (NEW.transmis_le IS DISTINCT FROM OLD.transmis_le
                OR NEW.transmis_par_user_id IS DISTINCT FROM OLD.transmis_par_user_id))) THEN
            RAISE EXCEPTION 'liste CROUS signée : figée';
        END IF;
        RETURN NEW;
    END IF;
    v_liste := CASE WHEN TG_OP = 'DELETE' THEN OLD.liste_id ELSE NEW.liste_id END;
    v_etab := CASE WHEN TG_OP = 'DELETE' THEN OLD.etablissement_id ELSE NEW.etablissement_id END;
    SELECT l.signe_le INTO v_signe FROM public.ent_postbac_liste_crous l WHERE l.etablissement_id = v_etab AND l.id = v_liste;
    IF v_signe IS NOT NULL THEN
        RAISE EXCEPTION 'liste CROUS signée : ses lignes sont figées';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE FUNCTION public.ent_trg_postbac_justificatif_conclusion() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.purge_postbac', true) = 'on' THEN RETURN OLD; END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'demande de justificatif : suppression interdite (procédure contradictoire tracée)';
    END IF;
    IF NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.demande_le IS DISTINCT FROM OLD.demande_le
       OR NEW.echeance IS DISTINCT FROM OLD.echeance OR NEW.demande_par_user_id IS DISTINCT FROM OLD.demande_par_user_id THEN
        RAISE EXCEPTION 'demande de justificatif : la demande ne se réécrit pas';
    END IF;
    IF OLD.issue IS NOT NULL AND (NEW.issue IS DISTINCT FROM OLD.issue OR NEW.repondu_le IS DISTINCT FROM OLD.repondu_le
       OR NEW.objet_id IS DISTINCT FROM OLD.objet_id) THEN
        RAISE EXCEPTION 'demande de justificatif : conclusion non modifiable';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE FUNCTION public.ent_trg_postbac_info_crous() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.purge_postbac', true) = 'on' THEN RETURN OLD; END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'information CROUS : suppression interdite (procédure contradictoire tracée)';
    END IF;
    IF NEW.liste_id IS DISTINCT FROM OLD.liste_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.date_fait IS DISTINCT FROM OLD.date_fait
       OR NEW.informe_le IS DISTINCT FROM OLD.informe_le OR NEW.canal IS DISTINCT FROM OLD.canal
       OR NEW.informe_par_user_id IS DISTINCT FROM OLD.informe_par_user_id
       OR (OLD.observation IS NOT NULL AND NEW.observation IS DISTINCT FROM OLD.observation) THEN
        RAISE EXCEPTION 'information CROUS : elle ne se réécrit pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
