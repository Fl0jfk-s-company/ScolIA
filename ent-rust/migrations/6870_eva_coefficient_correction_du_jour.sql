-- Un coefficient de matière saisi par erreur se corrige le jour même, avec trace, tant qu'aucun bulletin publié ne
-- s'en est servi (c'est-à-dire aucun bulletin publié parmi ceux générés depuis la saisie). Au-delà, la règle de 461
-- reste entière : une ligne datée ne se réécrit pas, on la clôt et on en pose une nouvelle (R-V23).
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS eva_coefficient_correction (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    coefficient_id UUID NOT NULL,
    ancien_coef NUMERIC(6,3) NOT NULL,
    nouveau_coef NUMERIC(6,3) NOT NULL,
    ancien_hors_moyenne BOOLEAN NOT NULL,
    nouveau_hors_moyenne BOOLEAN NOT NULL,
    corrige_par UUID,
    corrige_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS eva_coefficient_correction_idx
    ON eva_coefficient_correction (etablissement_id, coefficient_id, corrige_le);

SELECT ent_rls_poser(ARRAY['eva_coefficient_correction']);

DROP TRIGGER IF EXISTS eva_coef_correction_ajout_seul ON eva_coefficient_correction;
CREATE TRIGGER eva_coef_correction_ajout_seul BEFORE UPDATE OR DELETE ON eva_coefficient_correction
    FOR EACH ROW EXECUTE FUNCTION ent_trg_eva_ajout_seul();
DROP TRIGGER IF EXISTS eva_coef_correction_vidage ON eva_coefficient_correction;
CREATE TRIGGER eva_coef_correction_vidage BEFORE TRUNCATE ON eva_coefficient_correction
    FOR EACH STATEMENT EXECUTE FUNCTION ent_trg_eva_ajout_seul();

-- La correction du jour passe par son propre déclencheur. Elle n'est admise que si sa trace a été écrite d'abord,
-- dans la même transaction (`corrige_le` = `now()`) : un UPDATE direct reste refusé.
CREATE OR REPLACE FUNCTION ent_trg_eva_coefficient_correction() RETURNS trigger LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM eva_coefficient_correction c
                    WHERE c.etablissement_id = OLD.etablissement_id AND c.coefficient_id = OLD.id
                      AND c.corrige_le = now() AND c.ancien_coef = OLD.coef AND c.nouveau_coef = NEW.coef
                      AND c.ancien_hors_moyenne = OLD.hors_moyenne_generale
                      AND c.nouveau_hors_moyenne = NEW.hors_moyenne_generale) THEN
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

-- La garde de 461 ne voit plus les corrections de valeur ; la nouvelle les juge.
DROP TRIGGER IF EXISTS eva_coef_matiere_garde ON eva_coefficient_matiere;
CREATE TRIGGER eva_coef_matiere_garde BEFORE INSERT OR DELETE OR UPDATE OF
        id, etablissement_id, annee_id, matiere_id, classe_id, mef_id, niveau_id, defaut, valable_du, valable_au, cree_par, cree_le
    ON eva_coefficient_matiere
    FOR EACH ROW EXECUTE FUNCTION ent_trg_eva_coefficient();
DROP TRIGGER IF EXISTS eva_coef_matiere_correction ON eva_coefficient_matiere;
CREATE TRIGGER eva_coef_matiere_correction BEFORE UPDATE OF coef, hors_moyenne_generale
    ON eva_coefficient_matiere
    FOR EACH ROW EXECUTE FUNCTION ent_trg_eva_coefficient_correction();
