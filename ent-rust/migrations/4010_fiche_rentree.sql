-- Socle 4 (dossier administratif), lot A8 « fiche de rentrée » — migration 4010 (plage 4000–4099).
-- Réf. : docs/socles/04_ADMINISTRATIF.md §8.10, ADM-63 à ADM-65 ; INS-38 de docs/socles/03_INSCRIPTIONS.md.
--
-- Une campagne par année scolaire (ouverte puis close). Une fiche par (campagne, titulaire) : elle couvre TOUS ses enfants
-- (table `_enfant`) et porte un état par section (table `_section`). La fiche ne redemande rien : « rien n'a changé »
-- (`inchange`) valide une section en un geste ; une correction (`modifie`) est un texte court lu par le secrétariat, qui la
-- saisit par la voie normale du dossier (aucune écriture directe dans les tables des personnes depuis la fiche).
-- Aucune colonne JSON, aucun tableau (D-036), aucun BYTEA. Additive et rejouable (E8). Fonctions à `search_path` fixé.

CREATE TABLE IF NOT EXISTS public.ent_fiche_rentree_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Même forme que `ent_inscription_campagne.annee_cible` (INS-38 les compare) : AAAA-AAAA.
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    statut TEXT NOT NULL DEFAULT 'ouverte',
    message TEXT CHECK (message IS NULL OR length(message) <= 1000),
    cloture_prevue_le DATE,
    ouverte_par UUID NOT NULL REFERENCES public.ent_user (id),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    close_par UUID REFERENCES public.ent_user (id),
    close_le TIMESTAMPTZ,
    CONSTRAINT ent_fiche_rentree_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_campagne_statut_chk CHECK (statut IN ('ouverte', 'close')),
    CONSTRAINT ent_fiche_rentree_campagne_close_chk CHECK ((statut = 'close') = (close_le IS NOT NULL))
);
-- Une seule campagne ouverte par année et par établissement.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fiche_rentree_campagne_ouverte_uq
    ON public.ent_fiche_rentree_campagne (etablissement_id, annee_scolaire) WHERE statut = 'ouverte';

CREATE TABLE IF NOT EXISTS public.ent_fiche_rentree_campagne_section (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    section TEXT NOT NULL,
    PRIMARY KEY (campagne_id, section),
    CONSTRAINT ent_fiche_rentree_campagne_section_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_fiche_rentree_campagne (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_campagne_section_chk CHECK (section IN
        ('coordonnees', 'adresse', 'responsables', 'urgence', 'remise', 'preferences', 'consentements', 'assurance'))
);

CREATE TABLE IF NOT EXISTS public.ent_fiche_rentree (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'a_faire',
    envoyee_le TIMESTAMPTZ,
    traitee_le TIMESTAMPTZ,
    traitee_par UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fiche_rentree_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_fiche_rentree_campagne (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_personne_uq UNIQUE (campagne_id, personne_id),
    CONSTRAINT ent_fiche_rentree_etat_chk CHECK (etat IN ('a_faire', 'en_cours', 'envoyee', 'traitee', 'dispensee')),
    CONSTRAINT ent_fiche_rentree_envoi_chk CHECK (etat NOT IN ('envoyee', 'traitee') OR envoyee_le IS NOT NULL),
    CONSTRAINT ent_fiche_rentree_traitee_chk CHECK ((etat = 'traitee') = (traitee_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_fiche_rentree_personne_idx
    ON public.ent_fiche_rentree (etablissement_id, personne_id, etat);
-- La fiche suit `fusionnee_dans` à la lecture (la personne d'origine n'est jamais réécrite) : retrouver les personnes
-- fusionnées dans une autre ne doit pas parcourir tout l'établissement à l'ouverture d'une campagne.
CREATE INDEX IF NOT EXISTS ent_personne_fusionnee_dans_idx
    ON public.ent_personne (etablissement_id, fusionnee_dans) WHERE fusionnee_dans IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_fiche_rentree_enfant (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (fiche_id, eleve_id),
    CONSTRAINT ent_fiche_rentree_enfant_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.ent_fiche_rentree (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_enfant_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_fiche_rentree_section (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    section TEXT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'a_faire',
    -- Texte court de la famille quand la section a changé ; lu par le secrétariat, jamais appliqué automatiquement.
    remarque TEXT CHECK (remarque IS NULL OR length(remarque) <= 1000),
    repondue_le TIMESTAMPTZ,
    PRIMARY KEY (fiche_id, section),
    CONSTRAINT ent_fiche_rentree_section_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.ent_fiche_rentree (etablissement_id, id),
    CONSTRAINT ent_fiche_rentree_section_code_chk CHECK (section IN
        ('coordonnees', 'adresse', 'responsables', 'urgence', 'remise', 'preferences', 'consentements', 'assurance')),
    CONSTRAINT ent_fiche_rentree_section_etat_chk CHECK (etat IN ('a_faire', 'inchange', 'modifie')),
    CONSTRAINT ent_fiche_rentree_section_remarque_chk CHECK (
        (etat = 'modifie') OR remarque IS NULL),
    CONSTRAINT ent_fiche_rentree_section_date_chk CHECK ((etat = 'a_faire') = (repondue_le IS NULL))
);

-- Une campagne close ne change plus ; une fiche envoyée ne se modifie que par le secrétariat (traitée, dispensée).
CREATE OR REPLACE FUNCTION public.ent_fiche_rentree_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR TG_OP = 'TRUNCATE' THEN
        RAISE EXCEPTION 'une fiche de rentrée ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id
       OR NEW.campagne_id <> OLD.campagne_id OR NEW.personne_id <> OLD.personne_id THEN
        RAISE EXCEPTION 'une fiche de rentrée garde sa campagne et son titulaire' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_fiche_rentree_garde_ligne ON public.ent_fiche_rentree;
CREATE TRIGGER ent_fiche_rentree_garde_ligne BEFORE UPDATE OR DELETE ON public.ent_fiche_rentree
    FOR EACH ROW EXECUTE FUNCTION public.ent_fiche_rentree_garde();
DROP TRIGGER IF EXISTS ent_fiche_rentree_sans_truncate ON public.ent_fiche_rentree;
CREATE TRIGGER ent_fiche_rentree_sans_truncate BEFORE TRUNCATE ON public.ent_fiche_rentree
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_fiche_rentree_garde();

SELECT public.ent_rls_poser(ARRAY[
    'ent_fiche_rentree_campagne',
    'ent_fiche_rentree_campagne_section',
    'ent_fiche_rentree',
    'ent_fiche_rentree_enfant',
    'ent_fiche_rentree_section'
]);
