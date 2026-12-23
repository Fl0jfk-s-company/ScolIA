-- 6455 — Droits des parents, lien par lien et rubrique par rubrique (`docs/socles/04_DROITS_DES_PARENTS.md`, D-342).
--
-- Tout est ouvert par défaut ; la table ne garde que les écarts. Un responsable visé par une interdiction en cours n'a rien,
-- sauf une rubrique rouverte APRÈS la prise d'effet de la dernière interdiction : une nouvelle interdiction referme donc tout. Jamais sous
-- interdiction de communication, sous ordonnance de protection, ni sans autorité parentale.
-- L'argent n'est pas une rubrique : il suit le payeur. Additive et rejouable (après 6437).

CREATE TABLE IF NOT EXISTS public.ent_eleve_lien_droit (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lien_id UUID NOT NULL,
    droit_code TEXT NOT NULL CHECK (droit_code IN ('notes', 'vie_scolaire', 'emploi_du_temps', 'cahier', 'messagerie',
                                                   'annonces', 'rendez_vous', 'documents', 'activites')),
    -- Réglage hors interdiction. Toujours vrai pour `notes` et `vie_scolaire`, portées par les colonnes `peut_*` du lien.
    accorde BOOLEAN NOT NULL DEFAULT true,
    -- Choix fait pendant une interdiction, et son heure réelle : il ne vaut que s'il suit la dernière interdiction, et la
    -- levée rend le réglage d'avant.
    sous_interdiction BOOLEAN,
    sous_interdiction_le TIMESTAMPTZ,
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_eleve_lien_droit_interdiction_chk CHECK ((sous_interdiction IS NULL) = (sous_interdiction_le IS NULL)),
    CONSTRAINT ent_eleve_lien_droit_uq UNIQUE (etablissement_id, lien_id, droit_code),
    CONSTRAINT ent_eleve_lien_droit_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_eleve_lien (etablissement_id, id) ON DELETE CASCADE
);
SELECT public.ent_rls_poser(ARRAY['ent_eleve_lien_droit']);

-- La rubrique est-elle ouverte à ce lien, à l'instant relu ? `p_defaut` : colonne `peut_*` du lien pour les notes et la vie
-- scolaire, `true` ailleurs. Les critères d'une interdiction en cours sont ceux de `ent_lien_interdictions` (6437), qui ne
-- rend pas sa date de pose : le nombre de lignes est comparé, et la rubrique se ferme si les deux divergeaient un jour.
CREATE OR REPLACE FUNCTION public.ent_lien_rubrique_ouverte(p_etab UUID, p_eleve UUID, p_lien UUID, p_personne UUID,
                                                            p_cree TIMESTAMPTZ, p_autorite BOOLEAN, p_code TEXT,
                                                            p_defaut BOOLEAN, p_maintenant TIMESTAMPTZ DEFAULT now())
RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH visees AS (
        SELECT i.objet, i.fondement FROM public.ent_lien_interdictions(p_etab, p_eleve, p_lien, p_personne, p_cree, p_maintenant) i
    ), posees AS (
        -- Prise d'effet : l'heure de pose, ou le début du premier jour si l'interdiction ne court que plus tard.
        SELECT greatest(i.created_at, i.du::timestamp AT TIME ZONE COALESCE(
                   (SELECT ep.fuseau FROM public.ent_etablissement_parametre ep WHERE ep.etablissement_id = p_etab),
                   'Europe/Paris')) AS effet
          FROM public.ent_eleve_interdiction i
         WHERE i.etablissement_id = p_etab AND i.eleve_id = p_eleve AND i.levee_le IS NULL
           AND i.du <= public.ent_aujourdhui_etab(p_etab, p_maintenant)
           AND (i.au IS NULL OR i.au >= public.ent_aujourdhui_etab(p_etab, p_maintenant))
           AND ((i.personne_id IS NOT NULL
                 AND i.personne_id IN (SELECT public.ent_internat_personne_chaine(p_etab, p_personne)))
                OR (i.personne_id IS NULL AND p_cree >= i.created_at
                    AND NOT EXISTS (SELECT 1 FROM public.ent_msg_lien_decision v
                                     WHERE v.lien_id = p_lien AND v.interdiction_id = i.id AND v.decision = 'confirme')))
    ), droit AS (
        SELECT d.accorde, d.sous_interdiction, d.sous_interdiction_le FROM public.ent_eleve_lien_droit d
         WHERE d.etablissement_id = p_etab AND d.lien_id = p_lien AND d.droit_code = p_code
    )
    SELECT CASE
        WHEN NOT EXISTS (SELECT 1 FROM visees) THEN p_defaut AND COALESCE((SELECT accorde FROM droit), true)
        WHEN NOT p_autorite
          OR EXISTS (SELECT 1 FROM visees WHERE 'communication' = ANY (objet) OR fondement = 'ordonnance_protection')
          OR (SELECT count(*) FROM visees) <> (SELECT count(*) FROM posees) THEN false
        WHEN EXISTS (SELECT 1 FROM droit WHERE sous_interdiction_le > (SELECT max(effet) FROM posees))
             THEN (SELECT sous_interdiction FROM droit)
        -- Réglage général de l'établissement (6437), pour les notes seulement ; le choix fait pour ce parent l'emporte.
        ELSE p_defaut AND p_code = 'notes'
             AND EXISTS (SELECT 1 FROM public.ent_etablissement_parametre ep
                          WHERE ep.etablissement_id = p_etab AND ep.restreint_lit_scolarite)
    END
