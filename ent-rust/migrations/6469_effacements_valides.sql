-- 6469 — Socle 27, branchement des effacements accordés (RGP-157, RGP-158, R-RG22 ; `docs/socles/27_G12_LIVRAISON.md`).
--
-- Une demande accordée ne suffit plus à effacer : les lignes sont préparées par une personne puis validées par une autre, et
-- la base refuse une exécution sans cette validation. Le gel est relu sous verrou, dans la transaction de l'effacement : un gel
-- posé pendant l'effacement attend sa fin, un effacement attend la pose du gel. Additive et rejouable (après 2555 et 298).

-- ───────────────────────── 1. Préparé, puis validé par une autre personne ─────────────────────────
ALTER TABLE public.cons_effacement
    ADD COLUMN IF NOT EXISTS prepare_par_compte_id UUID REFERENCES public.ent_user (id),
    ADD COLUMN IF NOT EXISTS valide_par_compte_id UUID REFERENCES public.ent_user (id),
    ADD COLUMN IF NOT EXISTS valide_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS annule_par_compte_id UUID REFERENCES public.ent_user (id),
    ADD COLUMN IF NOT EXISTS annule_motif TEXT;
ALTER TABLE public.cons_effacement DROP CONSTRAINT IF EXISTS cons_effacement_etat_check;
ALTER TABLE public.cons_effacement ADD CONSTRAINT cons_effacement_etat_check
    CHECK (etat IN ('a_executer', 'execute', 'refuse', 'echec', 'annule'));
ALTER TABLE public.cons_effacement DROP CONSTRAINT IF EXISTS cons_effacement_validation;
ALTER TABLE public.cons_effacement ADD CONSTRAINT cons_effacement_validation CHECK (
    (valide_par_compte_id IS NULL) = (valide_le IS NULL)
    AND (valide_par_compte_id IS NULL OR valide_par_compte_id IS DISTINCT FROM prepare_par_compte_id));
ALTER TABLE public.cons_effacement DROP CONSTRAINT IF EXISTS cons_effacement_annulation;
ALTER TABLE public.cons_effacement ADD CONSTRAINT cons_effacement_annulation CHECK (
    (etat = 'annule') = (annule_par_compte_id IS NOT NULL)
    AND (annule_par_compte_id IS NULL) = (annule_motif IS NULL)
    AND (annule_motif IS NULL OR length(btrim(annule_motif)) BETWEEN 3 AND 500));

CREATE OR REPLACE FUNCTION public.cons_effacement_valide() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.etat = 'execute' AND (TG_OP = 'INSERT' OR OLD.etat <> 'execute') AND NEW.valide_le IS NULL THEN
        RAISE EXCEPTION 'cons_effacement : un effacement s''exécute après la validation d''une personne' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER cons_effacement_valide_trg
    BEFORE INSERT OR UPDATE ON public.cons_effacement
    FOR EACH ROW EXECUTE FUNCTION public.cons_effacement_valide();

-- ───────────────────────── 2. Gel et demandes relus sous verrou ─────────────────────────
-- Exclusif pour ce qui détruit, partagé pour ce qui protège.
CREATE OR REPLACE FUNCTION public.cons_verrou_destruction(p_etab UUID) RETURNS void
LANGUAGE sql VOLATILE
SET search_path = pg_catalog, public, pg_temp
AS $$ SELECT pg_advisory_xact_lock(hashtextextended('cons_destruction:' || p_etab::text, 0)) $$;

CREATE OR REPLACE FUNCTION public.cons_trg_verrou_protection() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    PERFORM pg_advisory_xact_lock_shared(hashtextextended('cons_destruction:' || NEW.etablissement_id::text, 0));
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER cons_gel_verrou_trg BEFORE INSERT ON public.cons_gel
    FOR EACH ROW EXECUTE FUNCTION public.cons_trg_verrou_protection();
CREATE OR REPLACE TRIGGER ent_dis_gel_verrou_trg BEFORE INSERT ON public.ent_dis_gel
    FOR EACH ROW EXECUTE FUNCTION public.cons_trg_verrou_protection();
