-- Socle 16, lot M11 (§15.3, §15.4, MSG-251, MSG-254) : destruction du **contenu** d'un lot visé et effacement encadré
-- d'un message. Les lignes (identifiants, dates) restent comme trace sans contenu. Les tables en ajout seul ne cèdent
-- qu'à une suppression faite dans la transaction qui détruit **ce fil** (`ent.msg_purge`), jamais s'il est gelé.
-- Additive, rejouable.
ALTER TABLE ent_msg_purge_lot ADD COLUMN IF NOT EXISTS execute_le TIMESTAMPTZ;
ALTER TABLE ent_msg_purge_lot ADD COLUMN IF NOT EXISTS execute_par_user_id UUID;

CREATE OR REPLACE FUNCTION ent_msg_purge_autorisee(p_etab UUID, p_fil UUID) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT p_fil IS NOT NULL
       AND nullif(current_setting('ent.msg_purge', true), '') = p_fil::text
       AND EXISTS (SELECT 1 FROM ent_msg_fil f WHERE f.etablissement_id = p_etab AND f.id = p_fil AND f.etat <> 'gele')
$$;

CREATE OR REPLACE FUNCTION ent_msg_version_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_cible TEXT := nullif(current_setting('ent.msg_annulation', true), '');
    v_fil UUID;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF v_cible IS NOT NULL AND OLD.message_id::text = v_cible
           AND EXISTS (SELECT 1 FROM ent_msg m WHERE m.etablissement_id = OLD.etablissement_id
                          AND m.id = OLD.message_id AND m.remise_prevue_le > now()) THEN
            RETURN OLD;
        END IF;
        SELECT m.fil_id INTO v_fil FROM ent_msg m
         WHERE m.etablissement_id = OLD.etablissement_id AND m.id = OLD.message_id;
        IF ent_msg_purge_autorisee(OLD.etablissement_id, v_fil) THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% : ajout seul (ni modification ni suppression)', TG_TABLE_NAME
        USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_msg_version_ajout_seul_trg ON ent_msg_version;
CREATE TRIGGER ent_msg_version_ajout_seul_trg BEFORE UPDATE OR DELETE ON ent_msg_version
    FOR EACH ROW EXECUTE FUNCTION ent_msg_version_garde();

CREATE OR REPLACE FUNCTION ent_msg_note_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' AND ent_msg_purge_autorisee(OLD.etablissement_id, OLD.fil_id) THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION '% : ajout seul (ni modification ni suppression)', TG_TABLE_NAME
        USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_msg_note_interne_ajout_seul ON ent_msg_note_interne;
CREATE TRIGGER ent_msg_note_interne_ajout_seul BEFORE UPDATE OR DELETE ON ent_msg_note_interne
    FOR EACH ROW EXECUTE FUNCTION ent_msg_note_garde();

-- Un mot signé ne se corrige plus, sauf destruction à l'échéance de conservation (la signature et son empreinte restent).
CREATE OR REPLACE FUNCTION ent_msg_mot_signe_fige() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NEW.corps IS DISTINCT FROM OLD.corps
       AND NOT ent_msg_purge_autorisee(OLD.etablissement_id, OLD.fil_id)
       AND EXISTS (SELECT 1 FROM public.ent_msg_mot_signature s
                    WHERE s.etablissement_id = OLD.etablissement_id AND s.message_id = OLD.id) THEN
        RAISE EXCEPTION 'un mot signé ne se corrige plus' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
