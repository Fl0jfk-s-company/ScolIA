-- 8694 — Socle 5 (STR-100, STR-108) : demandes de changement d'enseignement ou de classe, déposées par la famille,
-- l'élève majeur ou le personnel ; avis du professeur principal ; décision de la direction, datée. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_demande_structure (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('enseignement', 'classe')),
    offre_ajout_id UUID,
    offre_retrait_id UUID,
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    demandeur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    demandeur_qualite TEXT NOT NULL CHECK (demandeur_qualite IN ('famille', 'eleve', 'personnel')),
    etat TEXT NOT NULL DEFAULT 'deposee' CHECK (etat IN ('deposee', 'acceptee', 'refusee', 'retiree')),
    avis TEXT CHECK (avis IS NULL OR avis IN ('favorable', 'defavorable', 'reserve')),
    avis_texte TEXT CHECK (avis_texte IS NULL OR char_length(avis_texte) <= 300),
    avis_par_user_id UUID REFERENCES public.ent_user (id),
    decision_motif TEXT CHECK (decision_motif IS NULL OR char_length(decision_motif) <= 300),
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    effet DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_demande_structure_objet_chk CHECK (
        (nature = 'classe' AND offre_ajout_id IS NULL AND offre_retrait_id IS NULL)
        OR (nature = 'enseignement' AND (offre_ajout_id IS NOT NULL OR offre_retrait_id IS NOT NULL))),
    CONSTRAINT ent_demande_structure_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_demande_structure_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id),
    CONSTRAINT ent_demande_structure_ajout_fk FOREIGN KEY (offre_ajout_id, etablissement_id)
        REFERENCES public.ent_offre_enseignement (id, etablissement_id),
    CONSTRAINT ent_demande_structure_retrait_fk FOREIGN KEY (offre_retrait_id, etablissement_id)
        REFERENCES public.ent_offre_enseignement (id, etablissement_id)
);
-- Une seule demande en attente par élève et par nature.
CREATE UNIQUE INDEX IF NOT EXISTS ent_demande_structure_attente_uq
    ON public.ent_demande_structure (etablissement_id, eleve_id, nature) WHERE etat = 'deposee';
CREATE INDEX IF NOT EXISTS ent_demande_structure_etat_idx ON public.ent_demande_structure (etablissement_id, annee_id, etat);
SELECT ent_rls_poser(ARRAY['ent_demande_structure']);

ALTER TABLE ent_structure_journal DROP CONSTRAINT IF EXISTS ent_structure_journal_objet_check;
ALTER TABLE ent_structure_journal ADD CONSTRAINT ent_structure_journal_objet_check CHECK (objet IN
    ('profil', 'parametre', 'fuseau', 'site', 'batiment', 'salle', 'lieu', 'disponibilite',
     'indisponibilite', 'import_salles', 'prereglage',
     'matiere', 'offre', 'offre_groupe', 'regle_choix', 'incompatibilite', 'prerequis',
     'enseignements_suivis', 'enseignement_suivi',
     'calendrier_evenement', 'calendrier_adoption', 'semaines', 'semaine', 'fermeture',
     'periodisation', 'periode', 'grille',
     'cours', 'cours_membre', 'cours_service',
     'groupe', 'groupe_classe', 'affectation', 'composition', 'scenario_structure', 'demande_structure')) NOT VALID;
