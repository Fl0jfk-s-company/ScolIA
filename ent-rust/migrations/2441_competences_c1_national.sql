-- 2441 — Socle 22, lot C1 : référentiel NATIONAL des compétences (`22_COMPETENCES.md` §21, §7.2, §5 : R-C01, R-C02, R-C03,
-- R-C07, R-C12). Données de référence fournies par ScolIA, versionnées, **jamais modifiables par un établissement** (R-C2) :
-- les tables n'ont pas d'`etablissement_id` et un déclencheur refuse toute modification par l'application après le semis.
-- Les codes des composantes sont des codes INTERNES ScolIA (les codes de la spécification LSU ne sont pas vérifiés, CD8) ;
-- les libellés officiels viennent du Code de l'éducation (D. 122-1, D. 122-3, D. 311-7). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ref_cmp_version (
    id UUID PRIMARY KEY,
    code TEXT NOT NULL UNIQUE CHECK (code IN ('socle_commun', 'cecrl', 'lsl')),
    libelle TEXT NOT NULL,
    texte_source TEXT NOT NULL,
    valable_du DATE NOT NULL,
    valable_au DATE,
    CHECK (valable_au IS NULL OR valable_au >= valable_du)
);

CREATE TABLE IF NOT EXISTS public.ref_cmp_composante (
    id UUID PRIMARY KEY,
    version_id UUID NOT NULL REFERENCES public.ref_cmp_version (id),
    code TEXT NOT NULL CHECK (code IN ('fra', 'lve', 'msi', 'arc', 'd2', 'd3', 'd4', 'd5')),
    domaine SMALLINT NOT NULL CHECK (domaine BETWEEN 1 AND 5),
    libelle_officiel TEXT NOT NULL,
    ordre SMALLINT NOT NULL,
    UNIQUE (version_id, code),
    UNIQUE (version_id, ordre)
);

CREATE TABLE IF NOT EXISTS public.ref_cmp_echelle (
    id UUID PRIMARY KEY,
    code TEXT NOT NULL UNIQUE CHECK (code IN ('maitrise_socle', 'maitrise', 'atteinte', 'cecrl', 'lsl', 'acquis')),
    libelle TEXT NOT NULL,
    modifiable BOOLEAN NOT NULL DEFAULT false
);

CREATE TABLE IF NOT EXISTS public.ref_cmp_echelle_niveau (
    id UUID PRIMARY KEY,
    echelle_id UUID NOT NULL REFERENCES public.ref_cmp_echelle (id),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 6),
    code TEXT NOT NULL,
    libelle TEXT NOT NULL,
    -- Équivalence de maîtrise (rang 1 à 4) : sert SEULEMENT à proposer une synthèse, jamais affichée comme une note (§7.2).
    equivalent_maitrise SMALLINT CHECK (equivalent_maitrise IS NULL OR equivalent_maitrise BETWEEN 1 AND 4),
    UNIQUE (echelle_id, rang),
    UNIQUE (echelle_id, code)
);

CREATE TABLE IF NOT EXISTS public.ref_cmp_attestation_type (
    id UUID PRIMARY KEY,
    code TEXT NOT NULL UNIQUE CHECK (code IN ('assn', 'assr1', 'assr2', 'aer', 'psc', 'pix')),
    libelle TEXT NOT NULL,
    niveau_habituel TEXT NOT NULL,
    source_texte TEXT NOT NULL
);

-- ── Semis (idempotent, identifiants fixes pour que deux rejeux donnent le même état) ──────────────────────────────────
INSERT INTO public.ref_cmp_version (id, code, libelle, texte_source, valable_du) VALUES
    ('7a1c0001-0000-4000-8000-000000000001', 'socle_commun', 'Socle commun de connaissances, de compétences et de culture',
     'Code de l''éducation, art. D. 122-1, D. 122-3 et D. 311-7', DATE '2016-09-01'),
    ('7a1c0001-0000-4000-8000-000000000002', 'cecrl', 'Cadre européen commun de référence pour les langues',
     'Cadre européen commun de référence pour les langues (Conseil de l''Europe)', DATE '2016-09-01'),
    ('7a1c0001-0000-4000-8000-000000000003', 'lsl', 'Livret scolaire du lycée : positionnement des compétences',
     'Livret scolaire du lycée général, technologique et professionnel', DATE '2016-09-01')
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_cmp_composante (id, version_id, code, domaine, libelle_officiel, ordre)
SELECT c.id::uuid, v.id, c.code, c.domaine, c.libelle, c.ordre
  FROM public.ref_cmp_version v,
       (VALUES
         ('7a1c0002-0000-4000-8000-000000000001', 'fra', 1, 'Langue française à l''oral et à l''écrit', 1),
         ('7a1c0002-0000-4000-8000-000000000002', 'lve', 1, 'Langues étrangères et, le cas échéant, régionales', 2),
         ('7a1c0002-0000-4000-8000-000000000003', 'msi', 1, 'Langages mathématiques, scientifiques et informatiques', 3),
         ('7a1c0002-0000-4000-8000-000000000004', 'arc', 1, 'Langages des arts et du corps', 4),
         ('7a1c0002-0000-4000-8000-000000000005', 'd2', 2, 'Méthodes et outils pour apprendre', 5),
         ('7a1c0002-0000-4000-8000-000000000006', 'd3', 3, 'Formation de la personne et du citoyen', 6),
         ('7a1c0002-0000-4000-8000-000000000007', 'd4', 4, 'Systèmes naturels et systèmes techniques', 7),
         ('7a1c0002-0000-4000-8000-000000000008', 'd5', 5, 'Représentations du monde et activité humaine', 8)
       ) AS c(id, code, domaine, libelle, ordre)
 WHERE v.code = 'socle_commun'
