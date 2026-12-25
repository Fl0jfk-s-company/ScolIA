-- 6900 — Socle 48 (comptabilité) : une écriture ne se valide pas dans une période (ou un exercice) en cours de clôture.
-- La garde de 2964 lisait l'état sans verrou : une validation concurrente d'une clôture voyait encore « ouverte » et passait après elle.
-- Seule `ent_trg_cg_ecriture_maj` (dernière définition : 2964) lit cet état ; elle est redéfinie à l'identique, avec `FOR SHARE`
-- sur l'exercice puis sur la période. Le déclencheur posé par 2964 reste en place. Additive et rejouable.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_ecriture_maj() RETURNS trigger AS $$
DECLARE
    v_debit BIGINT;
    v_credit BIGINT;
    v_nb INT;
    v_ex_etat TEXT;
    v_periode_etat TEXT;
    v_jtype TEXT;
    v_famille BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat = 'validee' THEN
            RAISE EXCEPTION 'écriture validée : suppression interdite (contrepasser)';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.etat = 'validee' THEN
        RAISE EXCEPTION 'écriture validée : immuable (contrepasser)';
    END IF;
    -- Brouillard : l'identité et l'origine ne changent pas ; seul le recalcul (service) modifie date, libellé, pièce, lignes.
    IF NEW.etablissement_id <> OLD.etablissement_id OR NEW.entite_id <> OLD.entite_id OR NEW.exercice_id <> OLD.exercice_id
       OR NEW.journal_id <> OLD.journal_id OR NEW.origine_type IS DISTINCT FROM OLD.origine_type
       OR NEW.origine_id IS DISTINCT FROM OLD.origine_id OR NEW.origine_version IS DISTINCT FROM OLD.origine_version
       OR NEW.saisie_manuelle <> OLD.saisie_manuelle OR NEW.contrepasse_ecriture_id IS DISTINCT FROM OLD.contrepasse_ecriture_id THEN
        RAISE EXCEPTION 'écriture en brouillard : identité et origine immuables';
    END IF;
    IF NEW.etat = 'validee' THEN
        SELECT COALESCE(sum(debit_centimes), 0), COALESCE(sum(credit_centimes), 0), count(*) INTO v_debit, v_credit, v_nb
          FROM public.ent_cg_ecriture_ligne WHERE etablissement_id = NEW.etablissement_id AND ecriture_id = NEW.id;
        IF v_nb < 2 OR v_debit <> v_credit OR v_debit = 0 THEN
            RAISE EXCEPTION 'écriture déséquilibrée : débit %, crédit %, % lignes', v_debit, v_credit, v_nb;
        END IF;
        SELECT etat INTO v_ex_etat FROM public.ent_cg_exercice
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.exercice_id FOR SHARE;
        IF v_ex_etat = 'clos' THEN
            RAISE EXCEPTION 'exercice clos : aucune écriture';
        END IF;
        SELECT etat INTO v_periode_etat FROM public.ent_cg_periode
         WHERE etablissement_id = NEW.etablissement_id AND exercice_id = NEW.exercice_id
           AND NEW.date_ecriture BETWEEN debut AND fin
           FOR SHARE;
        IF v_periode_etat IS NULL OR v_periode_etat <> 'ouverte' THEN
            RAISE EXCEPTION 'période comptable close ou inexistante : aucune écriture (R-CG8)';
        END IF;
        SELECT type INTO v_jtype FROM public.ent_cg_journal WHERE etablissement_id = NEW.etablissement_id AND id = NEW.journal_id;
        -- R-CG13 : une pièce, sauf à-nouveaux et contrepassation (qui pointe l'écriture corrigée).
        IF NEW.piece_ref IS NULL AND v_jtype <> 'a_nouveaux' AND NEW.contrepasse_ecriture_id IS NULL THEN
            RAISE EXCEPTION 'écriture sans pièce refusée (R-CG13)';
        END IF;
        IF NEW.saisie_manuelle THEN
            SELECT EXISTS (SELECT 1 FROM public.ent_cg_ecriture_ligne l JOIN public.ent_cg_tiers t
                             ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id
                            WHERE l.etablissement_id = NEW.etablissement_id AND l.ecriture_id = NEW.id AND t.type = 'famille')
              INTO v_famille;
            IF v_famille THEN
                RAISE EXCEPTION 'opération diverse refusée sur un tiers famille (R-CG12)';
            END IF;
        END IF;
    ELSIF NEW.numero IS NOT NULL OR NEW.empreinte IS NOT NULL THEN
        RAISE EXCEPTION 'écriture en brouillard : pas de numéro ni d''empreinte';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
