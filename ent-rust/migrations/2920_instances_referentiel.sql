-- 2920 — Socle 46 (instances et vie démocratique), lot DEM0 : référentiel GLOBAL des types d'instances.
-- (`46_INSTANCES.md` §8.1, §22, §24.2 ; plage 2920–2939). Données de référence fournies par ScolIA, versionnées,
-- jamais modifiables par un établissement : pas d'`etablissement_id`, déclencheur de lecture seule après le semis.
-- Chaque type porte `verifie` : `true` seulement si la règle vient d'un texte lu (§5, statut [V]) ; sinon `false`
-- et les règles non vérifiées sont `NULL` ou `non_defini` : le code ne déduit jamais une règle absente (§5.10, [NV]).
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ref_instance_type (
    id UUID PRIMARY KEY,
    code TEXT NOT NULL UNIQUE CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    regime TEXT NOT NULL CHECK (regime IN ('public', 'prive_contrat', 'organisme')),
    libelle TEXT NOT NULL,
    duree_mandat_mois INTEGER CHECK (duree_mandat_mois IS NULL OR duree_mandat_mois BETWEEN 1 AND 120),
    publicite TEXT NOT NULL CHECK (publicite IN ('non_publique', 'publique')),
    source_ref TEXT NOT NULL,
    verifie BOOLEAN NOT NULL DEFAULT false,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    du DATE NOT NULL DEFAULT DATE '2026-11-11',
    au DATE,
    CHECK (au IS NULL OR au >= du)
);

CREATE TABLE IF NOT EXISTS public.ref_instance_college (
    id UUID PRIMARY KEY,
    type_id UUID NOT NULL REFERENCES public.ref_instance_type (id),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL,
    voix TEXT NOT NULL CHECK (voix IN ('deliberative', 'consultative')),
    ordre SMALLINT NOT NULL,
    UNIQUE (type_id, code),
    UNIQUE (type_id, ordre)
);

CREATE TABLE IF NOT EXISTS public.ref_instance_regle (
    type_id UUID PRIMARY KEY REFERENCES public.ref_instance_type (id),
    quorum_mode TEXT NOT NULL CHECK (quorum_mode IN ('majorite_en_exercice', 'tiers', 'aucun', 'non_defini')),
    delai_convocation_jours INTEGER CHECK (delai_convocation_jours IS NULL OR delai_convocation_jours BETWEEN 0 AND 60),
    delai_urgence_jours INTEGER CHECK (delai_urgence_jours IS NULL OR delai_urgence_jours BETWEEN 0 AND 60),
    seconde_conv_min_jours INTEGER CHECK (seconde_conv_min_jours IS NULL OR seconde_conv_min_jours >= 0),
    seconde_conv_max_jours INTEGER,
    seances_min_par_an INTEGER CHECK (seances_min_par_an IS NULL OR seances_min_par_an BETWEEN 0 AND 52),
    procurations_max INTEGER CHECK (procurations_max IS NULL OR procurations_max BETWEEN 0 AND 10),
    vote_secret_sur_demande BOOLEAN,
    voix_preponderante_president BOOLEAN,
    distance_autorisee BOOLEAN,
    CHECK (seconde_conv_max_jours IS NULL OR seconde_conv_max_jours >= COALESCE(seconde_conv_min_jours, 0))
);

CREATE TABLE IF NOT EXISTS public.ref_scrutin_mode (
    code TEXT PRIMARY KEY,
    libelle TEXT NOT NULL
);

-- ── Semis (identifiants fixes, idempotent) ────────────────────────────────────────────────────────────────────────
INSERT INTO public.ref_instance_type (id, code, regime, libelle, duree_mandat_mois, publicite, source_ref, verifie) VALUES
    ('46a00001-0000-4000-8000-000000000001', 'ca', 'public', 'Conseil d''administration de l''EPLE', 12, 'non_publique',
     'Code de l''éducation, R421-14, R421-16, R421-25, R421-29', true),
    ('46a00001-0000-4000-8000-000000000002', 'commission_permanente', 'public', 'Commission permanente du conseil d''administration', 12, 'non_publique',
     'Code de l''éducation, R421-37 (composition) — mode d''élection non lu en entier', true),
    ('46a00001-0000-4000-8000-000000000003', 'conseil_discipline', 'public', 'Conseil de discipline', 12, 'non_publique',
     'Code de l''éducation, R511-20, R511-21, R511-22 (composition et élection des membres) — règles de séance : socle 13', true),
    ('46a00001-0000-4000-8000-000000000004', 'commission_educative', 'public', 'Commission éducative', 12, 'non_publique',
     'Code de l''éducation, R511-19-1 [composition non lue : saisie]', false),
    ('46a00001-0000-4000-8000-000000000005', 'cvl', 'public', 'Conseil des délégués pour la vie lycéenne', 24, 'non_publique',
     'Code de l''éducation, R421-43, R421-44, R421-45 [corps électoral exact non vérifié]', true),
    ('46a00001-0000-4000-8000-000000000006', 'cvc', 'public', 'Conseil de vie collégienne', NULL, 'non_publique',
     'Code de l''éducation, R421-45-1 et R421-45-2 : composition, mode d''élection et durée fixés par délibération du CA', true),
    ('46a00001-0000-4000-8000-000000000007', 'ag_delegues', 'public', 'Assemblée générale des délégués de classe', 12, 'non_publique',
     'Code de l''éducation, R421-42 (au moins 2 réunions par an), R421-28 (élection des délégués)', true),
    ('46a00001-0000-4000-8000-000000000008', 'conseil_etablissement', 'prive_contrat', 'Conseil d''établissement (privé sous contrat)', NULL, 'non_publique',
     'Statut de l''enseignement catholique [non vérifié : texte non lu]', false)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_instance_college (id, type_id, code, libelle, voix, ordre)
