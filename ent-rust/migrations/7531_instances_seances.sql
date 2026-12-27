-- 7531 — Socle 46, lots DEM5 et DEM6 : séances, ordre du jour, votes, procès-verbaux, délibérations et actes
-- (`46_INSTANCES.md` §10, §20.5, §20.6 ; R-IVD17 à R-IVD22). Additive.
--
-- * une séance porte sur UNE instance ; le quorum requis est figé à l'ouverture ; un vote est en ajout seul ;
-- * une délibération est numérotée par établissement et par exercice, son texte ne change JAMAIS (R-IVD21) :
--   seuls son état et ses dates de contrôle avancent ;
-- * le délai avant exécution d'un type d'acte est un réglage de l'établissement (défaut dans le code).

CREATE TABLE IF NOT EXISTS public.ent_seance (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    instance_id      UUID NOT NULL,
    numero           INTEGER NOT NULL CHECK (numero >= 1),
    date_seance      DATE NOT NULL,
    heure            TIME NOT NULL,
    lieu             TEXT CHECK (lieu IS NULL OR char_length(lieu) <= 160),
    urgence          BOOLEAN NOT NULL DEFAULT false,
    motif_urgence    TEXT CHECK (motif_urgence IS NULL OR char_length(motif_urgence) <= 300),
    sans_quorum_de   UUID,
    etat             TEXT NOT NULL DEFAULT 'preparation' CHECK (etat IN ('preparation', 'convoquee', 'ouverte', 'close', 'annulee')),
    convoquee_le     DATE,
    quorum_requis    INTEGER,
    ouverte_le       TIMESTAMPTZ,
    close_le         TIMESTAMPTZ,
    pv_texte         TEXT CHECK (pv_texte IS NULL OR char_length(pv_texte) <= 100000),
    pv_etat          TEXT NOT NULL DEFAULT 'absent' CHECK (pv_etat IN ('absent', 'projet', 'approuve')),
    pv_approuve_seance_id UUID,
    cree_par         UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_seance_urgence_chk CHECK (NOT urgence OR motif_urgence IS NOT NULL),
    CONSTRAINT ent_seance_numero_uq UNIQUE (etablissement_id, instance_id, numero),
    CONSTRAINT ent_seance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_seance_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_seance_sans_quorum_fk FOREIGN KEY (etablissement_id, sans_quorum_de)
        REFERENCES public.ent_seance (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_seance_point (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    seance_id        UUID NOT NULL,
    ordre            SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 100),
    intitule         TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 300 AND intitule !~ '[\r\n]'),
    nature           TEXT NOT NULL CHECK (nature IN ('information', 'debat', 'vote', 'approbation_pv', 'question_diverse')),
    objet_type       TEXT CHECK (objet_type IS NULL OR objet_type IN ('sortie', 'tarif', 'bareme', 'budget', 'dbm',
                        'compte_financier', 'reglement_interieur', 'convention', 'contrat', 'structure',
                        'politique_documentaire', 'projet_etablissement', 'projet_cvl', 'libre')),
    objet_id         UUID,
    projet_texte     TEXT CHECK (projet_texte IS NULL OR char_length(projet_texte) <= 20000),
    CONSTRAINT ent_seance_point_vote_chk CHECK ((nature = 'vote') = (objet_type IS NOT NULL)),
    CONSTRAINT ent_seance_point_ordre_uq UNIQUE (etablissement_id, seance_id, ordre),
    CONSTRAINT ent_seance_point_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_seance_point_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_seance (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_seance_presence (
    etablissement_id UUID NOT NULL,
    seance_id        UUID NOT NULL,
    mandat_id        UUID NOT NULL,
    statut           TEXT NOT NULL CHECK (statut IN ('present', 'excuse', 'absent', 'represente')),
    represente_par   UUID,
    saisi_par        UUID NOT NULL,
    saisi_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (seance_id, mandat_id),
    CONSTRAINT ent_seance_presence_procuration_chk CHECK ((statut = 'represente') = (represente_par IS NOT NULL)),
    CONSTRAINT ent_seance_presence_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_seance (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_seance_presence_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_seance_presence_porteur_fk FOREIGN KEY (etablissement_id, represente_par)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT
);

-- R-IVD18 : un membre intéressé se déporte du point.
CREATE TABLE IF NOT EXISTS public.ent_seance_deport (
    etablissement_id UUID NOT NULL,
    point_id         UUID NOT NULL,
    mandat_id        UUID NOT NULL,
    motif            TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    PRIMARY KEY (point_id, mandat_id),
    CONSTRAINT ent_seance_deport_point_fk FOREIGN KEY (etablissement_id, point_id)
        REFERENCES public.ent_seance_point (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_seance_deport_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_vote (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    point_id         UUID NOT NULL,
    mode             TEXT NOT NULL CHECK (mode IN ('main_levee', 'secret')),
    presents         INTEGER NOT NULL CHECK (presents >= 0),
    representes      INTEGER NOT NULL CHECK (representes >= 0),
    pour             INTEGER NOT NULL CHECK (pour >= 0),
    contre           INTEGER NOT NULL CHECK (contre >= 0),
    abstentions      INTEGER NOT NULL CHECK (abstentions >= 0),
    refus            INTEGER NOT NULL CHECK (refus >= 0),
    voix_preponderante BOOLEAN NOT NULL DEFAULT false,
    adopte           BOOLEAN NOT NULL,
    saisi_par        UUID NOT NULL,
    a                TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_vote_total_chk CHECK (pour + contre + abstentions + refus <= presents + representes),
    CONSTRAINT ent_vote_point_uq UNIQUE (etablissement_id, point_id),
    CONSTRAINT ent_vote_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_vote_point_fk FOREIGN KEY (etablissement_id, point_id)
        REFERENCES public.ent_seance_point (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_deliberation_compteur (
    etablissement_id UUID NOT NULL,
    exercice         INTEGER NOT NULL,
    dernier          INTEGER NOT NULL CHECK (dernier >= 0),
    PRIMARY KEY (etablissement_id, exercice)
);

CREATE TABLE IF NOT EXISTS public.ent_deliberation (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    instance_id      UUID NOT NULL,
    vote_id          UUID NOT NULL,
    exercice         INTEGER NOT NULL,
    numero           INTEGER NOT NULL CHECK (numero >= 1),
    intitule         TEXT NOT NULL,
    texte            TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 20000),
    objet_type       TEXT NOT NULL,
    objet_id         UUID,
    portee           TEXT NOT NULL DEFAULT 'decision' CHECK (portee IN ('decision', 'avis')),
    nominative       BOOLEAN NOT NULL DEFAULT false,
    adoptee          BOOLEAN NOT NULL,
    etat             TEXT NOT NULL CHECK (etat IN ('adoptee', 'rejetee', 'transmise', 'retiree', 'annulee')),
    transmise_le     DATE,
    accuse_ref       TEXT CHECK (accuse_ref IS NULL OR char_length(accuse_ref) <= 120),
    executoire_le    DATE,
    publiee_le       DATE,
    observation      TEXT CHECK (observation IS NULL OR char_length(observation) <= 2000),
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_deliberation_transmise_chk CHECK ((transmise_le IS NULL) = (executoire_le IS NULL)),
    -- R-IVD20 : rien ne s'applique avant d'être exécutoire.
    CONSTRAINT ent_deliberation_executoire_chk CHECK (executoire_le IS NULL OR executoire_le >= transmise_le),
    CONSTRAINT ent_deliberation_numero_uq UNIQUE (etablissement_id, exercice, numero),
    CONSTRAINT ent_deliberation_vote_uq UNIQUE (etablissement_id, vote_id),
    CONSTRAINT ent_deliberation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_deliberation_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_deliberation_vote_fk FOREIGN KEY (etablissement_id, vote_id)
        REFERENCES public.ent_vote (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_deliberation_objet_idx ON public.ent_deliberation (etablissement_id, objet_type, objet_id);

-- Réglage : délai (jours) entre la transmission et le caractère exécutoire, par type d'acte.
CREATE TABLE IF NOT EXISTS public.ent_acte_delai (
    etablissement_id UUID NOT NULL,
    objet_type       TEXT NOT NULL,
    delai_jours      SMALLINT NOT NULL CHECK (delai_jours BETWEEN 0 AND 90),
    modifie_par      UUID NOT NULL,
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, objet_type)
);

CREATE OR REPLACE FUNCTION public.ent_deliberation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_TABLE_NAME = 'ent_vote' OR TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : ni modifiable ni supprimable (R-IVD21)', TG_TABLE_NAME USING ERRCODE = '42501';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.instance_id, NEW.vote_id, NEW.exercice, NEW.numero, NEW.intitule, NEW.texte,
        NEW.objet_type, NEW.objet_id, NEW.portee, NEW.nominative, NEW.adoptee)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.instance_id, OLD.vote_id, OLD.exercice, OLD.numero, OLD.intitule,
        OLD.texte, OLD.objet_type, OLD.objet_id, OLD.portee, OLD.nominative, OLD.adoptee) THEN
        RAISE EXCEPTION 'le contenu d''une délibération ne change jamais (R-IVD21)' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_vote', 'ent_deliberation'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_garde', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_deliberation_garde()', t || '_garde', t);
    END LOOP;
END $$;

SELECT ent_rls_poser(ARRAY['ent_seance', 'ent_seance_point', 'ent_seance_presence', 'ent_seance_deport', 'ent_vote',
                           'ent_deliberation_compteur', 'ent_deliberation', 'ent_acte_delai']);
