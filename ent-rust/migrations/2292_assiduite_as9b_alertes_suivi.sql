-- 2292 — Socle 12, lot AS9b : alertes de suivi (absences répétées, retards répétés, seuil légal proche).
-- Réf. : 12_ASSIDUITE.md §13.4. Additive et rejouable ; RLS posée ; aucune colonne JSON.
-- Une alerte de suivi est une aide à la décision pour la vie scolaire : elle n'écrit jamais à la famille (DA-07) et ne crée
-- aucun signalement. Une alerte par élève, par nature et par mois (idempotence) ; le recalcul met la valeur à jour, rouvre une
-- alerte caduque et rend caduque une alerte ouverte que les faits ne justifient plus. Une alerte traitée garde son issue.

CREATE TABLE IF NOT EXISTS public.ent_asd_alerte_suivi (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('proche_seuil', 'absences_repetees', 'retards_repetes')),
    mois DATE NOT NULL CHECK (EXTRACT(DAY FROM mois) = 1),
    valeur INTEGER NOT NULL CHECK (valeur >= 0),
    seuil INTEGER NOT NULL CHECK (seuil >= 1),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'traitee', 'caduque')),
    issue_code TEXT CHECK (issue_code IS NULL OR issue_code IN ('entretien_prevu', 'famille_contactee', 'dossier_ouvert', 'sans_suite')),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asd_alerte_suivi_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_asd_alerte_suivi_uq UNIQUE (etablissement_id, eleve_id, nature, mois),
    CONSTRAINT ent_asd_alerte_suivi_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_asd_alerte_suivi_traitee_ck CHECK ((etat = 'traitee') = (issue_code IS NOT NULL AND traite_le IS NOT NULL AND traite_par IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_asd_alerte_suivi_file_idx ON public.ent_asd_alerte_suivi (etablissement_id, mois, nature) WHERE etat = 'ouverte';

SELECT ent_rls_poser(ARRAY['ent_asd_alerte_suivi']);