CREATE OR REPLACE TRIGGER cons_requisition_verrou_trg BEFORE INSERT ON public.cons_requisition
    FOR EACH ROW EXECUTE FUNCTION public.cons_trg_verrou_protection();
-- Une demande déposée, rouverte ou rattachée à un élève protège ses données jusqu'à sa clôture.
CREATE OR REPLACE TRIGGER rgp_demande_verrou_trg BEFORE INSERT OR UPDATE OF etat, sujet_id ON public.rgp_demande
    FOR EACH ROW EXECUTE FUNCTION public.cons_trg_verrou_protection();
CREATE OR REPLACE TRIGGER rgp_demande_sujet_verrou_trg BEFORE INSERT ON public.rgp_demande_sujet
    FOR EACH ROW EXECUTE FUNCTION public.cons_trg_verrou_protection();

-- Ce qui empêche un effacement, ou NULL. Une donnée `eleve_*` suit les gels et les demandes de l'élève lui-même. Le gel posé
-- par la demande ne bloque pas l'effacement qu'elle a obtenu ; toute autre demande ouverte sur l'élève le bloque (elle peut
-- demander une copie de ce qui serait effacé).
CREATE OR REPLACE FUNCTION public.cons_effacement_blocage(p_etab UUID, p_demande UUID, p_type TEXT, p_objet UUID) RETURNS TEXT
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH racine AS (SELECT CASE WHEN p_type LIKE 'eleve\_%' THEN 'eleve' ELSE p_type END AS t)
    SELECT CASE
        WHEN NOT EXISTS (SELECT 1 FROM public.rgp_demande d
                           JOIN public.rgp_demande_droit r ON r.etablissement_id = d.etablissement_id AND r.demande_id = d.id
                          WHERE d.etablissement_id = p_etab AND d.id = p_demande AND d.etat <> 'refusee'
                            AND r.droit = 'effacement' AND r.decision IN ('accorde', 'partiel')) THEN 'decision'
        WHEN EXISTS (SELECT 1 FROM public.cons_gel g, racine
                      WHERE g.etablissement_id = p_etab AND g.objet_id = p_objet AND g.objet_type IN (racine.t, p_type)
                        AND g.leve_le IS NULL AND NOT (g.motif = 'demande_droit' AND g.reference_id = p_demande))
          OR EXISTS (SELECT 1 FROM public.ent_dis_gel g, racine
                      WHERE racine.t = 'eleve' AND g.etablissement_id = p_etab AND g.eleve_id = p_objet AND g.leve_le IS NULL)
             THEN 'gele'
        WHEN EXISTS (SELECT 1 FROM public.rgp_demande d, racine
                      WHERE d.etablissement_id = p_etab AND d.id <> p_demande AND d.etat NOT IN ('close', 'refusee')
                        AND ((d.sujet_type = racine.t AND d.sujet_id = p_objet)
                             OR EXISTS (SELECT 1 FROM public.rgp_demande_sujet s
                                         WHERE s.etablissement_id = d.etablissement_id AND s.demande_id = d.id
                                           AND s.sujet_type = racine.t AND s.sujet_id = p_objet))) THEN 'demande_ouverte'
    END
$$;

-- Avis qu'un effacement accordé peut détruire : une liste FERMÉE, car la suppression est définitive. Tout ce qui n'y est pas
-- reste : absences et retards (preuve que la famille a été avertie), santé, accueil et remise de l'enfant, argent, discipline,
-- documents, demandes de droits, et toute nature ajoutée plus tard tant que personne ne l'a inscrite ici.
-- Un avis essentiel (6468) ne s'efface jamais, même si son préfixe est dans la liste (`postbac_bts`).
CREATE OR REPLACE FUNCTION public.ent_avis_effacable(p_kind TEXT) RETURNS BOOLEAN
LANGUAGE sql IMMUTABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT p_kind ~ '^(annonce|campagne|agenda|rdv|rencontre|rendezvous|travail|copie|cahier|edt|emploi_du_temps|cdi|postbac|remplacement)([._]|$)'
       AND NOT public.ent_diffusion_essentielle(p_kind)
$$;

