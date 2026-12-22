-- Socle 32, lot ET2 — migration 2644 : espaces de cours (`32_BUREAUTIQUE.md` §6.4, §8.1 à §8.3, §24 ; ETR-100 à ETR-102,
-- ETR-108, ETR-109, ETR-140 à ETR-147 ; R-ET1, R-ET11, R-ET12, R-ET16 ; CET-01 à CET-05).
--
-- * `ent_espace` reçoit les réglages des espaces avec élèves (ouverture aux élèves, archivage, contributions, commentaires,
--   aide IA, ce que voit un élève arrivé en cours d'année) et le lien de reconduction vers l'espace de l'année précédente.
-- * Un cours (socle 5, `ent_cours`) a **au plus un espace** (CET-02 : deux professeurs, un seul espace) : index unique sur
--   l'ancrage ; l'ancrage et l'année sont rattachés par clés composites.
-- * `ent_espace_membres_a(établissement, espace, jour)` : **les membres effectifs à la date** (R-ET11) = membres calculés par
--   le cœur (professeurs : interventions actives du socle 6 ; élèves : public du cours à la date, socle 5) − exclusions
--   actives + membres ajoutés actifs. Rien n'est recopié (R-ET1, CET-01) : l'élève qui change de groupe sort de l'espace A et
--   entre dans B **à la date** ; le suppléant est animateur pendant la suppléance, le titulaire garde l'animation (CET-04).
--   Les élèves n'entrent qu'à partir de la date d'ouverture aux élèves choisie par l'animateur (ETR-101). Un espace archivé
--   garde ses membres de l'année : le calcul se fait à la fin de l'année au plus tard (lecture seule, §8.1).
-- * `ent_espace_membre_effectif` (vue de l'ET1) reste : membres **ajoutés** actifs seulement ; elle n'est plus la source de
--   lecture des droits (les commandes lisent la fonction ci-dessus).
-- Aucune table nouvelle (le gel d'élève est du lot ET6) : compteurs RLS et registre des tables inchangés.
-- Sans JSON, sans tableau, sans BYTEA. Additif, rejouable.

ALTER TABLE ent_espace
    ADD COLUMN IF NOT EXISTS ouvert_eleves_le DATE,
    ADD COLUMN IF NOT EXISTS archive_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS gel_contentieux_jusqu_au DATE,
    ADD COLUMN IF NOT EXISTS visibilite_arrivant TEXT NOT NULL DEFAULT 'depuis_rentree'
        CHECK (visibilite_arrivant IN ('depuis_rentree', 'depuis_arrivee')),
    ADD COLUMN IF NOT EXISTS contributions_eleves_ouvertes BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS commentaires_ouverts BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS ia_eleves TEXT NOT NULL DEFAULT 'fermee'
        CHECK (ia_eleves IN ('fermee', 'explication', 'redaction')),
    ADD COLUMN IF NOT EXISTS reconduit_de_espace_id UUID;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_annee_fk') THEN
        ALTER TABLE ent_espace ADD CONSTRAINT ent_espace_annee_fk FOREIGN KEY (annee_id, etablissement_id)
            REFERENCES ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_reconduit_fk') THEN
        ALTER TABLE ent_espace ADD CONSTRAINT ent_espace_reconduit_fk FOREIGN KEY (etablissement_id, reconduit_de_espace_id)
            REFERENCES ent_espace (etablissement_id, id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_ancrage_cours_fk') THEN
        ALTER TABLE ent_espace_ancrage ADD CONSTRAINT ent_espace_ancrage_cours_fk FOREIGN KEY (cours_id, etablissement_id)
            REFERENCES ent_cours (id, etablissement_id) ON DELETE RESTRICT;
    END IF;
    -- Un espace de cours a une année, un état « proposé » n'a pas encore de date d'ouverture aux élèves (ETR-100, ETR-101).
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_cours_annee_chk') THEN
        ALTER TABLE ent_espace ADD CONSTRAINT ent_espace_cours_annee_chk
            CHECK (type <> 'cours' OR annee_id IS NOT NULL) NOT VALID;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_propose_sans_ouverture_chk') THEN
        ALTER TABLE ent_espace ADD CONSTRAINT ent_espace_propose_sans_ouverture_chk
            CHECK (etat <> 'propose' OR ouvert_eleves_le IS NULL) NOT VALID;
    END IF;
END $$;

-- Un cours, un espace (CET-02).
CREATE UNIQUE INDEX IF NOT EXISTS ent_espace_ancrage_cours_uq
    ON ent_espace_ancrage (etablissement_id, cours_id) WHERE type = 'cours';

-- Lot ET3b : une classe, un espace ; une équipe, un espace (ancrages classe et équipe branchés).
CREATE UNIQUE INDEX IF NOT EXISTS ent_espace_ancrage_classe_uq
    ON ent_espace_ancrage (etablissement_id, classe_id) WHERE type = 'classe';
CREATE UNIQUE INDEX IF NOT EXISTS ent_espace_ancrage_equipe_uq
    ON ent_espace_ancrage (etablissement_id, equipe_id) WHERE type = 'equipe';
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_ancrage_classe_fk') THEN
        ALTER TABLE ent_espace_ancrage ADD CONSTRAINT ent_espace_ancrage_classe_fk
            FOREIGN KEY (classe_id) REFERENCES ent_classe (id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_espace_ancrage_equipe_fk') THEN
        ALTER TABLE ent_espace_ancrage ADD CONSTRAINT ent_espace_ancrage_equipe_fk
            FOREIGN KEY (etablissement_id, equipe_id) REFERENCES ent_equipe (etablissement_id, id) ON DELETE RESTRICT;
    END IF;
END $$;

-- Les espaces de groupe d'un espace de cours (liste « mes espaces », archivage qui suit le parent).
CREATE INDEX IF NOT EXISTS ent_espace_parent_idx
    ON ent_espace (etablissement_id, parent_espace_id) WHERE parent_espace_id IS NOT NULL;

-- Membres effectifs d'un espace à une date (R-ET11). `security invoker` : la RLS d'établissement du compte s'applique.
CREATE OR REPLACE FUNCTION ent_espace_membres_a(p_etab UUID, p_espace UUID, p_jour DATE)
RETURNS TABLE (personne_id UUID, role TEXT, origine TEXT)
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    WITH e AS (
        SELECT x.id, x.type, x.etat, x.parent_espace_id, x.ouvert_eleves_le, x.contributions_eleves_ouvertes,
               -- Un espace de groupe (lot ET3) a pour animateurs les professeurs du cours de son espace parent.
               COALESCE(a.cours_id, CASE WHEN x.type = 'groupe' THEN pa.cours_id END) AS cours_id,
               a.classe_id, a.equipe_id, y.date_fin AS fin_annee,
               -- Un espace archivé garde les membres de l'année : le calcul ne dépasse jamais la fin de l'année.
               CASE WHEN y.date_fin IS NOT NULL AND p_jour > y.date_fin THEN y.date_fin ELSE p_jour END AS jour_calcul
          FROM ent_espace x
          LEFT JOIN ent_espace_ancrage a ON a.etablissement_id = x.etablissement_id AND a.espace_id = x.id AND a.type IN ('cours', 'classe', 'equipe')
          LEFT JOIN ent_espace_ancrage pa ON pa.etablissement_id = x.etablissement_id AND pa.espace_id = x.parent_espace_id AND pa.type = 'cours'
          LEFT JOIN ent_annee_scolaire y ON y.id = x.annee_id AND y.etablissement_id = x.etablissement_id
         WHERE x.etablissement_id = p_etab AND x.id = p_espace AND x.etat <> 'efface'
    ),
    profs AS (
        SELECT pe.id AS personne_id,
               CASE i.nature WHEN 'assistant' THEN 'contributeur' ELSE 'animateur' END AS role
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.cours_id = e.cours_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_service_intervenant i ON i.etablissement_id = p_etab AND i.service_id = s.id AND i.annule_le IS NULL
           AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant', 'intervenant', 'assistant')
           AND i.du <= e.jour_calcul AND (i.au IS NULL OR i.au >= e.jour_calcul)
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = i.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type IN ('cours', 'groupe')
        UNION ALL
        -- Repli (comme `ent_prof_sur_cours`) : un service sans aucune intervention garde son titulaire de compte.
        SELECT pe.id, 'animateur'
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.cours_id = e.cours_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.user_id = s.prof_user_id AND pe.fusionnee_dans IS NULL
         WHERE e.type IN ('cours', 'groupe')
           AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant z WHERE z.etablissement_id = p_etab AND z.service_id = s.id)
    ),
    -- Lot ET3b : espace de classe = professeur principal animateur, autres professeurs de la classe contributeurs.
    profs_classe AS (
        SELECT pe.id AS personne_id, CASE WHEN s.professeur_principal THEN 'animateur' ELSE 'contributeur' END AS role
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.classe_id = e.classe_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.user_id = s.prof_user_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'classe'
           -- Même repli que `profs` : dès qu'une intervention existe, ce sont ses dates qui font foi (un professeur parti sort).
           AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant z WHERE z.etablissement_id = p_etab AND z.service_id = s.id)
        UNION ALL
        SELECT pe.id, CASE WHEN s.professeur_principal THEN 'animateur' ELSE 'contributeur' END
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.classe_id = e.classe_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_service_intervenant i ON i.etablissement_id = p_etab AND i.service_id = s.id AND i.annule_le IS NULL
           AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant', 'intervenant')
           AND i.du <= e.jour_calcul AND (i.au IS NULL OR i.au >= e.jour_calcul)
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = i.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'classe'
    ),
    eleves_classe AS (
        SELECT pe.id AS personne_id,
               CASE WHEN e.contributions_eleves_ouvertes THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM e
          JOIN ent_affectation af ON af.etablissement_id = p_etab AND af.classe_id = e.classe_id
           AND af.date_debut <= e.jour_calcul AND (af.date_fin IS NULL OR af.date_fin >= e.jour_calcul)
          -- Un élève sorti de l'établissement n'est plus membre, même si son affectation est restée ouverte (comme le public d'un cours).
          JOIN ent_eleve el ON el.etablissement_id = p_etab AND el.id = af.eleve_id
           AND (el.date_sortie IS NULL OR el.date_sortie > e.jour_calcul)
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.eleve_id = af.eleve_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'classe' AND e.etat IN ('ouvert', 'archive')
           AND e.ouvert_eleves_le IS NOT NULL AND e.ouvert_eleves_le <= p_jour
    ),
    -- Lot ET3b : espace d'équipe = coordinateurs animateurs, membres contributeurs ; jamais d'invité ni d'élève.
    membres_equipe AS (
        SELECT pe.id AS personne_id, CASE m.role_dans_equipe WHEN 'coordinateur' THEN 'animateur' ELSE 'contributeur' END AS role
          FROM e
          JOIN ent_equipe_membre m ON m.etablissement_id = p_etab AND m.equipe_id = e.equipe_id AND m.agent_id IS NOT NULL
           AND m.du <= e.jour_calcul AND (m.au IS NULL OR m.au >= e.jour_calcul)
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = m.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'equipe'
    ),
    eleves AS (
        SELECT pe.id AS personne_id,
               CASE WHEN e.contributions_eleves_ouvertes THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM e
          JOIN LATERAL ent_public_cours_jour(p_etab, e.jour_calcul, e.cours_id) pc ON true
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.eleve_id = pc.eleve_id AND pe.fusionnee_dans IS NULL
         -- Sans cours ancré, aucun élève (la fonction du socle 5 lit « aucun cours » comme « tous les cours »).
         WHERE e.type = 'cours' AND e.cours_id IS NOT NULL AND e.etat IN ('ouvert', 'archive')
           AND e.ouvert_eleves_le IS NOT NULL AND e.ouvert_eleves_le <= p_jour
    ),
    calcules AS (
        SELECT personne_id, role FROM profs
        UNION
        SELECT personne_id, role FROM eleves
        UNION
        SELECT personne_id, role FROM eleves_classe
        UNION
        SELECT personne_id, role FROM membres_equipe
    ),
    -- Une même personne ne figure qu'une fois, avec le rôle le plus fort.
    calcules_u AS (
        SELECT personne_id,
               CASE WHEN bool_or(role = 'animateur') THEN 'animateur' WHEN bool_or(role = 'contributeur') THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM (SELECT personne_id, role FROM calcules
                UNION ALL SELECT personne_id, role FROM profs_classe) t
         GROUP BY personne_id
    ),
    sans_exclus AS (
        SELECT c.personne_id, c.role, 'calculee'::text AS origine
          FROM calcules_u c
         WHERE NOT EXISTS (
                SELECT 1 FROM ent_espace_membre_exclu x
                 WHERE x.etablissement_id = p_etab AND x.espace_id = p_espace AND x.personne_id = c.personne_id
                   AND x.debut <= p_jour AND (x.fin IS NULL OR x.fin >= p_jour))
    ),
    ajoutes AS (
        SELECT m.personne_id, m.role, 'ajoutee'::text AS origine
          FROM e
          JOIN ent_espace_membre_ajoute m ON m.etablissement_id = p_etab AND m.espace_id = e.id AND m.retire_le IS NULL
           AND m.debut <= p_jour AND (m.fin IS NULL OR m.fin >= p_jour)
          LEFT JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = m.personne_id
         -- Un élève n'est dans un espace de groupe que tant qu'il est membre de l'espace de cours parent à la date (CET-01) :
         -- public du cours et non exclu du parent, ou ajouté nominativement au parent.
         WHERE e.type <> 'groupe' OR pe.eleve_id IS NULL
            OR EXISTS (
                SELECT 1 FROM ent_espace_membre_ajoute mp
                 WHERE mp.etablissement_id = p_etab AND mp.espace_id = e.parent_espace_id AND mp.personne_id = m.personne_id
                   AND mp.retire_le IS NULL AND mp.debut <= p_jour AND (mp.fin IS NULL OR mp.fin >= p_jour))
            OR (e.cours_id IS NOT NULL
                AND EXISTS (SELECT 1 FROM ent_public_cours_jour(p_etab, e.jour_calcul, e.cours_id, NULL, pe.eleve_id))
                AND NOT EXISTS (
                    SELECT 1 FROM ent_espace_membre_exclu xp
                     WHERE xp.etablissement_id = p_etab AND xp.espace_id = e.parent_espace_id AND xp.personne_id = m.personne_id
                       AND xp.debut <= p_jour AND (xp.fin IS NULL OR xp.fin >= p_jour)))
    )
    SELECT s.personne_id, s.role, s.origine FROM sans_exclus s
    UNION ALL
    SELECT a.personne_id, a.role, a.origine FROM ajoutes a
$$;

COMMENT ON FUNCTION ent_espace_membres_a(UUID, UUID, DATE) IS
    'Socle 32 ET2 : membres effectifs à la date = calculés (interventions du 6, public du cours du 5) − exclus + ajoutés (R-ET11).';
