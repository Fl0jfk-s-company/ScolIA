-- STR-98 : scénarios de structure prévisionnelle. Ils ne changent rien à la structure réelle.
CREATE TABLE IF NOT EXISTS ent_structure_scenario (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    -- Saisie du scénario (JSON écrit et relu par le serveur seul).
    contenu TEXT NOT NULL CHECK (length(contenu) <= 100000),
    retenu BOOLEAN NOT NULL DEFAULT false,
    presente_le DATE,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par UUID NOT NULL,
    FOREIGN KEY (annee_id, etablissement_id) REFERENCES ent_annee_scolaire (id, etablissement_id)
);
CREATE INDEX IF NOT EXISTS ent_structure_scenario_annee_idx ON ent_structure_scenario (etablissement_id, annee_id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_structure_scenario_un_retenu_uq
    ON ent_structure_scenario (etablissement_id, annee_id) WHERE retenu;

SELECT public.ent_rls_poser(ARRAY['ent_structure_scenario']);

ALTER TABLE ent_structure_journal DROP CONSTRAINT IF EXISTS ent_structure_journal_objet_check;
ALTER TABLE ent_structure_journal ADD CONSTRAINT ent_structure_journal_objet_check CHECK (objet IN
    ('profil', 'parametre', 'fuseau', 'site', 'batiment', 'salle', 'lieu', 'disponibilite',
     'indisponibilite', 'import_salles', 'prereglage',
     'matiere', 'offre', 'offre_groupe', 'regle_choix', 'incompatibilite', 'prerequis',
     'enseignements_suivis', 'enseignement_suivi',
     'calendrier_evenement', 'calendrier_adoption', 'semaines', 'semaine', 'fermeture',
     'periodisation', 'periode', 'grille',
     'cours', 'cours_membre', 'cours_service',
     'groupe', 'groupe_classe', 'affectation', 'composition', 'scenario_structure')) NOT VALID;
