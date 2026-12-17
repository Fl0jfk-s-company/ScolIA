-- 3025 — Socle 51, lot PBA4, seconde moitié : colles de CPGE (trinômes, colloscope proposé puis publié par un humain, colles,
-- notes de colle avec historique, heures de colle par colleur) et crédits annuels attribués par une instance
-- (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §10, §20.3 ; PBA-134 à PBA-141 ; R-PBA24, R-PBA29, R-PBA45, CPB-25, CPB-26).
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable ; les fonctions fixent leur `search_path`.

-- Un trinôme (deux ou trois étudiants) appartient à une unité CPGE pour une année.
CREATE TABLE IF NOT EXISTS public.ent_cpge_trinome (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    numero SMALLINT NOT NULL CHECK (numero BETWEEN 1 AND 99),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_trinome_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cpge_trinome_numero_uq UNIQUE (etablissement_id, unite_id, annee_id, numero),
    CONSTRAINT ent_cpge_trinome_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cpge_trinome_nature ON public.ent_cpge_trinome;
CREATE TRIGGER ent_cpge_trinome_nature BEFORE INSERT OR UPDATE OF unite_id ON public.ent_cpge_trinome
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_unite_nature();

-- Appartenance datée : un étudiant n'est jamais dans deux trinômes en même temps.
CREATE TABLE IF NOT EXISTS public.ent_cpge_trinome_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    trinome_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    du DATE NOT NULL,
    au DATE,
    CONSTRAINT ent_cpge_membre_bornes_chk CHECK (au IS NULL OR au > du),
    CONSTRAINT ent_cpge_membre_trinome_fk FOREIGN KEY (etablissement_id, trinome_id)
        REFERENCES public.ent_cpge_trinome (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_membre_une_place_xc EXCLUDE USING gist (
        etablissement_id WITH =, eleve_id WITH =, daterange(du, COALESCE(au, 'infinity'::date), '[)') WITH &&)
);
CREATE INDEX IF NOT EXISTS ent_cpge_membre_trinome_idx ON public.ent_cpge_trinome_membre (etablissement_id, trinome_id);

-- Colloscope en versions : proposé (par un algorithme ou une personne), publié par un humain, remplacé par la version suivante.
CREATE TABLE IF NOT EXISTS public.ent_cpge_colloscope (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    version INTEGER NOT NULL CHECK (version >= 1),
    periode_du DATE NOT NULL,
    periode_au DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN ('propose', 'publie', 'remplace')),
    origine TEXT NOT NULL CHECK (origine IN ('algorithme', 'saisie')),
    propose_par_user_id UUID NOT NULL,
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    publie_par_user_id UUID,
    publie_le TIMESTAMPTZ,
    CONSTRAINT ent_cpge_colloscope_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cpge_colloscope_version_uq UNIQUE (etablissement_id, unite_id, annee_id, version),
    CONSTRAINT ent_cpge_colloscope_periode_chk CHECK (periode_au >= periode_du),
    CONSTRAINT ent_cpge_colloscope_publie_chk CHECK ((etat <> 'publie' OR publie_le IS NOT NULL) AND (etat <> 'propose' OR publie_le IS NULL)),
    CONSTRAINT ent_cpge_colloscope_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule version publiée à la fois pour une unité et une année.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cpge_colloscope_publie_uq ON public.ent_cpge_colloscope (etablissement_id, unite_id, annee_id) WHERE etat = 'publie';
DROP TRIGGER IF EXISTS ent_cpge_colloscope_nature ON public.ent_cpge_colloscope;
CREATE TRIGGER ent_cpge_colloscope_nature BEFORE INSERT OR UPDATE OF unite_id ON public.ent_cpge_colloscope
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_unite_nature();

-- Une colle : un trinôme, un colleur, une matière, un créneau. `proposee` tant que le colloscope n'est pas publié ; une fois
-- publiée (`prevue`, `faite`), un colleur n'est jamais en deux lieux, un trinôme n'a jamais deux colles en même temps.
CREATE TABLE IF NOT EXISTS public.ent_cpge_colle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    colloscope_id UUID NOT NULL,
    trinome_id UUID NOT NULL,
    matiere_id UUID NOT NULL,
    colleur_agent_id UUID NOT NULL,
    creneau_debut TIMESTAMPTZ NOT NULL,
    duree_minutes INTEGER NOT NULL CHECK (duree_minutes BETWEEN 15 AND 240),
    -- Fin du créneau écrite avec la colle (une expression « début + durée » n'est pas immuable : elle ne peut pas servir d'index).
    creneau_fin TIMESTAMPTZ NOT NULL,
    salle_id UUID,
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'prevue', 'faite', 'reportee', 'annulee')),
    remplace_colle_id UUID,
    motif_report TEXT CHECK (motif_report IS NULL OR char_length(btrim(motif_report)) BETWEEN 1 AND 300),
    CONSTRAINT ent_cpge_colle_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cpge_colle_colloscope_fk FOREIGN KEY (etablissement_id, colloscope_id)
        REFERENCES public.ent_cpge_colloscope (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_colle_trinome_fk FOREIGN KEY (etablissement_id, trinome_id)
        REFERENCES public.ent_cpge_trinome (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_colle_colleur_fk FOREIGN KEY (etablissement_id, colleur_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_colle_matiere_fk FOREIGN KEY (matiere_id, etablissement_id)
        REFERENCES public.ent_matiere (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_colle_fin_chk CHECK (creneau_fin = creneau_debut + make_interval(mins => duree_minutes)),
    CONSTRAINT ent_cpge_colle_report_chk CHECK ((etat = 'reportee') = (motif_report IS NOT NULL)),
    CONSTRAINT ent_cpge_colle_colleur_xc EXCLUDE USING gist (
        etablissement_id WITH =, colleur_agent_id WITH =,
        tstzrange(creneau_debut, creneau_fin) WITH &&)
        WHERE (etat IN ('prevue', 'faite')),
    CONSTRAINT ent_cpge_colle_trinome_xc EXCLUDE USING gist (
        etablissement_id WITH =, trinome_id WITH =,
        tstzrange(creneau_debut, creneau_fin) WITH &&)
        WHERE (etat IN ('prevue', 'faite'))
);
CREATE INDEX IF NOT EXISTS ent_cpge_colle_colloscope_idx ON public.ent_cpge_colle (etablissement_id, colloscope_id);
CREATE INDEX IF NOT EXISTS ent_cpge_colle_colleur_idx ON public.ent_cpge_colle (etablissement_id, colleur_agent_id, creneau_debut);

-- Note de colle avec historique : chaque saisie ajoute une ligne (version suivante), rien ne s'écrase (R-PBA29, CPB-27).
CREATE TABLE IF NOT EXISTS public.ent_cpge_colle_note (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    colle_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    version INTEGER NOT NULL CHECK (version >= 1),
    absent BOOLEAN NOT NULL DEFAULT false,
    note NUMERIC(4, 2) CHECK (note IS NULL OR (note >= 0 AND note <= 20)),
    appreciation TEXT CHECK (appreciation IS NULL OR char_length(btrim(appreciation)) BETWEEN 1 AND 500),
    saisi_par_user_id UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_colle_note_version_uq UNIQUE (etablissement_id, colle_id, eleve_id, version),
    CONSTRAINT ent_cpge_colle_note_absent_chk CHECK (NOT absent OR note IS NULL),
    CONSTRAINT ent_cpge_colle_note_colle_fk FOREIGN KEY (etablissement_id, colle_id)
        REFERENCES public.ent_cpge_colle (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cpge_colle_note_ajout_seul ON public.ent_cpge_colle_note;
CREATE TRIGGER ent_cpge_colle_note_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_colle_note
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

-- Heures de colle : une ligne par colle faite, vers la paie (49). Visibles du seul colleur, du coordinateur et de la paie (R-PBA45).
CREATE TABLE IF NOT EXISTS public.ent_cpge_colle_heure (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    colle_id UUID NOT NULL,
    colleur_agent_id UUID NOT NULL,
    minutes INTEGER NOT NULL CHECK (minutes BETWEEN 15 AND 240),
    mois DATE NOT NULL CHECK (mois = date_trunc('month', mois)::date),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_colle_heure_colle_uq UNIQUE (etablissement_id, colle_id),
    CONSTRAINT ent_cpge_colle_heure_colle_fk FOREIGN KEY (etablissement_id, colle_id)
        REFERENCES public.ent_cpge_colle (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cpge_colle_heure_ajout_seul ON public.ent_cpge_colle_heure;
CREATE TRIGGER ent_cpge_colle_heure_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_colle_heure
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

-- Crédits annuels (60 par année de CPGE), attribués par une instance, jamais calculés seuls (R-PBA24). Versions en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_cpge_credit_annuel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    version INTEGER NOT NULL CHECK (version >= 1),
    credits SMALLINT NOT NULL CHECK (credits BETWEEN 0 AND 60),
    instance TEXT NOT NULL CHECK (char_length(btrim(instance)) BETWEEN 1 AND 120),
    decide_par_user_id UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_credit_version_uq UNIQUE (etablissement_id, eleve_id, annee_id, version)
);
DROP TRIGGER IF EXISTS ent_cpge_credit_ajout_seul ON public.ent_cpge_credit_annuel;
CREATE TRIGGER ent_cpge_credit_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_credit_annuel
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cpge_trinome', 'ent_cpge_trinome_membre', 'ent_cpge_colloscope', 'ent_cpge_colle', 'ent_cpge_colle_note',
                           'ent_cpge_colle_heure', 'ent_cpge_credit_annuel']);
