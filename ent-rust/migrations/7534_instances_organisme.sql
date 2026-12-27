-- 7534 — Socle 46, lot DEM9 : instances du privé et de l'organisme de gestion (référentiel global, ajout seul).
-- Règles de quorum et de convocation NON DÉFINIES : elles viennent des statuts, l'application ne les invente pas.

INSERT INTO public.ref_instance_type (id, code, regime, libelle, duree_mandat_mois, publicite, source_ref, verifie) VALUES
    ('46a00001-0000-4000-8000-000000000009', 'ag_organisme', 'organisme', 'Assemblée générale de l''organisme de gestion', NULL, 'non_publique', 'Statuts de l''organisme [composition saisie]', false),
    ('46a00001-0000-4000-8000-00000000000a', 'ca_organisme', 'organisme', 'Conseil d''administration de l''organisme de gestion', NULL, 'non_publique', 'Statuts de l''organisme [composition saisie]', false),
    ('46a00001-0000-4000-8000-00000000000b', 'bureau_organisme', 'organisme', 'Bureau de l''organisme de gestion', NULL, 'non_publique', 'Statuts de l''organisme [composition saisie]', false),
    ('46a00001-0000-4000-8000-00000000000c', 'cse_information', 'organisme', 'Représentants du personnel (CSE), saisis pour information', NULL, 'non_publique', 'Code du travail, élections hors périmètre', false),
    ('46a00001-0000-4000-8000-00000000000d', 'instance_libre', 'prive_contrat', 'Instance libre (privé, hors contrat)', NULL, 'non_publique', 'Règlement de l''établissement', false)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_instance_college (id, type_id, code, libelle, voix, ordre)
SELECT gen_random_uuid(), t.id, c.code, c.libelle, c.voix, c.ordre
  FROM public.ref_instance_type t
  JOIN (VALUES
    ('ag_organisme', 'membres', 'Membres', 'deliberative', 1),
    ('ag_organisme', 'invite', 'Invités sans voix', 'consultative', 2),
    ('ca_organisme', 'administrateurs', 'Administrateurs', 'deliberative', 1),
    ('ca_organisme', 'membres_de_droit', 'Membres de droit', 'deliberative', 2),
    ('ca_organisme', 'invite', 'Invités sans voix', 'consultative', 3),
    ('bureau_organisme', 'membres', 'Membres du bureau', 'deliberative', 1),
    ('cse_information', 'elus', 'Élus du personnel', 'consultative', 1),
    ('instance_libre', 'membres', 'Membres', 'deliberative', 1),
    ('instance_libre', 'invite', 'Invités sans voix', 'consultative', 2)
  ) AS c(type_code, code, libelle, voix, ordre) ON c.type_code = t.code
ON CONFLICT (type_id, code) DO NOTHING;

INSERT INTO public.ref_instance_regle (type_id, quorum_mode)
SELECT t.id, 'non_defini' FROM public.ref_instance_type t
 WHERE t.code IN ('ag_organisme', 'ca_organisme', 'bureau_organisme', 'cse_information', 'instance_libre')
ON CONFLICT (type_id) DO NOTHING;
