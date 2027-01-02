-- Socle 21, lot V2 : le coefficient d'une sous-matière, saisi à l'écran, se corrige le jour même, comme celui
-- d'une matière (6870) : trace d'abord, refus dès qu'un bulletin publié s'en est servi. Additif, rejouable.

CREATE OR REPLACE FUNCTION ent_trg_eva_coef_sous_matiere_correction() RETURNS trigger LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM eva_coefficient_correction c
                    WHERE c.etablissement_id = OLD.etablissement_id AND c.coefficient_id = OLD.id
                      AND c.corrige_le = now() AND c.ancien_coef = OLD.coef AND c.nouveau_coef = NEW.coef) THEN
        RAISE EXCEPTION '% : une ligne datée ne se modifie pas sans correction tracée (R-V23)', TG_TABLE_NAME
            USING ERRCODE = '23514';
    END IF;
    IF OLD.cree_le < now() - interval '1 day' THEN
        RAISE EXCEPTION '% : un coefficient ne se corrige que le jour de sa saisie (R-V23)', TG_TABLE_NAME
            USING ERRCODE = '23514';
    END IF;
    IF EXISTS (SELECT 1 FROM ent_bulletin b
                WHERE b.etablissement_id = OLD.etablissement_id
                  AND b.publie_le IS NOT NULL AND b.genere_le >= OLD.cree_le) THEN
        RAISE EXCEPTION '% : un bulletin publié depuis cette saisie, le coefficient ne se corrige plus', TG_TABLE_NAME
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS eva_coef_sous_matiere_garde ON eva_coefficient_sous_matiere;
CREATE TRIGGER eva_coef_sous_matiere_garde BEFORE INSERT OR DELETE OR UPDATE OF
        id, etablissement_id, annee_id, matiere_id, valable_du, valable_au, cree_par, cree_le
    ON eva_coefficient_sous_matiere
    FOR EACH ROW EXECUTE FUNCTION ent_trg_eva_coefficient();
DROP TRIGGER IF EXISTS eva_coef_sous_matiere_correction ON eva_coefficient_sous_matiere;
CREATE TRIGGER eva_coef_sous_matiere_correction BEFORE UPDATE OF coef
    ON eva_coefficient_sous_matiere
    FOR EACH ROW EXECUTE FUNCTION ent_trg_eva_coef_sous_matiere_correction();
