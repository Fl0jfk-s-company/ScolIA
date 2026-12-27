-- 7305 — Socle 43, lot PS4 : association sportive (`docs/socles/43_PERISCOLAIRE_TRANSPORTS.md`).
--
-- Adhésion annuelle (autorisation d'un titulaire de l'autorité parentale, ou de l'élève majeur), équipes et créneaux,
-- rencontres et compétitions (UNSS), convocations (réponse, présence, résultat). La cotisation est une donnée : aucun
-- encaissement n'est tenu ici (le module finances reste seul). Aucune donnée de santé : l'aptitude est lue à la volée
-- dans le module santé et jamais recopiée. Les faits ne se suppriment pas. Additive et rejouable.

-- Cotisation annuelle demandée (saison = année civile de la rentrée).
CREATE TABLE IF NOT EXISTS public.ent_as_saison (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    saison SMALLINT NOT NULL CHECK (saison BETWEEN 2000 AND 2200),
    cotisation_centimes INTEGER CHECK (cotisation_centimes IS NULL OR cotisation_centimes BETWEEN 0 AND 100000),
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_as_saison_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_saison_annee_uq UNIQUE (etablissement_id, saison)
);

CREATE TABLE IF NOT EXISTS public.ent_as_adhesion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    saison SMALLINT NOT NULL CHECK (saison BETWEEN 2000 AND 2200),
    etat TEXT NOT NULL CHECK (etat IN ('attente_autorisation', 'valide', 'retiree')),
    -- Montant dû, copié de la saison : une donnée, pas un paiement.
    cotisation_centimes INTEGER CHECK (cotisation_centimes IS NULL OR cotisation_centimes BETWEEN 0 AND 100000),
    autorisee_le DATE,
    autorisation_source TEXT CHECK (autorisation_source IS NULL OR autorisation_source IN ('famille', 'secretariat', 'majeur')),
    autorisee_par UUID,
    retiree_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_as_adhesion_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_adhesion_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_as_adhesion_autorisation_chk CHECK (etat <> 'valide' OR (autorisee_le IS NOT NULL AND autorisation_source IS NOT NULL)),
    CONSTRAINT ent_as_adhesion_retrait_chk CHECK ((etat = 'retiree') = (retiree_le IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_as_adhesion_en_cours_uq
    ON public.ent_as_adhesion (etablissement_id, eleve_id, saison) WHERE etat <> 'retiree';

CREATE TABLE IF NOT EXISTS public.ent_as_equipe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    saison SMALLINT NOT NULL CHECK (saison BETWEEN 2000 AND 2200),
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 100),
    sport TEXT NOT NULL CHECK (length(btrim(sport)) BETWEEN 1 AND 60),
    categorie TEXT NOT NULL CHECK (categorie IN ('benjamins', 'minimes', 'cadets', 'juniors_seniors', 'mixte')),
    encadrant_agent_id UUID,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_as_equipe_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_equipe_code_uq UNIQUE (etablissement_id, saison, code),
    CONSTRAINT ent_as_equipe_agent_fk FOREIGN KEY (etablissement_id, encadrant_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_as_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    equipe_id UUID NOT NULL,
    jour_semaine SMALLINT NOT NULL CHECK (jour_semaine BETWEEN 1 AND 7),
    heure_debut TIME NOT NULL,
    heure_fin TIME NOT NULL,
    lieu TEXT NOT NULL CHECK (length(btrim(lieu)) BETWEEN 1 AND 100),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_as_creneau_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_creneau_heures_chk CHECK (heure_fin > heure_debut),
    CONSTRAINT ent_as_creneau_equipe_fk FOREIGN KEY (etablissement_id, equipe_id)
        REFERENCES public.ent_as_equipe (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_as_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    equipe_id UUID NOT NULL,
    adhesion_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_as_membre_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_membre_equipe_fk FOREIGN KEY (etablissement_id, equipe_id)
        REFERENCES public.ent_as_equipe (etablissement_id, id),
    CONSTRAINT ent_as_membre_adhesion_fk FOREIGN KEY (etablissement_id, adhesion_id)
        REFERENCES public.ent_as_adhesion (etablissement_id, id),
    CONSTRAINT ent_as_membre_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_as_membre_en_cours_uq
    ON public.ent_as_membre (etablissement_id, equipe_id, eleve_id) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_as_rencontre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    equipe_id UUID NOT NULL,
    genre TEXT NOT NULL CHECK (genre IN ('entrainement', 'rencontre', 'competition')),
    cadre TEXT NOT NULL CHECK (cadre IN ('unss', 'interne', 'amical', 'autre')),
    niveau TEXT CHECK (niveau IS NULL OR niveau IN ('district', 'departemental', 'academique', 'national')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 100),
    lieu TEXT NOT NULL CHECK (length(btrim(lieu)) BETWEEN 1 AND 100),
    jour DATE NOT NULL,
    heure_rdv TIME NOT NULL,
    heure_retour TIME,
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'annulee', 'terminee')),
    resultat TEXT CHECK (resultat IS NULL OR length(resultat) <= 200),
    classement SMALLINT CHECK (classement IS NULL OR classement BETWEEN 1 AND 999),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_as_rencontre_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_rencontre_equipe_fk FOREIGN KEY (etablissement_id, equipe_id)
        REFERENCES public.ent_as_equipe (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_as_rencontre_jour_idx ON public.ent_as_rencontre (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_as_convocation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rencontre_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('participant', 'officiel')),
    reponse TEXT CHECK (reponse IS NULL OR reponse IN ('confirme', 'indisponible')),
    reponse_le TIMESTAMPTZ,
    reponse_par UUID,
    presence TEXT CHECK (presence IS NULL OR presence IN ('present', 'absent', 'excuse')),
    performance TEXT CHECK (performance IS NULL OR length(performance) <= 80),
    rang SMALLINT CHECK (rang IS NULL OR rang BETWEEN 1 AND 999),
    saisie_par UUID,
    annulee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_as_convocation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_as_convocation_eleve_uq UNIQUE (etablissement_id, rencontre_id, eleve_id),
    CONSTRAINT ent_as_convocation_rencontre_fk FOREIGN KEY (etablissement_id, rencontre_id)
        REFERENCES public.ent_as_rencontre (etablissement_id, id),
    CONSTRAINT ent_as_convocation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_as_convocation_eleve_idx ON public.ent_as_convocation (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.ent_as_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '%: aucune suppression (historique conservé)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id THEN
        RAISE EXCEPTION '%: identité figée', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_as_adhesion' THEN
        IF NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.saison IS DISTINCT FROM OLD.saison THEN
            RAISE EXCEPTION 'ent_as_adhesion : élève et saison ne changent pas' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_as_convocation' THEN
        IF NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.rencontre_id IS DISTINCT FROM OLD.rencontre_id THEN
            RAISE EXCEPTION 'ent_as_convocation : élève et rencontre ne changent pas' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_as_adhesion_garde_trg ON public.ent_as_adhesion;
CREATE TRIGGER ent_as_adhesion_garde_trg BEFORE UPDATE OR DELETE ON public.ent_as_adhesion FOR EACH ROW EXECUTE FUNCTION public.ent_as_garde();
DROP TRIGGER IF EXISTS ent_as_convocation_garde_trg ON public.ent_as_convocation;
CREATE TRIGGER ent_as_convocation_garde_trg BEFORE UPDATE OR DELETE ON public.ent_as_convocation FOR EACH ROW EXECUTE FUNCTION public.ent_as_garde();
DROP TRIGGER IF EXISTS ent_as_membre_garde_trg ON public.ent_as_membre;
CREATE TRIGGER ent_as_membre_garde_trg BEFORE DELETE ON public.ent_as_membre FOR EACH ROW EXECUTE FUNCTION public.ent_as_garde();
DROP TRIGGER IF EXISTS ent_as_rencontre_garde_trg ON public.ent_as_rencontre;
CREATE TRIGGER ent_as_rencontre_garde_trg BEFORE DELETE ON public.ent_as_rencontre FOR EACH ROW EXECUTE FUNCTION public.ent_as_garde();

SELECT public.ent_rls_poser(ARRAY[
    'ent_as_saison', 'ent_as_adhesion', 'ent_as_equipe', 'ent_as_creneau', 'ent_as_membre', 'ent_as_rencontre',
    'ent_as_convocation']);
