-- 2941 — Socle 47 (pilotage), lot PI1 : catalogue des indicateurs en **référence globale** (aucune donnée d'établissement : E4, E12) :
-- domaines, axes, indicateurs, versions (définition, seuil k par défaut, complément), axes autorisés, croisements interdits. Amorçage :
-- les indicateurs d'effectifs, de structure, d'inscriptions et d'assiduité de `47_PILOTAGE.md` §9.1 et §9.2 (les autres domaines
-- arrivent avec leurs ports, PI4 et PI7). Le catalogue évolue par migration, jamais par un établissement. Aucune colonne JSON.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ref_pil_domaine (
    code TEXT PRIMARY KEY CHECK (code ~ '^[a-z0-9_]{2,40}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    socle_source SMALLINT NOT NULL CHECK (socle_source BETWEEN 1 AND 60)
);
CREATE TABLE IF NOT EXISTS public.ref_pil_axe (
    code TEXT PRIMARY KEY CHECK (code ~ '^[a-z0-9_]{2,40}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    nature TEXT NOT NULL CHECK (nature IN ('structure', 'calendrier', 'code', 'personnel')),
    interdit_s1 BOOLEAN NOT NULL DEFAULT false
);
CREATE TABLE IF NOT EXISTS public.ref_pil_indicateur (
    code TEXT PRIMARY KEY CHECK (code ~ '^[a-z0-9_]+\.[a-z0-9_]+$'),
    domaine_code TEXT NOT NULL REFERENCES public.ref_pil_domaine (code),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 300),
    sensibilite TEXT NOT NULL CHECK (sensibilite IN ('S0', 'S1', 'S2')),
    unite TEXT NOT NULL CHECK (unite IN ('effectif', 'taux', 'duree', 'montant', 'score_officiel')),
    lecteurs_action TEXT NOT NULL CHECK (char_length(lecteurs_action) BETWEEN 1 AND 200),
    actif_par_defaut BOOLEAN NOT NULL DEFAULT true,
    activite_personnel BOOLEAN NOT NULL DEFAULT false
);
CREATE TABLE IF NOT EXISTS public.ref_pil_indicateur_version (
    id UUID PRIMARY KEY,
    indicateur_code TEXT NOT NULL REFERENCES public.ref_pil_indicateur (code),
    version INTEGER NOT NULL CHECK (version >= 1),
    valide_du DATE NOT NULL,
    definition TEXT NOT NULL CHECK (char_length(btrim(definition)) BETWEEN 1 AND 1000),
    formule TEXT CHECK (formule IS NULL OR char_length(formule) <= 1000),
    denominateur TEXT CHECK (denominateur IS NULL OR char_length(denominateur) <= 500),
    periode_min TEXT NOT NULL CHECK (periode_min IN ('jour', 'semaine', 'mois', 'periode', 'annee')),
    k_defaut SMALLINT NOT NULL CHECK (k_defaut >= 3),
    complement BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT ref_pil_indicateur_version_uq UNIQUE (indicateur_code, version)
);
CREATE TABLE IF NOT EXISTS public.ref_pil_indicateur_axe (
    indicateur_version_id UUID NOT NULL REFERENCES public.ref_pil_indicateur_version (id),
    axe_code TEXT NOT NULL REFERENCES public.ref_pil_axe (code),
    ordre SMALLINT NOT NULL CHECK (ordre >= 1),
    PRIMARY KEY (indicateur_version_id, axe_code)
);
CREATE TABLE IF NOT EXISTS public.ref_pil_croisement_interdit (
    indicateur_version_id UUID NOT NULL REFERENCES public.ref_pil_indicateur_version (id),
    axe_a TEXT NOT NULL REFERENCES public.ref_pil_axe (code),
    axe_b TEXT NOT NULL REFERENCES public.ref_pil_axe (code),
    PRIMARY KEY (indicateur_version_id, axe_a, axe_b),
    CHECK (axe_a < axe_b)
);

INSERT INTO public.ref_pil_domaine (code, libelle, socle_source) VALUES
    ('effectifs', 'Effectifs', 2),
    ('structure', 'Structure', 5),
    ('inscriptions', 'Inscriptions', 3),
    ('assiduite', 'Assiduité et ponctualité', 12)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_pil_axe (code, libelle, nature, interdit_s1) VALUES
    ('niv', 'Niveau', 'structure', false),
    ('div', 'Division', 'structure', true),
    ('mef', 'MEF', 'structure', false),
    ('reg', 'Régime', 'code', false),
    ('sx', 'Sexe', 'code', true),
    ('js', 'Jour de la semaine', 'calendrier', false),
    ('cr', 'Créneau horaire', 'calendrier', false),
    ('dis', 'Discipline', 'code', false),
    ('mot', 'Motif codé (non médical)', 'code', false),
    ('nat', 'Nature', 'code', false),
    ('mois', 'Mois', 'calendrier', false),
    ('cat', 'Catégorie de personnel', 'personnel', false)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_pil_indicateur (code, domaine_code, libelle, sensibilite, unite, lecteurs_action) VALUES
    ('effectifs.au_jour', 'effectifs', 'élèves scolarisés à la date', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.moyen', 'effectifs', 'effectif moyen journalier de la période', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.entrees', 'effectifs', 'arrivées en cours d''année', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.sorties', 'effectifs', 'départs en cours d''année, par motif codé (déménagement, réorientation, exclusion définitive, autre)', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.redoublants', 'effectifs', 'élèves maintenus dans le niveau', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.nouveaux', 'effectifs', 'élèves nouveaux dans l''établissement', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.age_retard', 'effectifs', 'élèves ayant au moins un an de retard sur l''âge théorique (définition DEPP à vérifier, Q-PI5)', 'S1', 'effectif', 'pilotage.lire'),
    ('effectifs.majeurs', 'effectifs', 'élèves majeurs à la date', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.options', 'effectifs', 'élèves par option / enseignement de spécialité', 'S0', 'effectif', 'pilotage.lire'),
    ('structure.remplissage_divisions', 'structure', 'effectif / capacité de la division', 'S0', 'taux', 'pilotage.lire'),
    ('structure.divisions', 'structure', 'nombre de divisions et de groupes, taille moyenne', 'S0', 'effectif', 'pilotage.lire'),
    ('effectifs.prevision_rentree', 'effectifs', 'prévision N+1 : réinscriptions confirmées + admissions décidées − départs annoncés, à date équivalente de N-1', 'S0', 'effectif', 'pilotage.lire'),
    ('inscriptions.entonnoir', 'inscriptions', 'demandes → dossiers complets → décisions → inscrits', 'S0', 'effectif', 'pilotage.lire'),
    ('inscriptions.delai_traitement', 'inscriptions', 'médiane jours dépôt → décision', 'S0', 'duree', 'pilotage.lire'),
    ('inscriptions.reinscription_taux', 'inscriptions', 'réinscriptions confirmées / attendues', 'S0', 'taux', 'pilotage.lire'),
    ('inscriptions.desistements', 'inscriptions', 'désistements après décision', 'S0', 'effectif', 'pilotage.lire'),
    ('assiduite.taux_absence', 'assiduite', 'demi-journées d''absence / demi-journées dues (règle de demi-journée du 12, versionnée)', 'S0', 'taux', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.taux_absence_non_justifiee', 'assiduite', 'idem, sans motif légitime ni excuse valable', 'S0', 'taux', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.taux_absenteisme_depp', 'assiduite', 'élèves ≥ 4 demi-journées non justifiées dans le mois / effectif moyen — moyenne annuelle (définition DEPP)', 'S0', 'taux', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.eleves_seuil_r131_7', 'assiduite', 'élèves ayant atteint le seuil légal du mois', 'S1', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.absences_seance', 'assiduite', 'taux d''absence par créneau horaire et jour (où et quand)', 'S0', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.absences_matiere', 'assiduite', 'taux d''absence par discipline (séances)', 'S0', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.prevenues', 'assiduite', 'part des absences signalées par la famille avant ou le jour même', 'S0', 'taux', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.delai_regularisation', 'assiduite', 'médiane jours absence → qualification', 'S0', 'duree', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.motifs', 'assiduite', 'répartition des motifs codés **non médicaux** (« santé » regroupé en « motif légitime déclaré », sans détail)', 'S0', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.retards', 'assiduite', 'retards par élève-semaine, par créneau', 'S0', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.appels_realises', 'assiduite', 'séances appelées / séances dues (qualité)', 'S0', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.signalements_dasen', 'assiduite', 'procédures R131-7 engagées et saisines', 'S1', 'effectif', 'pilotage.lire + assiduite.statistiques'),
    ('assiduite.decrochage_veille', 'assiduite', 'élèves ≥ 10 demi-journées non justifiées sur la période (définition d''usage, réglable S-4704) — **compte**, pas liste', 'S1', 'effectif', 'pilotage.lire + assiduite.statistiques')
ON CONFLICT (code) DO NOTHING;

-- Une version 1 par indicateur (identifiant dérivé du code : rejouable sans doublon).
INSERT INTO public.ref_pil_indicateur_version (id, indicateur_code, version, valide_du, definition, periode_min, k_defaut, complement)
SELECT md5('pil:' || v.code || ':1')::uuid, v.code, 1, DATE '2026-09-01', v.definition, v.periode_min, v.k, v.complement
FROM (VALUES
    ('effectifs.au_jour', 'élèves scolarisés à la date', 'jour', 5, false),
    ('effectifs.moyen', 'effectif moyen journalier de la période', 'mois', 5, false),
    ('effectifs.entrees', 'arrivées en cours d''année', 'mois', 5, false),
    ('effectifs.sorties', 'départs en cours d''année, par motif codé (déménagement, réorientation, exclusion définitive, autre)', 'mois', 5, false),
    ('effectifs.redoublants', 'élèves maintenus dans le niveau', 'annee', 5, false),
    ('effectifs.nouveaux', 'élèves nouveaux dans l''établissement', 'annee', 5, false),
    ('effectifs.age_retard', 'élèves ayant au moins un an de retard sur l''âge théorique (définition DEPP à vérifier, Q-PI5)', 'annee', 10, false),
    ('effectifs.majeurs', 'élèves majeurs à la date', 'mois', 5, false),
    ('effectifs.options', 'élèves par option / enseignement de spécialité', 'annee', 5, false),
    ('structure.remplissage_divisions', 'effectif / capacité de la division', 'semaine', 5, false),
    ('structure.divisions', 'nombre de divisions et de groupes, taille moyenne', 'annee', 5, false),
    ('effectifs.prevision_rentree', 'prévision N+1 : réinscriptions confirmées + admissions décidées − départs annoncés, à date équivalente de N-1', 'semaine', 5, false),
    ('inscriptions.entonnoir', 'demandes → dossiers complets → décisions → inscrits', 'semaine', 5, false),
    ('inscriptions.delai_traitement', 'médiane jours dépôt → décision', 'mois', 5, false),
    ('inscriptions.reinscription_taux', 'réinscriptions confirmées / attendues', 'semaine', 5, false),
    ('inscriptions.desistements', 'désistements après décision', 'mois', 5, false),
    ('assiduite.taux_absence', 'demi-journées d''absence / demi-journées dues (règle de demi-journée du 12, versionnée)', 'semaine', 5, false),
    ('assiduite.taux_absence_non_justifiee', 'idem, sans motif légitime ni excuse valable', 'semaine', 5, false),
    ('assiduite.taux_absenteisme_depp', 'élèves ≥ 4 demi-journées non justifiées dans le mois / effectif moyen — moyenne annuelle (définition DEPP)', 'mois', 5, false),
    ('assiduite.eleves_seuil_r131_7', 'élèves ayant atteint le seuil légal du mois', 'mois', 10, false),
    ('assiduite.absences_seance', 'taux d''absence par créneau horaire et jour (où et quand)', 'mois', 5, false),
    ('assiduite.absences_matiere', 'taux d''absence par discipline (séances)', 'mois', 5, false),
    ('assiduite.prevenues', 'part des absences signalées par la famille avant ou le jour même', 'mois', 5, false),
    ('assiduite.delai_regularisation', 'médiane jours absence → qualification', 'mois', 5, false),
    ('assiduite.motifs', 'répartition des motifs codés **non médicaux** (« santé » regroupé en « motif légitime déclaré », sans détail)', 'mois', 5, false),
    ('assiduite.retards', 'retards par élève-semaine, par créneau', 'semaine', 5, false),
    ('assiduite.appels_realises', 'séances appelées / séances dues (qualité)', 'semaine', 5, false),
    ('assiduite.signalements_dasen', 'procédures R131-7 engagées et saisines', 'annee', 10, false),
    ('assiduite.decrochage_veille', 'élèves ≥ 10 demi-journées non justifiées sur la période (définition d''usage, réglable S-4704) — **compte**, pas liste', 'periode', 10, false)
) AS v(code, definition, periode_min, k, complement)
ON CONFLICT (indicateur_code, version) DO NOTHING;

INSERT INTO public.ref_pil_indicateur_axe (indicateur_version_id, axe_code, ordre)
SELECT md5('pil:' || a.code || ':1')::uuid, a.axe, a.ordre FROM (VALUES
    ('effectifs.au_jour', 'niv', 1),
    ('effectifs.au_jour', 'div', 2),
    ('effectifs.au_jour', 'mef', 3),
    ('effectifs.au_jour', 'reg', 4),
    ('effectifs.au_jour', 'sx', 5),
    ('effectifs.moyen', 'niv', 1),
    ('effectifs.moyen', 'div', 2),
    ('effectifs.moyen', 'reg', 3),
    ('effectifs.entrees', 'niv', 1),
    ('effectifs.entrees', 'mois', 2),
    ('effectifs.sorties', 'niv', 1),
    ('effectifs.sorties', 'mot', 2),
    ('effectifs.redoublants', 'niv', 1),
    ('effectifs.nouveaux', 'niv', 1),
    ('effectifs.age_retard', 'niv', 1),
    ('effectifs.majeurs', 'niv', 1),
    ('effectifs.options', 'niv', 1),
    ('structure.remplissage_divisions', 'niv', 1),
    ('structure.divisions', 'niv', 1),
    ('effectifs.prevision_rentree', 'niv', 1),
    ('inscriptions.entonnoir', 'niv', 1),
    ('inscriptions.entonnoir', 'nat', 2),
    ('inscriptions.delai_traitement', 'nat', 1),
    ('inscriptions.reinscription_taux', 'niv', 1),
    ('inscriptions.desistements', 'niv', 1),
    ('assiduite.taux_absence', 'niv', 1),
    ('assiduite.taux_absence', 'div', 2),
    ('assiduite.taux_absence', 'js', 3),
    ('assiduite.taux_absence', 'mois', 4),
    ('assiduite.taux_absence_non_justifiee', 'niv', 1),
    ('assiduite.taux_absence_non_justifiee', 'div', 2),
    ('assiduite.taux_absenteisme_depp', 'niv', 1),
    ('assiduite.eleves_seuil_r131_7', 'niv', 1),
    ('assiduite.absences_seance', 'cr', 1),
    ('assiduite.absences_seance', 'js', 2),
    ('assiduite.absences_seance', 'niv', 3),
    ('assiduite.absences_matiere', 'dis', 1),
    ('assiduite.absences_matiere', 'niv', 2),
    ('assiduite.prevenues', 'niv', 1),
    ('assiduite.delai_regularisation', 'niv', 1),
    ('assiduite.motifs', 'mot', 1),
    ('assiduite.motifs', 'niv', 2),
    ('assiduite.retards', 'cr', 1),
    ('assiduite.retards', 'niv', 2),
    ('assiduite.appels_realises', 'niv', 1),
    ('assiduite.appels_realises', 'js', 2),
    ('assiduite.decrochage_veille', 'niv', 1)
) AS a(code, axe, ordre)
ON CONFLICT DO NOTHING;
