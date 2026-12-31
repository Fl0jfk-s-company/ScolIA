-- 8550 — Socle 16, lot M10d (`docs/socles/16_MESSAGERIE.md` §14.2, MSG-226, MSG-335, R-M40) : restriction d'une personne
-- et réexamen. Additive, rejouable. La restriction ne touche que l'envoi : la personne continue de lire et de recevoir.

CREATE TABLE IF NOT EXISTS ent_msg_restriction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('boite_seulement', 'lecture_seule')),
    motif TEXT NOT NULL CHECK (motif IN ('harcelement', 'injures', 'volume_excessif', 'menaces', 'autre')),
    -- Message neutre rédigé par la direction, seul texte montré à la personne.
    information TEXT NOT NULL CHECK (char_length(btrim(information)) BETWEEN 10 AND 1000),
    pose_par_user_id UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    reexamen_le TIMESTAMPTZ NOT NULL,
    leve_par_user_id UUID,
    leve_le TIMESTAMPTZ,
    motif_levee TEXT CHECK (motif_levee IN ('reexamen', 'apaisement', 'erreur')),
    CONSTRAINT ent_msg_restriction_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_msg_restriction_levee_chk CHECK (
        (leve_le IS NULL) = (leve_par_user_id IS NULL) AND (leve_le IS NULL) = (motif_levee IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_restriction_vivante_uq
    ON ent_msg_restriction (etablissement_id, user_id) WHERE leve_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_msg_reexamen (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    restriction_id UUID NOT NULL,
    message TEXT NOT NULL CHECK (char_length(btrim(message)) BETWEEN 1 AND 2000),
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decision TEXT CHECK (decision IN ('maintenue', 'levee')),
    motif_decision TEXT CHECK (motif_decision IS NULL OR char_length(btrim(motif_decision)) BETWEEN 1 AND 1000),
    decide_par_user_id UUID,
    decide_le TIMESTAMPTZ,
    FOREIGN KEY (etablissement_id, restriction_id) REFERENCES ent_msg_restriction (etablissement_id, id),
    CONSTRAINT ent_msg_reexamen_decision_chk CHECK (
        (decision IS NULL) = (decide_le IS NULL) AND (decision IS NULL) = (decide_par_user_id IS NULL)
        AND (decision IS NULL) = (motif_decision IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_msg_reexamen_restriction_idx ON ent_msg_reexamen (etablissement_id, restriction_id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_reexamen_attente_uq
    ON ent_msg_reexamen (etablissement_id, restriction_id) WHERE decision IS NULL;

SELECT ent_rls_poser(ARRAY['ent_msg_restriction', 'ent_msg_reexamen']);

-- Filet de sécurité : quel que soit le chemin d'écriture, un compte restreint n'écrit pas. Le service refuse avant avec un
-- message lisible ; ce déclencheur garantit qu'aucun chemin ne contourne la restriction.
CREATE OR REPLACE FUNCTION public.ent_msg_restriction_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_mode TEXT;
    v_boite BOOLEAN := false;
BEGIN
    IF TG_TABLE_NAME = 'ent_msg' THEN
        IF NEW.type = 'systeme' THEN
            RETURN NEW;
        END IF;
    END IF;
    -- La destruction à l'échéance de conservation (8611) réécrit des corps : elle n'est pas un envoi de la personne.
    -- Tests imbriqués : la fonction n'existe qu'à partir de 8611.
    IF TG_TABLE_NAME = 'ent_msg' AND TG_OP = 'UPDATE' THEN
        IF pg_catalog.to_regprocedure('public.ent_msg_purge_autorisee(uuid,uuid)') IS NOT NULL THEN
            IF public.ent_msg_purge_autorisee(NEW.etablissement_id, NEW.fil_id) THEN
                RETURN NEW;
            END IF;
        END IF;
    END IF;
    SELECT r.mode INTO v_mode FROM public.ent_msg_restriction r
     WHERE r.etablissement_id = NEW.etablissement_id AND r.user_id = NEW.auteur_user_id AND r.leve_le IS NULL;
    IF v_mode IS NULL THEN
        RETURN NEW;
    END IF;
    IF TG_TABLE_NAME = 'ent_msg' AND v_mode = 'boite_seulement' THEN
        SELECT f.nature = 'boite' INTO v_boite FROM public.ent_msg_fil f
         WHERE f.etablissement_id = NEW.etablissement_id AND f.id = NEW.fil_id;
    END IF;
    IF v_boite THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'messagerie restreinte' USING ERRCODE = '42501';
END
$$;
DROP TRIGGER IF EXISTS ent_msg_restriction_garde ON ent_msg;
CREATE TRIGGER ent_msg_restriction_garde BEFORE INSERT OR UPDATE OF corps ON ent_msg
    FOR EACH ROW EXECUTE FUNCTION public.ent_msg_restriction_garde();
DROP TRIGGER IF EXISTS ent_msg_restriction_garde ON ent_msg_groupe_message;
CREATE TRIGGER ent_msg_restriction_garde BEFORE INSERT OR UPDATE OF corps ON ent_msg_groupe_message
    FOR EACH ROW EXECUTE FUNCTION public.ent_msg_restriction_garde();
