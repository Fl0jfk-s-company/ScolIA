-- 7684 — Socle 47 (pilotage), lots PI4 (suite) et PI7 : indicateurs de résultats, finances, discipline, services, familles et personnels.
-- Des comptages agrégés, jamais une personne ; le seuil k et le masquage sont ceux de la porte unique. Additive et rejouable.

INSERT INTO public.ref_pil_domaine (code, libelle, socle_source) VALUES
    ('resultats', 'Résultats et notes', 21),
    ('finances', 'Facturation et encaissements', 24),
    ('discipline', 'Climat et discipline', 13),
    ('services', 'Vie de l''élève et services', 41),
    ('communication', 'Relation aux familles', 17),
    ('personnels', 'Personnels (collectif)', 15)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_pil_indicateur (code, domaine_code, libelle, sensibilite, unite, lecteurs_action) VALUES
    ('resultats.mentions_conseil', 'resultats', 'félicitations, encouragements et mises en garde des conseils de classe', 'S1', 'effectif', 'pilotage.lire + notes.lire'),
    ('resultats.non_notes', 'resultats', 'part des notes non saisies (absent, non noté, non rendu)', 'S0', 'taux', 'pilotage.lire + notes.lire'),
    ('finances.facture', 'finances', 'produit facturé sur la période (euros)', 'S0', 'montant', 'pilotage.lire + facturation.pilotage'),
    ('finances.encaisse', 'finances', 'encaissements de la période par moyen de paiement (euros)', 'S0', 'montant', 'pilotage.lire + facturation.pilotage'),
    ('finances.recouvrement', 'finances', 'encaissé sur exigible, à date', 'S0', 'taux', 'pilotage.lire + facturation.pilotage'),
    ('finances.impayes_anciennete', 'finances', 'montants impayés par ancienneté (euros)', 'S1', 'montant', 'pilotage.lire + facturation.pilotage'),
    ('discipline.punitions', 'discipline', 'punitions scolaires par nature', 'S0', 'effectif', 'pilotage.lire + discipline.pilotage.lire'),
    ('discipline.sanctions', 'discipline', 'sanctions disciplinaires par catégorie', 'S1', 'effectif', 'pilotage.lire + discipline.pilotage.lire'),
    ('discipline.incidents', 'discipline', 'faits déclarés par gravité', 'S1', 'effectif', 'pilotage.lire + discipline.pilotage.lire'),
    ('services.sorties_nombre', 'services', 'sorties et voyages réalisés ou en cours, par nature', 'S0', 'effectif', 'pilotage.lire'),
    ('services.sorties_participation', 'services', 'élèves partis au moins une fois sur l''effectif', 'S0', 'taux', 'pilotage.lire'),
    ('services.internat_occupation', 'services', 'lits occupés à la date', 'S0', 'effectif', 'pilotage.lire'),
    ('communication.lecture_informations', 'communication', 'part des destinataires ayant lu les informations publiées', 'S0', 'taux', 'pilotage.lire'),
    ('personnels.effectifs', 'personnels', 'personnels présents dans l''annuaire', 'S0', 'effectif', 'pilotage.lire')
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_pil_indicateur_version (id, indicateur_code, version, valide_du, definition, periode_min, k_defaut, complement)
SELECT md5('pil:' || v.code || ':1')::uuid, v.code, 1, DATE '2026-09-01', v.definition, 'mois', v.k, v.complement
FROM (VALUES
    ('resultats.mentions_conseil', 'félicitations, encouragements et mises en garde des conseils de classe', 10, false),
    ('resultats.non_notes', 'part des notes non saisies (absent, non noté, non rendu)', 5, true),
    ('finances.facture', 'produit facturé sur la période (euros)', 5, false),
    ('finances.encaisse', 'encaissements de la période par moyen de paiement (euros)', 5, false),
    ('finances.recouvrement', 'encaissé sur exigible, à date', 5, false),
    ('finances.impayes_anciennete', 'montants impayés par ancienneté (euros)', 10, false),
    ('discipline.punitions', 'punitions scolaires par nature', 5, false),
    ('discipline.sanctions', 'sanctions disciplinaires par catégorie', 10, false),
    ('discipline.incidents', 'faits déclarés par gravité', 10, false),
    ('services.sorties_nombre', 'sorties et voyages réalisés ou en cours, par nature', 3, false),
    ('services.sorties_participation', 'élèves partis au moins une fois sur l''effectif', 5, true),
    ('services.internat_occupation', 'lits occupés à la date', 5, false),
    ('communication.lecture_informations', 'part des destinataires ayant lu les informations publiées', 5, false),
    ('personnels.effectifs', 'personnels présents dans l''annuaire', 5, false)
) AS v(code, definition, k, complement)
ON CONFLICT (indicateur_code, version) DO NOTHING;

INSERT INTO public.ref_pil_indicateur_axe (indicateur_version_id, axe_code, ordre)
SELECT md5('pil:' || a.code || ':1')::uuid, a.axe, 1 FROM (VALUES
    ('resultats.mentions_conseil', 'nat'),
    ('finances.encaisse', 'nat'),
    ('finances.impayes_anciennete', 'nat'),
    ('discipline.punitions', 'nat'),
    ('discipline.sanctions', 'nat'),
    ('discipline.incidents', 'nat'),
    ('services.sorties_nombre', 'nat')
) AS a(code, axe)
ON CONFLICT (indicateur_version_id, axe_code) DO NOTHING;