$$;

-- Une ligne par lien actif et par rubrique OUVERTE. `restreint` : lien visé par une interdiction, rubrique rouverte ; il lit,
-- il n'agit pas. Toujours filtrer sur `rubrique`. Définie sur la table et non sur `ent_eleve_lien_actif` (voir 6437).
CREATE OR REPLACE VIEW public.ent_eleve_lien_rubrique WITH (security_invoker = true) AS
SELECT c.rubrique,
       EXISTS (SELECT 1 FROM public.ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at)) AS restreint,
       l.*
FROM public.ent_eleve_lien l
JOIN public.ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
CROSS JOIN (VALUES ('notes'), ('vie_scolaire'), ('emploi_du_temps'), ('cahier'), ('messagerie'), ('annonces'),
                   ('rendez_vous'), ('documents'), ('activites')) AS c (rubrique)
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= public.ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= public.ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND public.ent_lien_rubrique_ouverte(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at, l.autorite_parentale,
                                       c.rubrique,
                                       CASE c.rubrique WHEN 'notes' THEN l.peut_voir_notes
                                                       WHEN 'vie_scolaire' THEN l.peut_voir_vs ELSE true END);

-- Raccourcis des rubriques où l'on écrit à la personne. `_sollicitable` : sans les personnes « ne pas solliciter » (D6),
-- à qui l'établissement n'écrit pas de lui-même.
CREATE OR REPLACE VIEW public.ent_eleve_lien_messagerie WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'messagerie';
CREATE OR REPLACE VIEW public.ent_eleve_lien_messagerie_sollicitable WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'messagerie'
   AND NOT EXISTS (SELECT 1 FROM public.ent_personne_reserve nps
                    WHERE nps.etablissement_id = r.etablissement_id AND nps.personne_id = r.personne_id
                      AND nps.ne_pas_solliciter);
CREATE OR REPLACE VIEW public.ent_eleve_lien_annonces WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'annonces';
CREATE OR REPLACE VIEW public.ent_eleve_lien_annonces_sollicitable WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'annonces'
   AND NOT EXISTS (SELECT 1 FROM public.ent_personne_reserve nps
                    WHERE nps.etablissement_id = r.etablissement_id AND nps.personne_id = r.personne_id
                      AND nps.ne_pas_solliciter);
CREATE OR REPLACE VIEW public.ent_eleve_lien_rendez_vous WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'rendez_vous'
   AND NOT EXISTS (SELECT 1 FROM public.ent_personne_reserve nps
                    WHERE nps.etablissement_id = r.etablissement_id AND nps.personne_id = r.personne_id
                      AND nps.ne_pas_solliciter);
CREATE OR REPLACE VIEW public.ent_eleve_lien_documents WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'documents';
CREATE OR REPLACE VIEW public.ent_eleve_lien_activites WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'activites';
CREATE OR REPLACE VIEW public.ent_eleve_lien_activites_sollicitable WITH (security_invoker = true) AS
SELECT r.* FROM public.ent_eleve_lien_rubrique r WHERE r.rubrique = 'activites'
   AND NOT EXISTS (SELECT 1 FROM public.ent_personne_reserve nps
                    WHERE nps.etablissement_id = r.etablissement_id AND nps.personne_id = r.personne_id
                      AND nps.ne_pas_solliciter);