ON CONFLICT DO NOTHING;

INSERT INTO public.ref_cmp_echelle (id, code, libelle, modifiable) VALUES
    ('7a1c0003-0000-4000-8000-000000000001', 'maitrise_socle', 'Maîtrise du socle (fin de cycle)', false),
    ('7a1c0003-0000-4000-8000-000000000002', 'maitrise', 'Maîtrise (positionnement)', false),
    ('7a1c0003-0000-4000-8000-000000000003', 'atteinte', 'Atteinte', false),
    ('7a1c0003-0000-4000-8000-000000000004', 'cecrl', 'CECRL (langues vivantes)', false),
    ('7a1c0003-0000-4000-8000-000000000005', 'lsl', 'Livret scolaire du lycée', false),
    ('7a1c0003-0000-4000-8000-000000000006', 'acquis', 'Acquis / non acquis', false)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_cmp_echelle_niveau (id, echelle_id, rang, code, libelle, equivalent_maitrise)
SELECT gen_random_uuid(), e.id, n.rang, n.code, n.libelle, n.equiv
  FROM public.ref_cmp_echelle e
  JOIN (VALUES
    ('maitrise_socle', 1, 'insuffisante', 'Maîtrise insuffisante', 1),
    ('maitrise_socle', 2, 'fragile', 'Maîtrise fragile', 2),
    ('maitrise_socle', 3, 'satisfaisante', 'Maîtrise satisfaisante', 3),
    ('maitrise_socle', 4, 'tres_bonne', 'Très bonne maîtrise', 4),
    ('maitrise', 1, 'insuffisante', 'Maîtrise insuffisante', 1),
    ('maitrise', 2, 'fragile', 'Maîtrise fragile', 2),
    ('maitrise', 3, 'satisfaisante', 'Maîtrise satisfaisante', 3),
    ('maitrise', 4, 'tres_bonne', 'Très bonne maîtrise', 4),
    ('atteinte', 1, 'non_atteint', 'Non atteint', 1),
    ('atteinte', 2, 'partiellement_atteint', 'Partiellement atteint', 2),
    ('atteinte', 3, 'atteint', 'Atteint', 3),
    ('atteinte', 4, 'depasse', 'Dépassé', 4),
    ('cecrl', 1, 'pre_a1', 'Pré-A1', NULL),
    ('cecrl', 2, 'a1', 'A1', NULL),
    ('cecrl', 3, 'a2', 'A2', NULL),
    ('cecrl', 4, 'b1', 'B1', NULL),
    ('cecrl', 5, 'b2', 'B2', NULL),
    ('cecrl', 6, 'c1', 'C1', NULL),
    ('lsl', 1, 'non_maitrisees', 'Compétences non maîtrisées', 1),
    ('lsl', 2, 'insuffisamment_maitrisees', 'Compétences insuffisamment maîtrisées', 2),
    ('lsl', 3, 'maitrisees', 'Compétences maîtrisées', 3),
    ('lsl', 4, 'bien_maitrisees', 'Compétences bien maîtrisées', 4),
    ('acquis', 1, 'non_acquis', 'Non acquis', NULL),
    ('acquis', 2, 'acquis', 'Acquis', NULL)
  ) AS n(echelle, rang, code, libelle, equiv) ON n.echelle = e.code
ON CONFLICT DO NOTHING;

INSERT INTO public.ref_cmp_attestation_type (id, code, libelle, niveau_habituel, source_texte) VALUES
    ('7a1c0004-0000-4000-8000-000000000001', 'assn', 'Attestation scolaire du savoir-nager', 'cycle 3',
     'Arrêté du 31 décembre 2015, art. 7 (modifié en 2024)'),
    ('7a1c0004-0000-4000-8000-000000000002', 'assr1', 'Attestation scolaire de sécurité routière, premier niveau', '5e',
     'Arrêté du 31 décembre 2015, art. 7'),
    ('7a1c0004-0000-4000-8000-000000000003', 'assr2', 'Attestation scolaire de sécurité routière, second niveau', '3e',
     'Arrêté du 31 décembre 2015, art. 7'),
    ('7a1c0004-0000-4000-8000-000000000004', 'aer', 'Attestation de première éducation à la route', 'cycle 2 et 3',
     'Arrêté du 31 décembre 2015, art. 7'),
    ('7a1c0004-0000-4000-8000-000000000005', 'psc', 'Prévention et secours civiques de niveau 1', 'cycle 4',
     'Arrêté du 31 décembre 2015, art. 7'),
    ('7a1c0004-0000-4000-8000-000000000006', 'pix', 'Certification des compétences numériques (Pix)', '3e et terminale',
     'Arrêté du 30 août 2019, art. 4')
ON CONFLICT (code) DO NOTHING;

-- ── Lecture seule pour l'application ──────────────────────────────────────────────────────────────────────────────────
-- Le semis ci-dessus est un `INSERT … ON CONFLICT DO NOTHING` : il ne modifie jamais une ligne existante. Une fois posé,
-- le référentiel national ne se modifie ni ne s'efface (R-C2) : un établissement ne le réécrit pas. Un changement de
-- référentiel (nouvelle version officielle) se fait par une migration qui ajoute une version, jamais par un UPDATE.
CREATE OR REPLACE FUNCTION public.ref_cmp_lecture_seule() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : référentiel national en lecture seule (22, R-C2)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ref_cmp_version', 'ref_cmp_composante', 'ref_cmp_echelle', 'ref_cmp_echelle_niveau', 'ref_cmp_attestation_type'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_lecture_seule', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ref_cmp_lecture_seule()', t || '_lecture_seule', t);
    END LOOP;
END $$;
