-- Audit de sécurité du 2026-12-22 : constats 02-01, 03-02 et garde unique « responsable interdit ou sans autorité ».
--
-- 1. `ent_eleve_lien_famille` : lien actif dont la personne n'est visée par AUCUNE interdiction en cours (remise,
--    visite, contact avec l'élève, communication). `ent_eleve_lien_communicant` (480, 481) n'écarte que la communication
--    et reste la règle de la messagerie. `ent_eleve_lien_actif` reste la règle de l'argent (un payeur interdit garde ses
--    factures et ses mandats) et des écrans du personnel.
-- 2. `ent_eleve_lien_scolarite` : droit de lecture des notes et bulletins qu'un établissement peut laisser au titulaire
--    de l'autorité parentale visé par une interdiction. Fermé par défaut ; jamais sous interdiction de communication, ni
--    sous ordonnance de protection.
-- 3. Sorties : la santé d'un participant n'est ouverte à l'encadrement qu'après l'accord de la direction.

ALTER TABLE ent_etablissement_parametre
    ADD COLUMN IF NOT EXISTS restreint_lit_scolarite BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE ent_etablissement_parametre ADD COLUMN IF NOT EXISTS restreint_motif TEXT;
ALTER TABLE ent_etablissement_parametre ADD COLUMN IF NOT EXISTS restreint_par UUID;
ALTER TABLE ent_etablissement_parametre ADD COLUMN IF NOT EXISTS restreint_le TIMESTAMPTZ;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_etab_param_restreint_motif_chk') THEN
        ALTER TABLE ent_etablissement_parametre ADD CONSTRAINT ent_etab_param_restreint_motif_chk
            CHECK (NOT restreint_lit_scolarite
                   OR (restreint_motif IS NOT NULL AND char_length(btrim(restreint_motif)) BETWEEN 1 AND 300));
    END IF;
END $$;

-- Interdictions en cours qui visent la personne d'un lien : par sa fiche (chaîne de fusions comprise), ou par un simple
-- nom quand le lien a été créé après l'interdiction et que la direction ne l'a pas confirmé (D25, migration 481).
-- `p_maintenant` : instant relu (défaut : maintenant). `p_a_venir` : compte aussi une interdiction qui n'a pas commencé.
CREATE OR REPLACE FUNCTION ent_lien_interdictions(p_etab UUID, p_eleve UUID, p_lien UUID, p_personne UUID, p_cree TIMESTAMPTZ,
                                                  p_maintenant TIMESTAMPTZ DEFAULT now(), p_a_venir BOOLEAN DEFAULT false)
RETURNS TABLE (objet TEXT[], fondement TEXT)
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT i.objet, i.fondement
      FROM public.ent_eleve_interdiction i
     WHERE i.etablissement_id = p_etab AND i.eleve_id = p_eleve
       AND i.levee_le IS NULL
       AND (p_a_venir OR i.du <= public.ent_aujourdhui_etab(p_etab, p_maintenant))
       AND (i.au IS NULL OR i.au >= public.ent_aujourdhui_etab(p_etab, p_maintenant))
       AND ((i.personne_id IS NOT NULL
             AND i.personne_id IN (SELECT public.ent_internat_personne_chaine(p_etab, p_personne)))
            OR (i.personne_id IS NULL AND p_cree >= i.created_at
                AND NOT EXISTS (SELECT 1 FROM public.ent_msg_lien_decision v
                                 WHERE v.lien_id = p_lien AND v.interdiction_id = i.id AND v.decision = 'confirme')))
$$;

-- Définie sur la table (même critère que `ent_eleve_lien_actif`) et non sur la vue : les migrations 121 et 260 font
-- `DROP VIEW ent_eleve_lien_actif`, qu'une vue dépendante empêcherait à chaque rejeu.
CREATE OR REPLACE VIEW ent_eleve_lien_famille WITH (security_invoker = true) AS
SELECT l.*
FROM ent_eleve_lien l
JOIN ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at));

-- Lecture de la scolarité (notes, bulletins, identité de l'enfant) : `restreint` = lien visé par une interdiction, ouvert
-- par le seul réglage de l'établissement. Ces liens ne donnent aucun droit d'agir ni de localiser l'enfant.
-- `restreint` reste la première colonne : une colonne ajoutée à `ent_eleve_lien` s'ajoute alors à la fin, et la migration
-- se rejoue.
CREATE OR REPLACE VIEW ent_eleve_lien_scolarite WITH (security_invoker = true) AS
SELECT false AS restreint, f.*
FROM ent_eleve_lien_famille f
UNION ALL
SELECT true AS restreint, l.*
FROM ent_eleve_lien l
JOIN ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
JOIN ent_etablissement_parametre ep
  ON ep.etablissement_id = l.etablissement_id AND ep.restreint_lit_scolarite
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND l.autorite_parentale
  AND EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at))
  AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) i
                   WHERE 'communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection');

