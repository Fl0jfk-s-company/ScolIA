-- 3032 — Socle 51, lot PBA10 : registre des déclarations de dérogation (travaux réglementés pour mineurs, 3 ans), avis d'aptitude
-- comme fait daté SANS contenu médical, formation à la sécurité, encadrant désigné, référents handicap et mobilité
-- (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §14.3, §20.8 ; PBA-227 à PBA-232 ; R-PBA25, R-PBA26).
-- Aucune colonne de santé, JSON ni tableau ; additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS public.ent_derogation_travaux (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lieu_libelle TEXT NOT NULL CHECK (char_length(btrim(lieu_libelle)) BETWEEN 1 AND 200),
    declaree_le DATE NOT NULL,
    -- Preuve de date certaine : pièce importée (R-PBA7), jamais son contenu.
    preuve_objet_id UUID NOT NULL,
    -- Échéance à 3 ans au plus (trois ans civils : 1096 jours au plus).
    echeance DATE NOT NULL,
    retiree_le DATE,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_derogation_travaux_echeance_chk CHECK (echeance > declaree_le AND echeance <= declaree_le + 1096),
    CONSTRAINT ent_derogation_travaux_retrait_chk CHECK (retiree_le IS NULL OR retiree_le >= declaree_le),
    CONSTRAINT ent_derogation_travaux_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_derogation_travaux_echeance_idx ON public.ent_derogation_travaux (etablissement_id, echeance);

CREATE TABLE IF NOT EXISTS public.ent_derogation_travaux_code (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    derogation_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (char_length(btrim(code)) BETWEEN 1 AND 60),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (derogation_id, code),
    CONSTRAINT ent_derogation_travaux_code_fk FOREIGN KEY (etablissement_id, derogation_id)
        REFERENCES public.ent_derogation_travaux (etablissement_id, id) ON DELETE RESTRICT
);

-- Avis d'aptitude : un FAIT daté (« apte aux travaux réglementés du lieu X jusqu'au … »). Aucune colonne de contenu médical.
CREATE TABLE IF NOT EXISTS public.ent_jeune_aptitude (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    derogation_id UUID NOT NULL,
    avis_le DATE NOT NULL,
    valide_jusqu_au DATE NOT NULL,
    formation_securite_le DATE,
    formation_formateur_user_id UUID,
    encadrant_personne_id UUID,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_jeune_aptitude_bornes_chk CHECK (valide_jusqu_au > avis_le),
    CONSTRAINT ent_jeune_aptitude_formation_chk CHECK ((formation_securite_le IS NULL) = (formation_formateur_user_id IS NULL)),
    CONSTRAINT ent_jeune_aptitude_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_jeune_aptitude_derogation_fk FOREIGN KEY (etablissement_id, derogation_id)
        REFERENCES public.ent_derogation_travaux (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_jeune_aptitude_encadrant_fk FOREIGN KEY (etablissement_id, encadrant_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_jeune_aptitude_eleve_idx ON public.ent_jeune_aptitude (etablissement_id, eleve_id, derogation_id, avis_le);

-- Référents du CFA / de l'UFA : un seul par nature à une date donnée.
CREATE TABLE IF NOT EXISTS public.ent_apprentissage_referent (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('handicap', 'mobilite')),
    personne_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_referent_bornes_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_apprentissage_referent_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_referent_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, nature WITH =, daterange(du, au, '[]') WITH &&)
);

-- Gardes : l'avis ne se réécrit pas (identité, dates) et ne se supprime pas ; seuls la formation et l'encadrant se complètent.
CREATE OR REPLACE FUNCTION public.ent_trg_jeune_aptitude_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'un avis d''aptitude ne se supprime pas';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.derogation_id IS DISTINCT FROM OLD.derogation_id OR NEW.avis_le IS DISTINCT FROM OLD.avis_le
       OR NEW.valide_jusqu_au IS DISTINCT FROM OLD.valide_jusqu_au THEN
        RAISE EXCEPTION 'avis d''aptitude : élève, dérogation et dates ne se réécrivent pas (nouvel avis)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_jeune_aptitude_garde ON public.ent_jeune_aptitude;
CREATE TRIGGER ent_jeune_aptitude_garde BEFORE UPDATE OR DELETE ON public.ent_jeune_aptitude
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_jeune_aptitude_garde();

-- La dérogation ne se supprime pas, sa déclaration ne se réécrit pas ; elle se retire (retiree_le) ou se renouvelle (nouvelle déclaration).
CREATE OR REPLACE FUNCTION public.ent_trg_derogation_travaux_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une déclaration de dérogation ne se supprime pas';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.declaree_le IS DISTINCT FROM OLD.declaree_le
       OR NEW.echeance IS DISTINCT FROM OLD.echeance OR NEW.preuve_objet_id IS DISTINCT FROM OLD.preuve_objet_id
       OR NEW.lieu_libelle IS DISTINCT FROM OLD.lieu_libelle THEN
        RAISE EXCEPTION 'déclaration de dérogation : seule la date de retrait se renseigne';
    END IF;
    IF OLD.retiree_le IS NOT NULL AND NEW.retiree_le IS DISTINCT FROM OLD.retiree_le THEN
        RAISE EXCEPTION 'déclaration de dérogation déjà retirée';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_derogation_travaux_garde ON public.ent_derogation_travaux;
CREATE TRIGGER ent_derogation_travaux_garde BEFORE UPDATE OR DELETE ON public.ent_derogation_travaux
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_derogation_travaux_garde();

SELECT ent_rls_poser(ARRAY['ent_derogation_travaux', 'ent_derogation_travaux_code', 'ent_jeune_aptitude', 'ent_apprentissage_referent']);
