-- 7920 — Socle 16, lot M8b (MSG-233, MSG-126, R-M43, CM-28, `docs/socles/16_MESSAGERIE.md` §10.4) : fils de classe et
-- de délégués, animés par un adulte. Rejouable.
--
-- Tables **séparées** de la messagerie des familles (`ent_msg*`), comme la messagerie entre collègues : un fil de
-- classe ne porte pas d'élève unique, or toute la lecture des fils famille raisonne sur « l'élève du fil ». Aucun
-- compte parent n'y a le moindre chemin, et les participants sont **calculés à chaque lecture** (élèves de la classe,
-- ou délégués dont le mandat court, et les adultes qui suivent la classe) : un changement de classe ou la fin d'un
-- mandat ferment le fil sans rien à synchroniser. Jamais d'échange privé entre élèves.

CREATE TABLE IF NOT EXISTS ent_msg_groupe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    classe_id UUID NOT NULL REFERENCES ent_classe (id),
    nature TEXT NOT NULL CHECK (nature IN ('classe', 'delegues')),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 120),
    animateur_user_id UUID NOT NULL REFERENCES ent_user (id),
    -- L'animateur peut passer le fil en lecture seule (annonces) sans le clore.
    reponses_ouvertes BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    dernier_message_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    clos_le TIMESTAMPTZ,
    clos_par UUID,
    CONSTRAINT ent_msg_groupe_etab_id_uq UNIQUE (etablissement_id, id)
);
-- Un seul fil ouvert par classe et par nature : deux clics, deux adultes, un même fil.
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_groupe_ouvert_uq
    ON ent_msg_groupe (etablissement_id, classe_id, nature) WHERE clos_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_msg_groupe_message (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    groupe_fil_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL REFERENCES ent_user (id),
    -- Vrai quand l'auteur est un élève : figé à l'envoi (la modération le distingue sans relire les rôles).
    auteur_eleve BOOLEAN NOT NULL DEFAULT false,
    corps TEXT NOT NULL CHECK (char_length(corps) BETWEEN 1 AND 4000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    retire_par UUID,
    CONSTRAINT ent_msg_groupe_message_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_msg_groupe_message_fil_fk FOREIGN KEY (etablissement_id, groupe_fil_id)
        REFERENCES ent_msg_groupe (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_msg_groupe_message_fil_idx
    ON ent_msg_groupe_message (etablissement_id, groupe_fil_id, cree_le DESC, id DESC);

-- Un message ne se réécrit pas : seul son retrait (modération) est permis ; la purge de conservation l'efface.
CREATE OR REPLACE FUNCTION ent_msg_groupe_message_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF current_setting('ent.msg_groupe_purge', true) = 'on' THEN
            RETURN OLD;
        END IF;
        RAISE EXCEPTION 'ent_msg_groupe_message : ajout seul' USING ERRCODE = '42501';
    END IF;
    IF NEW.corps IS DISTINCT FROM OLD.corps OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id
        OR NEW.cree_le IS DISTINCT FROM OLD.cree_le OR NEW.groupe_fil_id IS DISTINCT FROM OLD.groupe_fil_id
        OR NEW.auteur_eleve IS DISTINCT FROM OLD.auteur_eleve
        OR (OLD.retire_le IS NOT NULL AND NEW.retire_le IS DISTINCT FROM OLD.retire_le) THEN
        RAISE EXCEPTION 'ent_msg_groupe_message : seul le retrait est permis' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_msg_groupe_message_garde ON ent_msg_groupe_message;
CREATE TRIGGER ent_msg_groupe_message_garde BEFORE UPDATE OR DELETE ON ent_msg_groupe_message
    FOR EACH ROW EXECUTE FUNCTION ent_msg_groupe_message_garde();

-- État propre à un compte : lecture, sourdine, sortie volontaire de l'élève (MSG-126).
CREATE TABLE IF NOT EXISTS ent_msg_groupe_etat (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    groupe_fil_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    lu_le TIMESTAMPTZ NOT NULL DEFAULT '1970-01-01T00:00:00Z',
    muet BOOLEAN NOT NULL DEFAULT false,
    sorti_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (groupe_fil_id, user_id),
    CONSTRAINT ent_msg_groupe_etat_fil_fk FOREIGN KEY (etablissement_id, groupe_fil_id)
        REFERENCES ent_msg_groupe (etablissement_id, id)
);

-- Signalement d'un message par un participant : lu par les adultes du fil, qui décident du retrait.
CREATE TABLE IF NOT EXISTS ent_msg_groupe_signalement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    par_user_id UUID NOT NULL REFERENCES ent_user (id),
    motif TEXT NOT NULL CHECK (motif IN ('moquerie', 'insulte', 'menace', 'contenu_choquant', 'autre')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traite_le TIMESTAMPTZ,
    traite_par UUID,
    CONSTRAINT ent_msg_groupe_signalement_uq UNIQUE (etablissement_id, message_id, par_user_id),
    CONSTRAINT ent_msg_groupe_signalement_msg_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_msg_groupe_message (etablissement_id, id) ON DELETE CASCADE
);

DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_msg_groupe', 'ent_msg_groupe_message', 'ent_msg_groupe_etat',
                             'ent_msg_groupe_signalement'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format(
            'CREATE POLICY ent_rls_etablissement ON %I FOR ALL '
            'USING (etablissement_id = (SELECT ent_rls_etablissement()) '
            '  OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict()))) '
            'WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement()) '
            '  OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))',
            t);
    END LOOP;
END
$$;

-- Qui participe aujourd'hui à un fil de classe ou de délégués (hors animateur, ajouté par l'appelant) :
--   élèves : affectés à la classe (fil de classe) ou délégués et suppléants en mandat (fil de délégués), avec un
--            compte, et non sortis de l'établissement ;
--   adultes : professeur principal de la classe (service ou mission) et CPE référent de la classe ou de son niveau,
--            leur accès étant ouvert.
CREATE OR REPLACE FUNCTION ent_msg_groupe_participants(p_etab UUID, p_classe UUID, p_nature TEXT, p_jour DATE)
RETURNS TABLE (user_id UUID, est_eleve BOOLEAN)
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT c.user_id, true
      FROM ent_eleve_compte c
     WHERE c.etablissement_id = p_etab AND ent_acces_ouvert(c.user_id, p_etab)
       AND EXISTS (SELECT 1 FROM ent_affectation a
                    WHERE a.etablissement_id = p_etab AND a.eleve_id = c.eleve_id AND a.classe_id = p_classe
                      AND a.date_debut <= p_jour AND (a.date_fin IS NULL OR a.date_fin >= p_jour))
       AND (p_nature = 'classe' OR EXISTS (
              SELECT 1 FROM ent_mandat m
                JOIN ent_instance_siege s ON s.etablissement_id = m.etablissement_id AND s.id = m.siege_id
                JOIN ent_personne pm ON pm.etablissement_id = m.etablissement_id AND pm.id = m.personne_id
               WHERE m.etablissement_id = p_etab AND s.classe_id = p_classe AND pm.eleve_id = c.eleve_id
                 AND s.qualite IN ('titulaire', 'suppleant')
                 AND m.du <= p_jour
                 AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR p_jour < COALESCE(m.clos_le, m.au_prevu))))
    UNION
    SELECT s.prof_user_id, false
      FROM ent_service_enseignement s
      JOIN ent_classe k ON k.etablissement_id = s.etablissement_id AND k.id = s.classe_id AND k.annee_id = s.annee_id
     WHERE s.etablissement_id = p_etab AND s.classe_id = p_classe AND s.professeur_principal
       AND s.prof_user_id IS NOT NULL AND ent_acces_ouvert(s.prof_user_id, p_etab) AND s.etat IN ('ouvert', 'clos')
       AND (s.du IS NULL OR s.du <= p_jour) AND (s.au IS NULL OR s.au >= p_jour)
    UNION
    SELECT pe.user_id, false
      FROM ent_mission m
      JOIN ent_mission_type t ON t.id = m.type_id AND t.code IN ('professeur_principal', 'cpe_referent')
      JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id
      JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id
      JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
      JOIN ent_classe k ON k.etablissement_id = m.etablissement_id AND k.id = p_classe
     WHERE m.etablissement_id = p_etab AND pe.user_id IS NOT NULL AND ent_acces_ouvert(pe.user_id, p_etab)
       AND m.annule_le IS NULL
       AND m.du <= p_jour AND (m.au IS NULL OR m.au >= p_jour)
       AND ((p.nature = 'classe' AND p.cible_id = k.id)
            OR (t.code = 'cpe_referent' AND p.nature = 'niveau' AND p.cible_id = k.niveau_id))
$$;