SELECT gen_random_uuid(), t.id, c.code, c.libelle, c.voix, c.ordre
  FROM public.ref_instance_type t
  JOIN (VALUES
    ('ca', 'administration', 'Administration (chef d''établissement, adjoint, gestionnaire, CPE)', 'deliberative', 1),
    ('ca', 'collectivite', 'Collectivité de rattachement et commune', 'deliberative', 2),
    ('ca', 'personnalite_qualifiee', 'Personnalités qualifiées', 'deliberative', 3),
    ('ca', 'personnels_enseignement', 'Élus des personnels : enseignement, éducation, direction', 'deliberative', 4),
    ('ca', 'personnels_atss', 'Élus des personnels : administratifs, santé, sociaux, techniques', 'deliberative', 5),
    ('ca', 'parents', 'Représentants des parents d''élèves', 'deliberative', 6),
    ('ca', 'eleves', 'Représentants des élèves', 'deliberative', 7),
    ('ca', 'invite', 'Invités sans voix', 'consultative', 8),
    ('commission_permanente', 'administration', 'Administration', 'deliberative', 1),
    ('commission_permanente', 'collectivite', 'Collectivité de rattachement', 'deliberative', 2),
    ('commission_permanente', 'personnels', 'Personnels', 'deliberative', 3),
    ('commission_permanente', 'parents', 'Parents', 'deliberative', 4),
    ('commission_permanente', 'eleves', 'Élèves', 'deliberative', 5),
    ('conseil_discipline', 'membres', 'Membres', 'deliberative', 1),
    ('conseil_discipline', 'invite', 'Invités sans voix', 'consultative', 2),
    ('commission_educative', 'membres', 'Membres', 'deliberative', 1),
    ('commission_educative', 'invite', 'Invités sans voix', 'consultative', 2),
    ('cvl', 'eleves', 'Élèves élus', 'deliberative', 1),
    ('cvl', 'adultes', 'Représentants des personnels et des parents', 'deliberative', 2),
    ('cvl', 'invite', 'Invités sans voix', 'consultative', 3),
    ('cvc', 'eleves', 'Élèves', 'deliberative', 1),
    ('cvc', 'adultes', 'Adultes', 'deliberative', 2),
    ('cvc', 'invite', 'Invités sans voix', 'consultative', 3),
    ('ag_delegues', 'delegues', 'Délégués de classe', 'deliberative', 1),
    ('ag_delegues', 'invite', 'Invités sans voix', 'consultative', 2),
    ('conseil_etablissement', 'membres', 'Membres', 'deliberative', 1),
    ('conseil_etablissement', 'invite', 'Invités sans voix', 'consultative', 2)
  ) AS c(type_code, code, libelle, voix, ordre) ON c.type_code = t.code
ON CONFLICT (type_id, code) DO NOTHING;

-- Règles de séance. CA : R421-25 (au moins 3 séances, convocation 8 jours, 1 jour en urgence, quorum = majorité des
-- membres en exercice, sinon nouvelle réunion sous 5 à 8 jours sans quorum), vote secret de droit à la demande d'un
-- membre, voix prépondérante du président (R421-24). Visioconférence du CA non confirmée : `distance_autorisee` NULL.
-- Toutes les autres règles sont NON DÉFINIES : l'application refuse de calculer un quorum qu'on ne connaît pas.
INSERT INTO public.ref_instance_regle (type_id, quorum_mode, delai_convocation_jours, delai_urgence_jours, seconde_conv_min_jours,
                                       seconde_conv_max_jours, seances_min_par_an, procurations_max, vote_secret_sur_demande,
                                       voix_preponderante_president, distance_autorisee)
SELECT t.id,
       CASE WHEN t.code = 'ca' THEN 'majorite_en_exercice' ELSE 'non_defini' END,
       CASE WHEN t.code = 'ca' THEN 8 END,
       CASE WHEN t.code = 'ca' THEN 1 END,
       CASE WHEN t.code = 'ca' THEN 5 END,
       CASE WHEN t.code = 'ca' THEN 8 END,
       CASE WHEN t.code = 'ca' THEN 3 END,
       NULL,
       CASE WHEN t.code = 'ca' THEN true END,
       CASE WHEN t.code = 'ca' THEN true END,
       NULL
  FROM public.ref_instance_type t
ON CONFLICT (type_id) DO NOTHING;

INSERT INTO public.ref_scrutin_mode (code, libelle) VALUES
    ('proportionnelle_plus_fort_reste', 'Liste à la proportionnelle au plus fort reste'),
    ('uninominal_2_tours', 'Uninominal à deux tours'),
    ('binome', 'Binôme titulaire et suppléant'),
    ('designation', 'Désignation'),
    ('tirage_au_sort', 'Tirage au sort')
ON CONFLICT (code) DO NOTHING;

-- Lecture seule : un établissement ne réécrit pas les règles réglementaires (§8.1). Un changement de texte = nouvelle
-- version par migration, jamais un UPDATE.
CREATE OR REPLACE FUNCTION public.ref_instance_lecture_seule() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : référentiel des instances en lecture seule (46, §8.1)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ref_instance_type', 'ref_instance_college', 'ref_instance_regle', 'ref_scrutin_mode'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_lecture_seule', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ref_instance_lecture_seule()', t || '_lecture_seule', t);
    END LOOP;
END $$;
