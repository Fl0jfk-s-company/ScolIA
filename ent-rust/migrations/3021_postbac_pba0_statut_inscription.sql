-- 3021 — Socle 51, lots PBA0 et PBA1 (suite) : la colonne annuelle `ent_eleve_inscription.statut_apprenant` devient une
-- PROJECTION des périodes datées (3020) et cesse d'être réécrite (PBD-01, PBD-02 ; R-PBA2).
-- 1. les six statuts du §7.1 sont admis ;
-- 2. écrite à la main, la colonne est refusée dès que l'année a commencé ET (que des faits d'assiduité existent sur l'année OU
--    que l'élève a des périodes datées) : on passe alors par un changement daté. La projection de PBA1 pose
--    `ent.statut_projection` pour écrire la colonne. Additive et rejouable.

ALTER TABLE public.ent_eleve_inscription DROP CONSTRAINT IF EXISTS ent_eleve_inscription_regles_chk;
ALTER TABLE public.ent_eleve_inscription ADD CONSTRAINT ent_eleve_inscription_regles_chk CHECK (
    statut_apprenant IN ('scolaire', 'etudiant', 'apprenti', 'apprenti_sans_contrat', 'stagiaire_formation_continue', 'autre')
    AND etat IN ('prevue', 'confirmee', 'en_cours', 'terminee', 'annulee')
    AND source IN ('saisie', 'admission', 'reinscription', 'montee', 'import', 'reprise')
    AND (date_fin IS NULL OR date_debut IS NULL OR date_fin >= date_debut)
    AND (decision_passage IS NULL OR char_length(decision_passage) <= 80)
);

CREATE OR REPLACE FUNCTION public.ent_trg_inscription_statut_non_reecrit() RETURNS trigger AS $$
DECLARE v_debut DATE; v_fin DATE;
BEGIN
    IF NEW.statut_apprenant IS NOT DISTINCT FROM OLD.statut_apprenant THEN
        RETURN NEW;
    END IF;
    IF coalesce(current_setting('ent.statut_projection', true), '') = 'on' THEN
        RETURN NEW;
    END IF;
    SELECT a.date_debut, a.date_fin INTO v_debut, v_fin
      FROM public.ent_annee_scolaire a WHERE a.id = NEW.annee_id;
    IF v_debut IS NULL OR public.ent_jour_etablissement(NEW.etablissement_id) < v_debut THEN
        RETURN NEW;   -- année pas commencée : le statut prévu se corrige librement
    END IF;
    IF EXISTS (SELECT 1 FROM public.ent_eleve_statut s
                WHERE s.etablissement_id = NEW.etablissement_id AND s.eleve_id = NEW.eleve_id)
       OR EXISTS (SELECT 1 FROM public.ent_absence ab
                   WHERE ab.etablissement_id = NEW.etablissement_id AND ab.eleve_id = NEW.eleve_id
                     AND ab.debut <= v_fin AND ab.fin >= v_debut) THEN
        RAISE EXCEPTION 'statut d''apprenant d''une année commencée : changement daté requis (R-PBA2)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_inscription_statut_non_reecrit ON public.ent_eleve_inscription;
CREATE TRIGGER ent_inscription_statut_non_reecrit BEFORE UPDATE OF statut_apprenant ON public.ent_eleve_inscription
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_inscription_statut_non_reecrit();
