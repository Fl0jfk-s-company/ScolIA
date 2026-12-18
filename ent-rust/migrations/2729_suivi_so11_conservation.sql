-- 2729 — Socle 36, lot SO11 « conservation » (36_SUIVI_SOCIAL.md §18, SOC-240, SOC-242, SOC-243 ; R-SOC23 ; CSOC-24).
--
-- * `ent_sui_destruction` : journal des destructions, **sans aucun contenu** (catégorie, identifiant de l'objet détruit, échéance,
--   auteur) ; ajout seul, **hors rétention**, et rejoué après une restauration de sauvegarde (R-SOC23, CSOC-24).
-- * `ent_sui_conservation_duree` : durées de conservation de l'établissement, par catégorie (mois) ; **propositions à valider par
--   le DPO et un juriste** : tant qu'aucune durée n'est fixée, la valeur proposée par la conception s'applique.
-- * Les tables du socle 36 restent en ajout seul : la **seule** exception est une suppression faite dans une transaction qui a posé
--   `ent.sui_destruction = 'on'` (destruction à l'échéance, décision humaine tracée, ou rejeu). Mise à jour et TRUNCATE restent interdits.
-- Additive et rejouable. Règle 38 : fin de tableau.

CREATE OR REPLACE FUNCTION public.ent_trg_sui_ajout_seul() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' AND COALESCE(current_setting('ent.sui_destruction', true), '') = 'on' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE FUNCTION public.ent_trg_ip_ajout_seul() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' AND COALESCE(current_setting('ent.sui_destruction', true), '') = 'on' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

-- Rendez-vous : même exception pour la destruction.
CREATE OR REPLACE FUNCTION public.ent_trg_sui_rdv_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' AND COALESCE(current_setting('ent.sui_destruction', true), '') = 'on' THEN
        RETURN OLD;
    END IF;
    IF TG_OP IN ('DELETE', 'TRUNCATE') THEN
        RAISE EXCEPTION 'ent_sui_rdv : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.demande_id IS DISTINCT FROM OLD.demande_id
       OR NEW.professionnel_user_id IS DISTINCT FROM OLD.professionnel_user_id
       OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_sui_rdv : seul l''état change' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
        (OLD.etat = 'propose' AND NEW.etat IN ('confirme', 'annule'))
        OR (OLD.etat = 'confirme' AND NEW.etat IN ('annule', 'absent', 'tenu'))) THEN
        RAISE EXCEPTION 'ent_sui_rdv : transition % -> % refusée', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;

CREATE TABLE IF NOT EXISTS public.ent_sui_destruction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN ('preoccupation_sans_suite', 'demande', 'rdv', 'journal_acces')),
    -- Objet détruit ; vide pour le journal des accès, détruit par période (`avant`).
    objet_id UUID,
    avant TIMESTAMPTZ,
    echeance TIMESTAMPTZ NOT NULL,
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_destruction_cible_chk CHECK ((categorie = 'journal_acces') = (objet_id IS NULL AND avant IS NOT NULL)
        OR (categorie <> 'journal_acces' AND objet_id IS NOT NULL AND avant IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_sui_destruction_idx ON public.ent_sui_destruction (etablissement_id, le);

CREATE TABLE IF NOT EXISTS public.ent_sui_conservation_duree (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN ('preoccupation_sans_suite', 'demande', 'rdv', 'journal_acces')),
    mois INTEGER NOT NULL CHECK (mois BETWEEN 1 AND 240),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, categorie)
);

DROP TRIGGER IF EXISTS ent_sui_destruction_ajout_seul ON public.ent_sui_destruction;
CREATE TRIGGER ent_sui_destruction_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_sui_destruction
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();
DROP TRIGGER IF EXISTS ent_sui_destruction_truncate ON public.ent_sui_destruction;
CREATE TRIGGER ent_sui_destruction_truncate BEFORE TRUNCATE ON public.ent_sui_destruction
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sui_destruction', 'ent_sui_conservation_duree']);
