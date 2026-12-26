-- Interdiction de communication posée sur un nom sans fiche (protection de l'enfant). La règle 480/481 ne fermait que
-- les liens créés après elle : un responsable déjà rattaché et portant ce nom continuait de recevoir les factures et
-- les messages. En cas de doute on bloque : le lien sort de tous les envois et figure dans « Liens à vérifier », d'où
-- la direction le confirme (la personne n'est pas visée) ou le maintient inactif.

-- Le libellé peut-il désigner cette personne ? Oui si chaque mot du libellé (civilité écartée) est un de ses prénoms
-- ou noms (« Dupont », « M. Dupont », « Jean »), ou si le libellé contient à la fois son nom et son prénom.
CREATE OR REPLACE FUNCTION public.ent_libelle_designe(p_libelle TEXT, p_etab UUID, p_personne UUID)
RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH mots AS (
        SELECT COALESCE(array_agg(m) FILTER (WHERE m <> ALL (ARRAY['m', 'mr', 'mme', 'mlle', 'monsieur', 'madame',
                                                                     'mademoiselle', 'de', 'du', 'des', 'la', 'le', 'l', 'd'])),
                        '{}') AS v
          FROM regexp_split_to_table(lower(public.ent_unaccent(COALESCE(p_libelle, ''))), '[^a-z0-9]+') AS m
         WHERE m <> ''
    ), personne AS (
        SELECT array_remove(regexp_split_to_array(lower(public.ent_unaccent(COALESCE(p.nom, ''))), '[^a-z0-9]+'), '') AS noms,
               array_remove(regexp_split_to_array(lower(public.ent_unaccent(COALESCE(p.prenom, ''))), '[^a-z0-9]+'), '') AS prenoms
          FROM public.ent_personne p
         WHERE p.etablissement_id = p_etab AND p.id = p_personne
    )
    SELECT EXISTS (
        SELECT 1 FROM mots, personne
         WHERE cardinality(mots.v) > 0
           AND (mots.v <@ (personne.noms || personne.prenoms)
                OR (cardinality(personne.noms) > 0 AND cardinality(personne.prenoms) > 0
                    AND personne.noms <@ mots.v AND personne.prenoms <@ mots.v)))
$$;

CREATE OR REPLACE FUNCTION public.ent_lien_interdictions(p_etab UUID, p_eleve UUID, p_lien UUID, p_personne UUID, p_cree TIMESTAMPTZ,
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
            OR (i.personne_id IS NULL
                AND (p_cree >= i.created_at
                     OR (('communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection')
                         AND public.ent_libelle_designe(i.personne_libelle, p_etab, p_personne)))
                AND NOT EXISTS (SELECT 1 FROM public.ent_msg_lien_decision v
                                 WHERE v.lien_id = p_lien AND v.interdiction_id = i.id AND v.decision = 'confirme')))
$$;

CREATE OR REPLACE VIEW public.ent_eleve_lien_communicant WITH (security_invoker = true) AS
SELECT l.*
FROM public.ent_eleve_lien l
JOIN public.ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= public.ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= public.ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND NOT EXISTS (
    SELECT 1
      FROM public.ent_eleve_interdiction i
     WHERE i.etablissement_id = l.etablissement_id
       AND i.eleve_id = l.eleve_id
       AND i.levee_le IS NULL
       AND 'communication' = ANY (i.objet)
       AND i.du <= public.ent_aujourdhui_etab(l.etablissement_id)
       AND (i.au IS NULL OR i.au >= public.ent_aujourdhui_etab(l.etablissement_id))
       AND ((i.personne_id IS NOT NULL
             AND (i.personne_id = l.personne_id
                  OR i.personne_id IN (SELECT s.id FROM public.ent_personne s
                                        WHERE s.etablissement_id = l.etablissement_id
                                          AND s.fusionnee_dans = l.personne_id)))
            -- D25 : interdiction par libellé, lien créé après elle ou dont la personne porte ce nom, pas confirmé.
            OR (i.personne_id IS NULL
                AND (l.created_at >= i.created_at
                     OR public.ent_libelle_designe(i.personne_libelle, l.etablissement_id, l.personne_id))
                AND NOT EXISTS (SELECT 1 FROM public.ent_msg_lien_decision v
                                 WHERE v.lien_id = l.id AND v.interdiction_id = i.id
                                   AND v.decision = 'confirme'))));
