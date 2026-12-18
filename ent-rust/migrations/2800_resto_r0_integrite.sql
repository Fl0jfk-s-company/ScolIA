-- 2800 — Socle 40, lot R0 : intégrité des tables de repas (RR-06, RR-08).
--
-- * clé `(etablissement_id, id)` sur les services, base des clés étrangères composites : un passage, une
--   grille ou une dispense ne peut plus désigner un service ou un élève d'un AUTRE établissement ;
-- * les grilles d'un même élève et d'un même service ne se chevauchent plus (contrainte d'exclusion) ;
--   les chevauchements existants sont résorbés avant la contrainte : à début égal les jours se
--   FUSIONNENT (union des masques, ce que lisait déjà `grille_couvre_jour`), sinon la grille la plus
--   ancienne est close la veille du début de la suivante.
-- Additive, sans table nouvelle (RLS inchangée). Règle 38 : en fin de tableau MIGRATIONS.

CREATE EXTENSION IF NOT EXISTS btree_gist;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_repas_activite_etab_id_uniq') THEN
        ALTER TABLE public.ent_repas_activite
            ADD CONSTRAINT ent_repas_activite_etab_id_uniq UNIQUE (etablissement_id, id);
    END IF;
END $$;

-- Résorption des chevauchements de grilles (AVANT les clés composites : une clé posée NOT VALID est tout de même
-- contrôlée à chaque mise à jour de ligne, donc la résorption ne doit pas dépendre de données héritées non validées).
DO $$
DECLARE
    n BIGINT;
    tour INT := 0;
BEGIN
    IF EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_eleve_grille_repas_sans_chevauchement') THEN
        RETURN;
    END IF;
    -- 1. Même début : les jours se fusionnent dans la grille la plus récente, les autres disparaissent.
    WITH rang AS (
        SELECT id, etablissement_id, eleve_id, activite_id, date_debut,
               row_number() OVER (PARTITION BY etablissement_id, eleve_id, activite_id, date_debut
                                  ORDER BY created_at DESC, id DESC) AS r,
               bool_or(lun) OVER w AS lun, bool_or(mar) OVER w AS mar, bool_or(mer) OVER w AS mer,
               bool_or(jeu) OVER w AS jeu, bool_or(ven) OVER w AS ven, bool_or(sam) OVER w AS sam,
               bool_or(dim) OVER w AS dim,
               CASE WHEN bool_or(date_fin IS NULL) OVER w THEN NULL ELSE max(date_fin) OVER w END AS fin
          FROM public.ent_eleve_grille_repas
        WINDOW w AS (PARTITION BY etablissement_id, eleve_id, activite_id, date_debut)
    ), gardees AS (
        SELECT * FROM rang WHERE r = 1
    )
    UPDATE public.ent_eleve_grille_repas g
       SET lun = k.lun, mar = k.mar, mer = k.mer, jeu = k.jeu, ven = k.ven, sam = k.sam, dim = k.dim,
           date_fin = k.fin
      FROM gardees k
     WHERE g.id = k.id;
    DELETE FROM public.ent_eleve_grille_repas g
     USING (SELECT id FROM (
                SELECT id, row_number() OVER (PARTITION BY etablissement_id, eleve_id, activite_id, date_debut
                                              ORDER BY created_at DESC, id DESC) AS r
                  FROM public.ent_eleve_grille_repas) x WHERE x.r > 1) a
     WHERE g.id = a.id;
    -- 2. Début différent : la plus ancienne est close la veille du début de la suivante.
    LOOP
        tour := tour + 1;
        UPDATE public.ent_eleve_grille_repas g
           SET date_fin = h.date_debut - 1
          FROM public.ent_eleve_grille_repas h
         WHERE g.etablissement_id = h.etablissement_id AND g.eleve_id = h.eleve_id AND g.activite_id = h.activite_id
           AND g.id <> h.id
           AND h.date_debut > g.date_debut
           AND h.date_debut <= COALESCE(g.date_fin, 'infinity'::date);
        GET DIAGNOSTICS n = ROW_COUNT;
        EXIT WHEN n = 0 OR tour >= 50;
    END LOOP;
    ALTER TABLE public.ent_eleve_grille_repas
        ADD CONSTRAINT ent_eleve_grille_repas_sans_chevauchement EXCLUDE USING gist (
            etablissement_id WITH =, eleve_id WITH =, activite_id WITH =,
            daterange(date_debut, date_fin, '[]') WITH &&);
END $$;

-- Clés étrangères composites. Posées NOT VALID puis validées : si des données héritées les violent, la
-- validation échoue en AVERTISSEMENT (la contrainte reste appliquée aux nouvelles écritures).
DO $$
DECLARE
    d RECORD;
BEGIN
    FOR d IN
        SELECT * FROM (VALUES
            ('ent_eleve_grille_repas',    'ent_eleve_grille_repas_activite_etab_fkey', 'activite_id', 'ent_repas_activite'),
            ('ent_eleve_grille_repas',    'ent_eleve_grille_repas_eleve_etab_fkey',   'eleve_id',    'ent_eleve'),
            ('ent_eleve_dispense_repas',  'ent_eleve_dispense_repas_activite_etab_fkey', 'activite_id', 'ent_repas_activite'),
            ('ent_eleve_dispense_repas',  'ent_eleve_dispense_repas_eleve_etab_fkey',    'eleve_id',    'ent_eleve'),
            ('ent_repas_passage',         'ent_repas_passage_activite_etab_fkey', 'activite_id', 'ent_repas_activite'),
            ('ent_repas_passage',         'ent_repas_passage_eleve_etab_fkey',    'eleve_id',    'ent_eleve')
        ) AS v(tbl, nom, col, cible)
    LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint
                        WHERE conname = d.nom AND conrelid = pg_catalog.to_regclass('public.' || d.tbl)) THEN
            EXECUTE pg_catalog.format(
                'ALTER TABLE public.%I ADD CONSTRAINT %I FOREIGN KEY (etablissement_id, %I)
                     REFERENCES public.%I (etablissement_id, id) NOT VALID',
                d.tbl, d.nom, d.col, d.cible);
            BEGIN
                EXECUTE pg_catalog.format('ALTER TABLE public.%I VALIDATE CONSTRAINT %I', d.tbl, d.nom);
            EXCEPTION WHEN foreign_key_violation THEN
                RAISE WARNING 'restauration R0 : %.% laissée non validée (données héritées à corriger)', d.tbl, d.nom;
            END;
        END IF;
    END LOOP;
END $$;
