-- 2555 — Socle 27, palier G6c : exécution des effacements accordés (RGP-158) et registre des effacements
-- (R-RG22, rejeu après restauration). Migration additive, sans JSON ni tableau. Numéro hors de l'ordre de la
-- conception (2550 à 2554 sont réservés aux lots G7, G8, G9, G10 et G12) : la plage 2540–2559 n'est pas
-- consommée dans l'ordre, voir `docs/socles/MIGRATIONS.md`.
--
-- Une ligne = un objet racine à effacer pour une demande de droit. Elle ne porte que des identifiants et des
-- états : jamais le contenu effacé. Le registre est conservé après l'effacement (preuve et rejeu).

CREATE TABLE IF NOT EXISTS cons_effacement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    categorie_code TEXT NOT NULL CHECK (categorie_code ~ '^[a-z]{2,8}\.[a-z_]{2,40}$'),
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'a_executer' CHECK (etat IN ('a_executer', 'execute', 'refuse', 'echec')),
    -- Code court : `gele` (un autre gel que celui de la demande), `executeur` (échec du socle propriétaire).
    raison_code TEXT CHECK (raison_code IS NULL OR raison_code ~ '^[a-z_]{2,40}$'),
    tentatives INTEGER NOT NULL DEFAULT 0 CHECK (tentatives >= 0),
    execute_le TIMESTAMPTZ,
    rejoue_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_effacement_uq UNIQUE (etablissement_id, demande_id, categorie_code, objet_type, objet_id),
    CONSTRAINT cons_effacement_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES rgp_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cons_effacement_execute_date CHECK ((etat = 'execute') = (execute_le IS NOT NULL)),
    CONSTRAINT cons_effacement_refus_raison CHECK (etat <> 'refuse' OR raison_code IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS cons_effacement_a_executer_idx
    ON cons_effacement (etablissement_id, cree_le) WHERE etat IN ('a_executer', 'echec');
CREATE INDEX IF NOT EXISTS cons_effacement_execute_idx
    ON cons_effacement (etablissement_id, execute_le) WHERE etat = 'execute';

-- Un effacement exécuté ne se défait pas et ne se supprime pas : c'est la preuve (et la base du rejeu).
CREATE OR REPLACE FUNCTION cons_effacement_preuve() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cons_effacement : le registre des effacements ne se supprime pas' USING ERRCODE = '42501';
    END IF;
    IF OLD.etat = 'execute' AND (NEW.etat <> 'execute' OR NEW.execute_le IS DISTINCT FROM OLD.execute_le
                                 OR NEW.objet_id IS DISTINCT FROM OLD.objet_id
                                 OR NEW.objet_type IS DISTINCT FROM OLD.objet_type
                                 OR NEW.categorie_code IS DISTINCT FROM OLD.categorie_code
                                 OR NEW.demande_id IS DISTINCT FROM OLD.demande_id) THEN
        RAISE EXCEPTION 'cons_effacement : un effacement exécuté est une preuve, il ne se modifie pas'
            USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE TRIGGER cons_effacement_preuve_trg
    BEFORE UPDATE OR DELETE ON cons_effacement
    FOR EACH ROW EXECUTE FUNCTION cons_effacement_preuve();

SELECT ent_rls_poser(ARRAY['cons_effacement']);
