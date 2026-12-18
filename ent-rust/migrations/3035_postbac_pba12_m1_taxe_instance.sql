-- 3035 — Socle 51, lot PBA12-M1 (dépend de 2921, instances du socle 46) : taxe d'apprentissage (habilitation annuelle, versements annoncés et reçus) et participation de
-- l'UFA au conseil de perfectionnement du CFA partenaire (réunions, participants, présence). Valable quel que soit le modèle
-- (L6241-5) ; les parties M2 de PBA12 (Qualiopi, BPF, SIFA) ne sont pas ici. R-PBA38 : AUCUNE donnée d'apprenant dans ces tables.
-- Additive et rejouable ; sans colonne JSON ni tableau ; les fonctions fixent leur `search_path`.

-- Habilitation d'une campagne de taxe (une par établissement et par année de campagne) : l'état n'avance que dans un sens.
CREATE TABLE IF NOT EXISTS public.ent_taxe_apprentissage_habilitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne SMALLINT NOT NULL CHECK (campagne BETWEEN 2024 AND 2100),
    statut TEXT NOT NULL DEFAULT 'a_deposer' CHECK (statut IN ('a_deposer', 'deposee', 'habilitee', 'refusee')),
    deposee_le DATE,
    decision_le DATE,
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 1 AND 80),
    preuve_objet_id UUID,
    deposee_par_user_id UUID,
    decide_par_user_id UUID,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_taxe_habilitation_uq UNIQUE (etablissement_id, campagne),
    CONSTRAINT ent_taxe_habilitation_dates_chk CHECK (
        (statut = 'a_deposer' AND deposee_le IS NULL AND decision_le IS NULL)
        OR (statut = 'deposee' AND deposee_le IS NOT NULL AND decision_le IS NULL)
        OR (statut IN ('habilitee', 'refusee') AND deposee_le IS NOT NULL AND decision_le IS NOT NULL AND decision_le >= deposee_le)
    )
);

-- Versement : annoncé (verseur, montant) puis reçu une seule fois ; aucune donnée d'apprenant.
CREATE TABLE IF NOT EXISTS public.ent_taxe_apprentissage_versement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne SMALLINT NOT NULL CHECK (campagne BETWEEN 2024 AND 2100),
    verseur_libelle TEXT NOT NULL CHECK (char_length(btrim(verseur_libelle)) BETWEEN 1 AND 200),
    verseur_siret TEXT CHECK (verseur_siret IS NULL OR verseur_siret ~ '^[0-9]{14}$'),
    unite_id UUID,
    montant_annonce_centimes BIGINT NOT NULL CHECK (montant_annonce_centimes > 0 AND montant_annonce_centimes < 100000000000),
    annonce_le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 1 AND 80),
    recu_le DATE,
    recu_par_user_id UUID,
    montant_recu_centimes BIGINT CHECK (montant_recu_centimes IS NULL OR (montant_recu_centimes > 0 AND montant_recu_centimes < 100000000000)),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_taxe_versement_recu_chk CHECK ((recu_le IS NULL) = (montant_recu_centimes IS NULL)),
    CONSTRAINT ent_taxe_versement_recu_date_chk CHECK (recu_le IS NULL OR recu_le >= annonce_le),
    CONSTRAINT ent_taxe_versement_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT
);
-- Un même versement annoncé deux fois (même verseur, même référence, même campagne) est refusé : le doublon serait irréparable.
CREATE UNIQUE INDEX IF NOT EXISTS ent_taxe_versement_ref_uq ON public.ent_taxe_apprentissage_versement (etablissement_id, campagne, lower(verseur_libelle), reference) WHERE reference IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_taxe_versement_campagne_idx ON public.ent_taxe_apprentissage_versement (etablissement_id, campagne, annonce_le);

-- Réunion du conseil de perfectionnement d'un CFA partenaire, à laquelle l'UFA participe.
CREATE TABLE IF NOT EXISTS public.ent_perfectionnement_reunion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cfa_partenaire_id UUID NOT NULL,
    reunion_le DATE NOT NULL,
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 300),
    compte_rendu_objet_id UUID,
    -- Instance du socle 46 (facultatif) : ses membres en exercice à la date de la réunion peuvent être convoqués d'un geste.
    instance_id UUID,
    annulee_le DATE,
    annulee_par_user_id UUID,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_perfectionnement_reunion_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_perfectionnement_reunion_cfa_fk FOREIGN KEY (etablissement_id, cfa_partenaire_id)
        REFERENCES public.ent_cfa_partenaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_perfectionnement_reunion_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_perfectionnement_reunion_date_idx ON public.ent_perfectionnement_reunion (etablissement_id, reunion_le);

