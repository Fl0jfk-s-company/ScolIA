-- 2602 — Socle 30 (assistant IA), lot CH3a : brouillons d'action (tables, états, empreinte).
--
-- Une seule table de brouillons pour l'assistant, la palette (socle 29) et les règles (socle 31) : `ent_brouillon_action`. Le cycle est
-- le même pour tous (état, empreinte, expiration, re-vérification à la confirmation, lot CH3b).
-- Quatre tables : le brouillon, ses paramètres résolus (une seule colonne de valeur remplie, selon `type`), ses éléments décochables
-- (lot de 50 au plus) et ses événements (ajout seul).
-- Aucune colonne JSON, aucun tableau, aucun BYTEA (D-036) : l'empreinte est un SHA-256 en hexadécimal ; les textes de contenu
-- (aperçu, commentaire, ligne d'aperçu, texte court) sont scellés par `champs_chiffres.rs` avant l'écriture.
-- Jamais de jeton en base : les paramètres sont des identifiants résolus avant la simulation.
-- Destinataire : une personne (`destinataire_user_id`) ou la file d'un type de mission (`destinataire_mission_type_id`, les agents qui
-- ont une mission active de ce type), jamais les deux. Lecture : l'auteur, ou le destinataire (filtre posé par le dépôt `brouillons.rs`
-- en plus de la RLS d'établissement).
-- Neutralisée à la restauration (E9) : les brouillons ouverts passent `expire` (registre des tables).
-- Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_brouillon_action (
    id                            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id              UUID NOT NULL,
    origine                       TEXT NOT NULL,
    commande_code                 TEXT NOT NULL,
    auteur_user_id                UUID,                 -- NULL si origine règle ou contrôle
    destinataire_user_id          UUID,
    destinataire_mission_type_id  UUID REFERENCES public.ent_mission_type (id),
    regle_execution_id            UUID,                 -- socle 31, NULL sinon
    conversation_id               UUID,                 -- socle 30 (CH5), NULL sinon
    niveau                        TEXT NOT NULL,
    empreinte                     TEXT NOT NULL,        -- SHA-256 hexadécimal de (commande, paramètres, état simulé)
    apercu_texte_scelle           TEXT NOT NULL,        -- rédigé par le socle, jamais par le modèle
    commentaire_ia_scelle         TEXT,
    etat                          TEXT NOT NULL DEFAULT 'propose',
    expire_le                     TIMESTAMPTZ NOT NULL DEFAULT now() + interval '15 minutes',
    session_creation_id           UUID,
    created_at                    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_brouillon_action_origine_chk CHECK (origine IN ('assistant', 'palette', 'regle', 'controle')),
    CONSTRAINT ent_brouillon_action_commande_chk CHECK (commande_code ~ '^[a-z][a-z0-9_.]{1,79}$'),
    CONSTRAINT ent_brouillon_action_niveau_chk CHECK (niveau IN ('N1', 'N2', 'N3')),
    CONSTRAINT ent_brouillon_action_empreinte_chk CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    CONSTRAINT ent_brouillon_action_etat_chk CHECK (etat IN
        ('propose', 'confirme', 'execute', 'abandonne', 'expire', 'refuse_reverification', 'echec')),
    CONSTRAINT ent_brouillon_action_validite_chk CHECK (expire_le > created_at),
    -- Un seul destinataire au plus ; une règle ou un contrôle n'a pas d'auteur et a un destinataire ; l'assistant et la palette ont un auteur.
    CONSTRAINT ent_brouillon_action_destinataire_chk CHECK (
        (destinataire_user_id IS NULL OR destinataire_mission_type_id IS NULL)
        AND (CASE WHEN origine IN ('regle', 'controle')
                  THEN auteur_user_id IS NULL
                       AND (destinataire_user_id IS NOT NULL OR destinataire_mission_type_id IS NOT NULL)
                  ELSE auteur_user_id IS NOT NULL END)),
    CONSTRAINT ent_brouillon_action_regle_chk CHECK (regle_execution_id IS NULL OR origine = 'regle'),
    CONSTRAINT ent_brouillon_action_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_brouillon_action_auteur_idx
    ON public.ent_brouillon_action (etablissement_id, auteur_user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS ent_brouillon_action_destinataire_idx
    ON public.ent_brouillon_action (etablissement_id, destinataire_user_id) WHERE destinataire_user_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_brouillon_action_mission_idx
    ON public.ent_brouillon_action (etablissement_id, destinataire_mission_type_id) WHERE destinataire_mission_type_id IS NOT NULL;
-- Balayage d'expiration : seuls les brouillons ouverts comptent.
CREATE INDEX IF NOT EXISTS ent_brouillon_action_ouverts_idx
    ON public.ent_brouillon_action (etablissement_id, expire_le) WHERE etat IN ('propose', 'confirme');

CREATE TABLE IF NOT EXISTS public.ent_brouillon_parametre (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id    UUID NOT NULL,
    brouillon_id        UUID NOT NULL,
    nom                 TEXT NOT NULL,
    type                TEXT NOT NULL,
    valeur_uuid         UUID,
    valeur_date         DATE,
    valeur_instant      TIMESTAMPTZ,
    valeur_entier       BIGINT,
    valeur_decimal      NUMERIC(20, 6),
    valeur_texte_scelle TEXT,
    valeur_code         TEXT,
    valeur_booleen      BOOLEAN,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_brouillon_parametre_nom_chk CHECK (nom ~ '^[a-z][a-z0-9_]{0,59}$'),
    CONSTRAINT ent_brouillon_parametre_type_chk CHECK (type IN
        ('uuid', 'date', 'instant', 'entier', 'decimal', 'texte_court', 'code', 'booleen')),
    -- Une seule colonne de valeur remplie, celle du type.
    CONSTRAINT ent_brouillon_parametre_valeur_chk CHECK (
        num_nonnulls(valeur_uuid, valeur_date, valeur_instant, valeur_entier, valeur_decimal,
                     valeur_texte_scelle, valeur_code, valeur_booleen) = 1
        AND CASE type
              WHEN 'uuid' THEN valeur_uuid IS NOT NULL
              WHEN 'date' THEN valeur_date IS NOT NULL
              WHEN 'instant' THEN valeur_instant IS NOT NULL
              WHEN 'entier' THEN valeur_entier IS NOT NULL
              WHEN 'decimal' THEN valeur_decimal IS NOT NULL
              WHEN 'texte_court' THEN valeur_texte_scelle IS NOT NULL
              WHEN 'code' THEN valeur_code IS NOT NULL
              WHEN 'booleen' THEN valeur_booleen IS NOT NULL
            END),
    CONSTRAINT ent_brouillon_parametre_code_chk CHECK (valeur_code IS NULL OR valeur_code ~ '^[a-z][a-z0-9_]{0,59}$'),
    CONSTRAINT ent_brouillon_parametre_uniq UNIQUE (etablissement_id, brouillon_id, nom),
    CONSTRAINT ent_brouillon_parametre_brouillon_fk FOREIGN KEY (etablissement_id, brouillon_id)
        REFERENCES public.ent_brouillon_action (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_brouillon_element (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id    UUID NOT NULL,
    brouillon_id        UUID NOT NULL,
    rang                SMALLINT NOT NULL,
    objet_type          TEXT NOT NULL,
    objet_id            UUID NOT NULL,
    retenu              BOOLEAN NOT NULL DEFAULT true,
    motif_ecart         TEXT,
    apercu_ligne_scelle TEXT NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_brouillon_element_rang_chk CHECK (rang BETWEEN 1 AND 50),
    CONSTRAINT ent_brouillon_element_objet_chk CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,59}$'),
    CONSTRAINT ent_brouillon_element_motif_chk CHECK (motif_ecart IS NULL OR motif_ecart ~ '^[a-z][a-z0-9_]{1,59}$'),
    CONSTRAINT ent_brouillon_element_rang_uniq UNIQUE (etablissement_id, brouillon_id, rang),
    CONSTRAINT ent_brouillon_element_brouillon_fk FOREIGN KEY (etablissement_id, brouillon_id)
        REFERENCES public.ent_brouillon_action (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_brouillon_evenement (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id    UUID NOT NULL,
    brouillon_id        UUID NOT NULL,
    etat_avant          TEXT,                 -- NULL à la création
    etat_apres          TEXT NOT NULL,
    par_user_id         UUID,                 -- NULL : le système (expiration, restauration)
    instant             TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif               TEXT,
    CONSTRAINT ent_brouillon_evenement_etats_chk CHECK (
        etat_apres IN ('propose', 'confirme', 'execute', 'abandonne', 'expire', 'refuse_reverification', 'echec')
        AND (etat_avant IS NULL OR etat_avant IN ('propose', 'confirme'))
        AND ((etat_avant IS NULL) = (etat_apres = 'propose'))),
    CONSTRAINT ent_brouillon_evenement_motif_chk CHECK (motif IS NULL OR motif ~ '^[a-z][a-z0-9_]{1,59}$'),
    CONSTRAINT ent_brouillon_evenement_brouillon_fk FOREIGN KEY (etablissement_id, brouillon_id)
        REFERENCES public.ent_brouillon_action (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_brouillon_evenement_brouillon_idx
    ON public.ent_brouillon_evenement (etablissement_id, brouillon_id, instant);

-- Journal en ajout seul.
CREATE OR REPLACE FUNCTION public.ent_brouillon_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : journal en ajout seul (modification et suppression interdites)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS ent_brouillon_evenement_garde ON public.ent_brouillon_evenement;
CREATE TRIGGER ent_brouillon_evenement_garde BEFORE UPDATE OR DELETE ON public.ent_brouillon_evenement
    FOR EACH ROW EXECUTE FUNCTION public.ent_brouillon_ajout_seul();

-- Garde du brouillon : ce qui fait son identité ne change jamais (commande, origine, auteur, destinataire, niveau, empreinte, aperçu) ;
-- un état final ne repart pas ; seules les transitions du domaine existent (`domain_eleve::brouillon::transition`).
CREATE OR REPLACE FUNCTION public.ent_brouillon_action_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.origine IS DISTINCT FROM OLD.origine OR NEW.commande_code IS DISTINCT FROM OLD.commande_code
       OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id
       OR NEW.destinataire_user_id IS DISTINCT FROM OLD.destinataire_user_id
       OR NEW.destinataire_mission_type_id IS DISTINCT FROM OLD.destinataire_mission_type_id
       OR NEW.niveau IS DISTINCT FROM OLD.niveau OR NEW.empreinte IS DISTINCT FROM OLD.empreinte
       OR NEW.apercu_texte_scelle IS DISTINCT FROM OLD.apercu_texte_scelle
       OR NEW.expire_le IS DISTINCT FROM OLD.expire_le OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'ent_brouillon_action : un brouillon ne se modifie pas, il change seulement d''état' USING ERRCODE = '42501';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'propose' AND NEW.etat IN ('confirme', 'abandonne', 'expire', 'refuse_reverification', 'echec'))
        OR (OLD.etat = 'confirme' AND NEW.etat IN ('execute', 'echec'))) THEN
        RAISE EXCEPTION 'ent_brouillon_action : transition % -> % interdite', OLD.etat, NEW.etat USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_brouillon_action_garde ON public.ent_brouillon_action;
CREATE TRIGGER ent_brouillon_action_garde BEFORE UPDATE ON public.ent_brouillon_action
    FOR EACH ROW EXECUTE FUNCTION public.ent_brouillon_action_garde();

SELECT ent_rls_poser(ARRAY['ent_brouillon_action', 'ent_brouillon_parametre', 'ent_brouillon_element', 'ent_brouillon_evenement']);
