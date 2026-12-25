-- 6457 — Partage des données financières enfant par enfant (`04_DROITS_DES_PARENTS.md` §4, suite de 6456).
--
-- La case de partage est posée sur un lien, donc sur un enfant ; un compte, lui, peut porter les enfants de plusieurs unions.
-- Deux règles : à la préparation, les lignes d'un compte sont réparties en factures selon les adultes qui les lisent en
-- partage (`groupe_partage`, présentation seulement) ; à la lecture, un adulte en partage ne voit une facture que si tous les
-- enfants qu'elle porte lui sont partagés (protection, relue à chaque fois). Le payeur du compte voit tout, comme avant.
-- Aucune pièce émise n'est modifiée. Additive et rejouable.

ALTER TABLE public.ent_fac_facture ADD COLUMN IF NOT EXISTS groupe_partage TEXT;

-- Adultes en partage sur cet enfant pour ce compte, sous forme d'empreinte ; NULL s'il n'y en a aucun.
CREATE OR REPLACE FUNCTION public.ent_fin_groupe_partage(p_etab UUID, p_foyer UUID, p_eleve UUID) RETURNS text
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT md5(string_agg(DISTINCT v.personne_id::text, ',' ORDER BY v.personne_id::text))
      FROM public.ent_eleve_lien_finances v
     WHERE v.etablissement_id = p_etab AND v.foyer_id = p_foyer AND v.eleve_id = p_eleve AND NOT v.payeur;
$$;

-- Cet utilisateur, à qui le compte est ouvert en partage, peut-il lire cette facture ? Une ligne sans enfant (frais de
-- famille) n'est lisible que s'il a le partage de tous les enfants du compte.
CREATE OR REPLACE FUNCTION public.ent_fac_ouverte_en_partage(p_etab UUID, p_user UUID, p_facture UUID) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH f AS (
        SELECT x.id, x.foyer_id FROM public.ent_fac_facture x
         WHERE x.etablissement_id = p_etab AND x.id = p_facture AND x.statut <> 'brouillon'
    ), partages AS (
        SELECT v.eleve_id FROM public.ent_eleve_lien_finances v JOIN f ON f.foyer_id = v.foyer_id
         WHERE v.etablissement_id = p_etab AND v.user_id = p_user AND NOT v.payeur
    ), du_compte AS (
        SELECT v.eleve_id FROM public.ent_eleve_lien_finances v JOIN f ON f.foyer_id = v.foyer_id
         WHERE v.etablissement_id = p_etab AND v.payeur
        UNION
        SELECT l.eleve_id FROM public.ent_fac_ligne l
          JOIN public.ent_fac_facture y ON y.etablissement_id = l.etablissement_id AND y.id = l.facture_id
          JOIN f ON f.foyer_id = y.foyer_id
         WHERE l.etablissement_id = p_etab AND l.eleve_id IS NOT NULL
    ), lignes AS (
        SELECT l.eleve_id FROM public.ent_fac_ligne l JOIN f ON f.id = l.facture_id WHERE l.etablissement_id = p_etab
    )
    SELECT EXISTS (SELECT 1 FROM f) AND EXISTS (SELECT 1 FROM partages)
       AND NOT EXISTS (SELECT 1 FROM lignes WHERE eleve_id IS NOT NULL AND eleve_id NOT IN (SELECT eleve_id FROM partages))
       AND ((EXISTS (SELECT 1 FROM lignes) AND NOT EXISTS (SELECT 1 FROM lignes WHERE eleve_id IS NULL))
            OR NOT EXISTS (SELECT 1 FROM du_compte WHERE eleve_id NOT IN (SELECT eleve_id FROM partages)));
$$;
