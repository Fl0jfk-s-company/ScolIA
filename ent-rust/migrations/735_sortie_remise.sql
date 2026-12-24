-- 735 — Socle 42, lot V3a (suite) : la remise d'un participant au retour passe par la porte unique de l'internat (socle 4).
-- Les états « remis » et « parti_seul_autorise » de ent_sortie_participant étaient fermés en base (migration 2827, M4) « jusqu'à ce qu'un lot
-- les écrive par ent_internat_remise ». Ce lot remplace la garde : l'état ne s'écrit que si une ligne de ent_sortie_remise le justifie
-- **dans la même transaction** (fait_le = now()). La ligne est ajoutée par le service après l'appel à ent_internat_remise (code « autorisee »)
-- ou après le contrôle du droit de direction (« parti seul »). Ajout seul : qui a remis quel enfant à qui ne se réécrit pas. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    participant_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('remis', 'parti_seul_autorise')),
    personne_id UUID,
    relation TEXT,
    jour DATE NOT NULL,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_remise_personne_ck CHECK ((mode = 'remis') = (personne_id IS NOT NULL)),
    CONSTRAINT ent_sortie_remise_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id),
    CONSTRAINT ent_sortie_remise_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sortie_remise_participant_idx ON ent_sortie_remise (etablissement_id, participant_id);

DROP TRIGGER IF EXISTS ent_sortie_remise_immuable ON ent_sortie_remise;
CREATE TRIGGER ent_sortie_remise_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_remise
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_remise']);

CREATE OR REPLACE FUNCTION ent_internat_remise_participant_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NEW.etat IN ('remis', 'parti_seul_autorise') AND (TG_OP = 'INSERT' OR NEW.etat IS DISTINCT FROM OLD.etat) THEN
        IF NOT EXISTS (
            SELECT 1 FROM ent_sortie_remise r
             WHERE r.etablissement_id = NEW.etablissement_id AND r.participant_id = NEW.id
               AND r.mode = NEW.etat AND r.fait_le = now()
        ) THEN
            RAISE EXCEPTION 'ent_sortie_participant : l''état % ne s''écrit qu''avec sa remise tracée (ent_sortie_remise, après ent_internat_remise)',
                NEW.etat USING ERRCODE = '42501';
        END IF;
    END IF;
    RETURN NEW;
END
$$;