-- ───────────────────────── 3. Lignes qui ne se suppriment jamais, sauf effacement validé ─────────────────────────
-- Vrai seulement dans la transaction qui exécute une ligne validée portant sur CET élève et CE type de donnée.
CREATE OR REPLACE FUNCTION public.ent_effacement_rgpd_en_cours(p_etab UUID, p_eleve UUID, p_type TEXT) RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.cons_effacement e
                    WHERE e.id = NULLIF(current_setting('ent.effacement_rgpd', true), '')::uuid
                      AND e.etablissement_id = p_etab AND e.objet_type = p_type AND e.objet_id = p_eleve
                      AND e.valide_le IS NOT NULL AND e.etat IN ('a_executer', 'echec', 'execute'))
$$;

-- Corps de 298, avec cette seule exception.
CREATE OR REPLACE FUNCTION ent_eleve_photo_garde() RETURNS TRIGGER
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND public.ent_effacement_rgpd_en_cours(OLD.etablissement_id, OLD.eleve_id, 'eleve_photo') THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'photo : une ligne ne se supprime pas (la retirer)' USING ERRCODE = '42501';
    END IF;
    IF (OLD.statut = 'proposee' AND NEW.statut IN ('validee', 'rejetee'))
       OR (OLD.statut = 'validee' AND NEW.statut = 'retiree') THEN
        IF (to_jsonb(NEW) - 'statut' - 'decide_par' - 'decide_le' - 'motif_code')
         = (to_jsonb(OLD) - 'statut' - 'decide_par' - 'decide_le' - 'motif_code') THEN
            RETURN NEW;
        END IF;
    END IF;
    RAISE EXCEPTION 'photo : transition ou modification refusée' USING ERRCODE = '42501';
END $$;

CREATE OR REPLACE FUNCTION ent_eleve_coordonnee_garde() RETURNS TRIGGER
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND public.ent_effacement_rgpd_en_cours(OLD.etablissement_id, OLD.eleve_id, 'eleve_coordonnees') THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'coordonnée de l''élève : une ligne ne se supprime pas (la retirer)' USING ERRCODE = '42501';
    END IF;
    IF OLD.statut IN ('refusee', 'retiree') THEN
        RAISE EXCEPTION 'coordonnée de l''élève : une coordonnée retirée ou refusée est figée' USING ERRCODE = '42501';
    END IF;
    IF OLD.statut = 'proposee' AND NEW.statut = 'active'
       AND (to_jsonb(NEW) - 'statut' - 'decide_par' - 'decide_le' - 'usages' - 'du')
         = (to_jsonb(OLD) - 'statut' - 'decide_par' - 'decide_le' - 'usages' - 'du') THEN
        RETURN NEW;
    END IF;
    IF OLD.statut = 'proposee' AND NEW.statut = 'refusee'
       AND (to_jsonb(NEW) - 'statut' - 'decide_par' - 'decide_le' - 'motif_code' - 'au')
         = (to_jsonb(OLD) - 'statut' - 'decide_par' - 'decide_le' - 'motif_code' - 'au') THEN
        RETURN NEW;
    END IF;
    IF OLD.statut = 'active' AND NEW.statut = 'retiree'
       AND (to_jsonb(NEW) - 'statut' - 'decide_par' - 'decide_le' - 'motif_code' - 'au')
         = (to_jsonb(OLD) - 'statut' - 'decide_par' - 'decide_le' - 'motif_code' - 'au') THEN
        RETURN NEW;
    END IF;
    IF OLD.statut = 'active' AND NEW.statut = 'active'
       AND OLD.verifiee_le IS NULL AND NEW.verifiee_le IS NOT NULL
       AND (to_jsonb(NEW) - 'verifiee_le') = (to_jsonb(OLD) - 'verifiee_le') THEN
        RETURN NEW;
    END IF;
    IF OLD.statut = 'active' AND NEW.statut = 'active'
       AND (to_jsonb(NEW) - 'usages') = (to_jsonb(OLD) - 'usages') THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'coordonnée de l''élève : transition ou modification refusée' USING ERRCODE = '42501';
END $$;