-- Participants (personnels de l'établissement) : convoqué, puis présent, excusé ou absent.
CREATE TABLE IF NOT EXISTS public.ent_perfectionnement_participant (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reunion_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    qualite TEXT NOT NULL CHECK (qualite IN ('representant_ufa', 'enseignant', 'direction', 'autre')),
    presence TEXT NOT NULL DEFAULT 'convoque' CHECK (presence IN ('convoque', 'present', 'excuse', 'absent')),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (reunion_id, personne_id),
    CONSTRAINT ent_perfectionnement_participant_reunion_fk FOREIGN KEY (etablissement_id, reunion_id)
        REFERENCES public.ent_perfectionnement_reunion (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_perfectionnement_participant_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

-- Gardes : l'habilitation ne recule pas ; le versement annoncé ne se réécrit pas et le reçu se pose une fois ; rien ne se supprime ;
-- une réunion se corrige (objet, compte rendu) ou s'annule, sans changer de CFA ni de date.
CREATE OR REPLACE FUNCTION public.ent_trg_taxe_habilitation_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une habilitation de taxe d''apprentissage ne se supprime pas';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.campagne IS DISTINCT FROM OLD.campagne THEN
        RAISE EXCEPTION 'habilitation : établissement et campagne ne se réécrivent pas';
    END IF;
    IF OLD.statut IN ('habilitee', 'refusee') AND (NEW.statut IS DISTINCT FROM OLD.statut OR NEW.decision_le IS DISTINCT FROM OLD.decision_le
        OR NEW.deposee_le IS DISTINCT FROM OLD.deposee_le OR NEW.reference IS DISTINCT FROM OLD.reference
        OR NEW.preuve_objet_id IS DISTINCT FROM OLD.preuve_objet_id) THEN
        RAISE EXCEPTION 'habilitation : décision définitive';
    END IF;
    -- Étapes permises : à déposer vers déposée, déposée vers habilitée ou refusée ; le dépôt ne se réécrit pas.
    IF NEW.statut IS DISTINCT FROM OLD.statut AND NOT ((OLD.statut = 'a_deposer' AND NEW.statut = 'deposee')
        OR (OLD.statut = 'deposee' AND NEW.statut IN ('habilitee', 'refusee'))) THEN
        RAISE EXCEPTION 'habilitation : étape non permise (déjà passée ou sautée)';
    END IF;
    IF OLD.statut = 'deposee' AND (NEW.deposee_le IS DISTINCT FROM OLD.deposee_le OR NEW.reference IS DISTINCT FROM OLD.reference
        OR NEW.preuve_objet_id IS DISTINCT FROM OLD.preuve_objet_id) THEN
        RAISE EXCEPTION 'habilitation : un dépôt ne se réécrit pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_taxe_habilitation_garde ON public.ent_taxe_apprentissage_habilitation;
CREATE TRIGGER ent_taxe_habilitation_garde BEFORE UPDATE OR DELETE ON public.ent_taxe_apprentissage_habilitation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_taxe_habilitation_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_taxe_versement_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'un versement de taxe d''apprentissage ne se supprime pas';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.campagne IS DISTINCT FROM OLD.campagne
       OR NEW.verseur_libelle IS DISTINCT FROM OLD.verseur_libelle OR NEW.verseur_siret IS DISTINCT FROM OLD.verseur_siret
       OR NEW.unite_id IS DISTINCT FROM OLD.unite_id OR NEW.montant_annonce_centimes IS DISTINCT FROM OLD.montant_annonce_centimes
       OR NEW.annonce_le IS DISTINCT FROM OLD.annonce_le OR NEW.reference IS DISTINCT FROM OLD.reference THEN
        RAISE EXCEPTION 'versement annoncé : seule la réception se renseigne';
    END IF;
    IF OLD.recu_le IS NOT NULL THEN
        RAISE EXCEPTION 'versement déjà reçu : la réception ne se réécrit pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_taxe_versement_garde ON public.ent_taxe_apprentissage_versement;
CREATE TRIGGER ent_taxe_versement_garde BEFORE UPDATE OR DELETE ON public.ent_taxe_apprentissage_versement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_taxe_versement_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_perfectionnement_reunion_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'une réunion du conseil de perfectionnement ne se supprime pas (elle s''annule)';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.cfa_partenaire_id IS DISTINCT FROM OLD.cfa_partenaire_id OR NEW.reunion_le IS DISTINCT FROM OLD.reunion_le
       OR NEW.instance_id IS DISTINCT FROM OLD.instance_id THEN
        RAISE EXCEPTION 'réunion : CFA et date ne se réécrivent pas (annuler puis recréer)';
    END IF;
    IF OLD.annulee_le IS NOT NULL AND NEW.annulee_le IS DISTINCT FROM OLD.annulee_le THEN
        RAISE EXCEPTION 'réunion déjà annulée';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_perfectionnement_reunion_garde ON public.ent_perfectionnement_reunion;
CREATE TRIGGER ent_perfectionnement_reunion_garde BEFORE UPDATE OR DELETE ON public.ent_perfectionnement_reunion
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_perfectionnement_reunion_garde();

SELECT ent_rls_poser(ARRAY['ent_taxe_apprentissage_habilitation', 'ent_taxe_apprentissage_versement', 'ent_perfectionnement_reunion', 'ent_perfectionnement_participant']);