-- Lien famille à qui l'établissement peut écrire de lui-même : jamais une personne « ne pas solliciter » (D6).
CREATE OR REPLACE VIEW ent_eleve_lien_famille_sollicitable WITH (security_invoker = true) AS
SELECT f.*
FROM ent_eleve_lien_famille f
WHERE NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                   WHERE nps.etablissement_id = f.etablissement_id AND nps.personne_id = f.personne_id
                     AND nps.ne_pas_solliciter);

-- Droits de la défense : le représentant légal d'un mineur est partie à la procédure disciplinaire. Il y accède malgré une
-- interdiction de remise, de visite ou de contact ; jamais sous interdiction de communication ni ordonnance de protection.
CREATE OR REPLACE VIEW ent_eleve_lien_defense WITH (security_invoker = true) AS
SELECT l.*
FROM ent_eleve_lien l
JOIN ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) i
                   WHERE 'communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection');

-- Santé (720, 721) et suivi psychologique (2720, qui appelle la même fonction) : la règle ne lisait que les interdictions
-- rattachées à une fiche. Une interdiction posée sur un simple nom ferme maintenant aussi les liens créés ensuite et non
-- confirmés. La fermeture dès la pose, avant même le premier jour, reste.
CREATE OR REPLACE FUNCTION public.ent_san_famille_autorisee(p_etab UUID, p_compte UUID, p_eleve UUID)
RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (
           SELECT 1 FROM public.ent_eleve_lien_actif l
            WHERE l.etablissement_id = p_etab AND l.user_id = p_compte AND l.eleve_id = p_eleve
              AND (CASE WHEN public.ent_internat_eleve_majeur(p_etab, p_eleve, public.ent_aujourdhui_etab(p_etab))
                        THEN EXISTS (SELECT 1 FROM public.ent_san_acces_majeur m
                                      WHERE m.etablissement_id = p_etab AND m.eleve_id = p_eleve
                                        AND m.user_id = p_compte AND m.revoque_le IS NULL)
                        ELSE l.autorite_parentale END)
              AND NOT EXISTS (SELECT 1 FROM public.ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id,
                                                                          l.created_at, now(), true)))
$$;

-- Dossiers de réinscription déjà préparés : l'adresse d'un responsable y était recopiée et restait lisible après sa
-- protection. Elle se relit désormais sur la fiche de la personne : les copies sont effacées.
UPDATE ent_inscription_responsable r
   SET adresse = NULL
  FROM ent_inscription_dossier d
 WHERE d.etablissement_id = r.etablissement_id AND d.id = r.dossier_id
   AND d.nature = 'reinscription' AND r.personne_id IS NOT NULL AND r.adresse IS NOT NULL;

-- Santé des sorties : `true` = la direction (ou une personne habilitée à gérer les participants de l'établissement) a
-- accepté cette classe, ce groupe ou cet élève. Le porteur seul écrit `false` ; la validation du dossier remet `true`.
-- Reprise, à la création des colonnes seulement : une sortie déjà validée garde ses élèves acceptés ; un brouillon, une
-- sortie soumise ou renvoyée avant toute validation attend l'accord de la direction. Ensuite, défaut fermé.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                    WHERE table_schema = 'public' AND table_name = 'ent_sortie_participant' AND column_name = 'valide_direction') THEN
        ALTER TABLE ent_sortie_public ADD COLUMN valide_direction BOOLEAN NOT NULL DEFAULT true;
        ALTER TABLE ent_sortie_participant ADD COLUMN valide_direction BOOLEAN NOT NULL DEFAULT true;
        UPDATE ent_sortie_public x SET valide_direction = false
          FROM ent_sortie s
         WHERE s.etablissement_id = x.etablissement_id AND s.id = x.sortie_id
           AND (s.etat IN ('brouillon', 'soumise') OR (s.etat = 'a_completer' AND s.etat_retour = 'soumise'));
        UPDATE ent_sortie_participant x SET valide_direction = false
          FROM ent_sortie s
         WHERE s.etablissement_id = x.etablissement_id AND s.id = x.sortie_id
           AND (s.etat IN ('brouillon', 'soumise') OR (s.etat = 'a_completer' AND s.etat_retour = 'soumise'));
    END IF;
END $$;
ALTER TABLE ent_sortie_public ALTER COLUMN valide_direction SET DEFAULT false;
ALTER TABLE ent_sortie_participant ALTER COLUMN valide_direction SET DEFAULT false;
