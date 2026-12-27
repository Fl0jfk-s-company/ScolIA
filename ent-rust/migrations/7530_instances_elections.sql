-- 7530 — Socle 46, lots DEM2 à DEM4 : corps électoraux, listes, élections au CA et élections internes
-- (`46_INSTANCES.md` §9, §20.2 à §20.4 ; R-IVD4 à R-IVD16). Additive.
--
-- * une ÉLECTION pourvoit des sièges d'une instance ; une candidature est toujours une « liste » d'au moins un nom
--   (liste à la proportionnelle, ou titulaire et suppléant au scrutin plurinominal) ;
-- * le corps électoral est CALCULÉ (parents, personnels, élèves, membres d'une instance), puis FIGÉ avec son empreinte ;
--   il ne change ensuite que par décision sur réclamation, tracée ;
-- * résultats saisis DEUX fois par deux personnes ; sièges et départages en ajout seul ;
-- * le vote électronique n'est pas activable (lot DEM10 en attente de décision) : la contrainte le refuse en base.

CREATE TABLE IF NOT EXISTS public.ent_election (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    instance_id         UUID NOT NULL,
    categorie           TEXT NOT NULL,
    libelle             TEXT NOT NULL,
    college_code        TEXT,
    mode_code           TEXT NOT NULL,
    sieges_titulaires   SMALLINT NOT NULL,
    suppleants          BOOLEAN NOT NULL DEFAULT true,
    source_instance_id  UUID,
    source_college_code TEXT,
    date_reference      DATE NOT NULL,
    date_scrutin        DATE NOT NULL,
    liste_le            DATE NOT NULL,
    candidatures_le     DATE NOT NULL,
    urne                BOOLEAN NOT NULL DEFAULT true,
    correspondance      BOOLEAN NOT NULL DEFAULT false,
    electronique        BOOLEAN NOT NULL DEFAULT false,
    etat                TEXT NOT NULL DEFAULT 'ouverte',
    liste_figee_le      TIMESTAMPTZ,
    empreinte           TEXT,
    explication         TEXT,
    proclamee_le        DATE,
    recours_jusqu_au    DATE,
    cree_par            UUID NOT NULL,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_categorie_chk CHECK (categorie IN ('parents', 'personnels_enseignement', 'personnels_atss',
        'eleves_classes', 'membres_instance', 'libre')),
    CONSTRAINT ent_election_mode_chk CHECK (mode_code IN ('proportionnelle_plus_fort_reste', 'plurinominal_1_tour')),
    CONSTRAINT ent_election_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160 AND libelle !~ '[\r\n]'),
    CONSTRAINT ent_election_sieges_chk CHECK (sieges_titulaires BETWEEN 1 AND 40),
    CONSTRAINT ent_election_source_chk CHECK ((categorie = 'membres_instance') = (source_instance_id IS NOT NULL)),
    CONSTRAINT ent_election_electronique_chk CHECK (NOT electronique),
    CONSTRAINT ent_election_modalite_chk CHECK (urne OR correspondance),
    CONSTRAINT ent_election_etat_chk CHECK (etat IN ('ouverte', 'liste_figee', 'candidatures_arretees', 'close', 'saisie',
        'ecart', 'departage_requis', 'calculee', 'proclamee', 'annulee')),
    CONSTRAINT ent_election_figee_chk CHECK ((liste_figee_le IS NULL) = (empreinte IS NULL)),
    CONSTRAINT ent_election_dates_chk CHECK (liste_le <= date_scrutin AND candidatures_le <= date_scrutin),
    CONSTRAINT ent_election_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_election_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_election_source_fk FOREIGN KEY (etablissement_id, source_instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_election_instance_idx ON public.ent_election (etablissement_id, instance_id);

-- Périmètre d'une élection d'élèves : les classes (aucune ligne = toutes les classes de l'année).
CREATE TABLE IF NOT EXISTS public.ent_election_classe (
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    classe_id        UUID NOT NULL,
    PRIMARY KEY (election_id, classe_id),
    CONSTRAINT ent_election_classe_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_election_classe_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_electeur (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    personne_id      UUID NOT NULL,
    raison_code      TEXT NOT NULL,
    anomalie         TEXT,
    inscrit_par      TEXT NOT NULL CHECK (inscrit_par IN ('calcul', 'reclamation', 'manuel')),
    retire_le        TIMESTAMPTZ,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_electeur_uq UNIQUE (etablissement_id, election_id, personne_id),
    CONSTRAINT ent_election_electeur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_election_electeur_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_election_electeur_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_election_electeur_personne_idx ON public.ent_election_electeur (etablissement_id, personne_id);

CREATE TABLE IF NOT EXISTS public.ent_election_reclamation (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    personne_id      UUID NOT NULL,
    objet            TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 500),
    depose_par       UUID NOT NULL,
    depose_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    decision         TEXT CHECK (decision IS NULL OR decision IN ('acceptee', 'rejetee')),
    motif            TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    decide_par       UUID,
    decide_le        TIMESTAMPTZ,
    CONSTRAINT ent_election_reclamation_decision_chk CHECK ((decision IS NULL) = (decide_le IS NULL)),
    CONSTRAINT ent_election_reclamation_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_election_reclamation_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_liste (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    numero           SMALLINT NOT NULL CHECK (numero BETWEEN 1 AND 500),
    libelle          TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    profession_foi   TEXT CHECK (profession_foi IS NULL OR char_length(profession_foi) <= 6000),
    etat             TEXT NOT NULL DEFAULT 'deposee' CHECK (etat IN ('deposee', 'recevable', 'irrecevable', 'retiree')),
    motif            TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    depose_par       UUID NOT NULL,
    depose_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_liste_numero_uq UNIQUE (etablissement_id, election_id, numero),
    CONSTRAINT ent_election_liste_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_election_liste_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_election_candidat (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    liste_id         UUID NOT NULL,
    election_id      UUID NOT NULL,
    personne_id      UUID NOT NULL,
    rang             SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 80),
    CONSTRAINT ent_election_candidat_rang_uq UNIQUE (etablissement_id, liste_id, rang),
    -- Une personne ne figure que sur UNE liste déposée ou recevable : contrôlé par le service, l'élection verrouillée.
    -- Une liste retirée ou refusée reste en trace et peut être redéposée corrigée avec les mêmes noms.
    CONSTRAINT ent_election_candidat_liste_personne_uq UNIQUE (etablissement_id, liste_id, personne_id),
    CONSTRAINT ent_election_candidat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_election_candidat_liste_fk FOREIGN KEY (etablissement_id, liste_id)
        REFERENCES public.ent_election_liste (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_election_candidat_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_emargement (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    electeur_id      UUID NOT NULL,
    modalite         TEXT NOT NULL CHECK (modalite IN ('urne', 'correspondance')),
    saisi_par        UUID NOT NULL,
    a                TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- R-IVD6 : un électeur n'émarge qu'une fois.
    CONSTRAINT ent_election_emargement_uq UNIQUE (etablissement_id, election_id, electeur_id),
    CONSTRAINT ent_election_emargement_electeur_fk FOREIGN KEY (etablissement_id, electeur_id)
        REFERENCES public.ent_election_electeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_election_emargement_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_saisie (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    saisie_no        SMALLINT NOT NULL CHECK (saisie_no IN (1, 2)),
    saisi_par        UUID NOT NULL,
    inscrits         INTEGER NOT NULL CHECK (inscrits >= 0),
    votants          INTEGER NOT NULL CHECK (votants >= 0),
    blancs           INTEGER NOT NULL CHECK (blancs >= 0),
    nuls             INTEGER NOT NULL CHECK (nuls >= 0),
    saisi_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_saisie_chiffres_chk CHECK (votants <= inscrits AND blancs + nuls <= votants),
    CONSTRAINT ent_election_saisie_uq UNIQUE (etablissement_id, election_id, saisie_no),
    CONSTRAINT ent_election_saisie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_election_saisie_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_election_voix (
    etablissement_id UUID NOT NULL,
    saisie_id        UUID NOT NULL,
    liste_id         UUID NOT NULL,
    voix             INTEGER NOT NULL CHECK (voix >= 0),
    PRIMARY KEY (saisie_id, liste_id),
    CONSTRAINT ent_election_voix_saisie_fk FOREIGN KEY (etablissement_id, saisie_id)
        REFERENCES public.ent_election_saisie (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_election_voix_liste_fk FOREIGN KEY (etablissement_id, liste_id)
        REFERENCES public.ent_election_liste (etablissement_id, id) ON DELETE RESTRICT
);

-- Départage d'une égalité, décidé et motivé par le bureau (candidat le plus âgé ou le plus jeune, selon la règle).
CREATE TABLE IF NOT EXISTS public.ent_election_departage (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    liste_id         UUID NOT NULL,
    ordre            SMALLINT NOT NULL CHECK (ordre >= 1),
    motif            TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    decide_par       UUID NOT NULL,
    decide_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_departage_uq UNIQUE (etablissement_id, election_id, liste_id),
    CONSTRAINT ent_election_departage_liste_fk FOREIGN KEY (etablissement_id, liste_id)
        REFERENCES public.ent_election_liste (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_siege (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    liste_id         UUID NOT NULL,
    candidat_id      UUID NOT NULL,
    qualite          TEXT NOT NULL CHECK (qualite IN ('titulaire', 'suppleant')),
    rang             SMALLINT NOT NULL CHECK (rang >= 1),
    attribution      TEXT NOT NULL CHECK (attribution IN ('quotient', 'reste', 'majorite', 'departage', 'suppleance')),
    mandat_id        UUID,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_siege_uq UNIQUE (etablissement_id, election_id, qualite, rang),
    CONSTRAINT ent_election_siege_candidat_uq UNIQUE (etablissement_id, election_id, candidat_id),
    CONSTRAINT ent_election_siege_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_election_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_election_siege_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_election_siege_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_recours (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    depose_par_texte TEXT NOT NULL CHECK (char_length(btrim(depose_par_texte)) BETWEEN 1 AND 160),
    objet            TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 500),
    depose_le        DATE NOT NULL,
    decision         TEXT CHECK (decision IS NULL OR decision IN ('rejete', 'annulation')),
    decide_le        DATE,
    saisi_par        UUID NOT NULL,
    saisi_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_recours_decision_chk CHECK ((decision IS NULL) = (decide_le IS NULL)),
    CONSTRAINT ent_election_recours_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE RESTRICT
);

-- Le mandat issu d'une élection porte son scrutin de délégués (2922) ou sa pièce : un élu d'une élection de ce lot
-- se reconnaît par `ent_election_siege.mandat_id`. La contrainte d'origine est élargie.
ALTER TABLE public.ent_mandat ADD COLUMN IF NOT EXISTS election_id UUID;
ALTER TABLE public.ent_mandat DROP CONSTRAINT IF EXISTS ent_mandat_piece_chk;
ALTER TABLE public.ent_mandat ADD CONSTRAINT ent_mandat_piece_chk
    CHECK (fondement <> 'election' OR piece_id IS NOT NULL OR scrutin_id IS NOT NULL OR election_id IS NOT NULL);
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_mandat_election_fk') THEN
        ALTER TABLE public.ent_mandat
            ADD CONSTRAINT ent_mandat_election_fk FOREIGN KEY (etablissement_id, election_id)
            REFERENCES public.ent_election (etablissement_id, id) ON DELETE RESTRICT;
    END IF;
END $$;

-- Liste figée : le corps électoral ne change plus, sauf par une décision sur réclamation (nouvelle ligne ou retrait).
CREATE OR REPLACE FUNCTION public.ent_election_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_TABLE_NAME = 'ent_election' THEN
        IF TG_OP = 'DELETE' THEN
            RAISE EXCEPTION 'une élection ne se supprime pas (46, §9)' USING ERRCODE = '42501';
        END IF;
        IF OLD.etat = 'annulee' THEN
            RAISE EXCEPTION 'élection annulée : elle ne change plus (46, §9)' USING ERRCODE = '42501';
        END IF;
        IF OLD.empreinte IS NOT NULL AND NEW.empreinte IS DISTINCT FROM OLD.empreinte THEN
            RAISE EXCEPTION 'la liste électorale figée ne se refige pas (R-IVD5)' USING ERRCODE = '42501';
        END IF;
        RETURN NEW;
    END IF;
    RAISE EXCEPTION '% : ajout seul (46, §9)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS ent_election_garde ON public.ent_election;
CREATE TRIGGER ent_election_garde BEFORE UPDATE OR DELETE ON public.ent_election
    FOR EACH ROW EXECUTE FUNCTION public.ent_election_garde();
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_election_departage', 'ent_election_emargement'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_garde', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_election_garde()', t || '_garde', t);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_election', 'ent_election_classe', 'ent_election_electeur', 'ent_election_reclamation',
                           'ent_election_liste', 'ent_election_candidat', 'ent_election_emargement', 'ent_election_saisie',
                           'ent_election_voix', 'ent_election_departage', 'ent_election_siege', 'ent_election_recours']);
