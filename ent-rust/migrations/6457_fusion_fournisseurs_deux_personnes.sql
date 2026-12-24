-- 6457 — Socle 48 (comptabilité) : la fusion de deux fiches fournisseur se fait à deux personnes (R-CG23, audit du 2026-12-22, 07-04).
-- Fusionner rattache les factures non approuvées d'une fiche à une autre : elles seront payées sur l'IBAN de la fiche qui absorbe. Une seule
-- personne ne doit donc pas pouvoir changer ainsi leur bénéficiaire. La fusion se propose, puis une autre personne la confirme en voyant les
-- deux IBAN (masqués) ; l'IBAN validé de chaque fiche est noté à la proposition et relu à la confirmation. Réglage par établissement,
-- coché par défaut, pour l'école dont une seule personne tient la comptabilité. Additive et rejouable.

ALTER TABLE public.ent_cg_achat_parametre
    ADD COLUMN IF NOT EXISTS fusion_deux_personnes BOOLEAN NOT NULL DEFAULT true;

CREATE TABLE IF NOT EXISTS public.ent_cg_fournisseur_fusion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    source_id UUID NOT NULL,
    cible_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 300),
    -- Coordonnées bancaires validées de chaque fiche, telles que vues à la proposition.
    banque_source_id UUID,
    banque_cible_id UUID,
    -- Faux : l'établissement avait décoché la double validation, la fusion s'est faite en une fois.
    deux_personnes BOOLEAN NOT NULL,
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'confirmee', 'refusee', 'annulee')),
    propose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    propose_le TIMESTAMPTZ NOT NULL,
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(btrim(motif_decision)) BETWEEN 1 AND 300),
    CONSTRAINT ent_cg_fournisseur_fusion_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_fournisseur_fusion_source_fk FOREIGN KEY (etablissement_id, source_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_fusion_cible_fk FOREIGN KEY (etablissement_id, cible_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_fusion_banque_source_fk FOREIGN KEY (etablissement_id, banque_source_id)
        REFERENCES public.ent_cg_fournisseur_banque (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_fusion_banque_cible_fk FOREIGN KEY (etablissement_id, banque_cible_id)
        REFERENCES public.ent_cg_fournisseur_banque (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_fusion_distinctes_chk CHECK (source_id <> cible_id),
    CONSTRAINT ent_cg_fournisseur_fusion_decision_chk CHECK (
        (etat = 'proposee') = (decide_par_user_id IS NULL) AND (decide_par_user_id IS NULL) = (decide_le IS NULL)),
    CONSTRAINT ent_cg_fournisseur_fusion_refus_chk CHECK (etat <> 'refusee' OR motif_decision IS NOT NULL),
    -- La base elle-même refuse qu'une personne confirme sa propre proposition.
    CONSTRAINT ent_cg_fournisseur_fusion_separation_chk CHECK (
        etat <> 'confirmee' OR NOT deux_personnes OR decide_par_user_id <> propose_par_user_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_fournisseur_fusion_attente_uq ON public.ent_cg_fournisseur_fusion (etablissement_id, source_id)
    WHERE etat = 'proposee';
CREATE INDEX IF NOT EXISTS ent_cg_fournisseur_fusion_cible_idx ON public.ent_cg_fournisseur_fusion (etablissement_id, cible_id);

-- Une proposition se décide une fois ; ce qui a été proposé ne change pas ; rien ne se supprime.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_fournisseur_fusion_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'fusion de fournisseurs : une proposition ne se supprime pas';
    END IF;
    IF OLD.etat <> 'proposee' THEN
        RAISE EXCEPTION 'fusion de fournisseurs : décision définitive';
    END IF;
    IF (OLD.id, OLD.etablissement_id, OLD.source_id, OLD.cible_id, OLD.motif, OLD.banque_source_id, OLD.banque_cible_id, OLD.deux_personnes,
        OLD.propose_par_user_id, OLD.propose_le)
       IS DISTINCT FROM (NEW.id, NEW.etablissement_id, NEW.source_id, NEW.cible_id, NEW.motif, NEW.banque_source_id, NEW.banque_cible_id,
        NEW.deux_personnes, NEW.propose_par_user_id, NEW.propose_le) THEN
        RAISE EXCEPTION 'fusion de fournisseurs : une proposition ne se modifie pas';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_cg_fournisseur_fusion_garde ON public.ent_cg_fournisseur_fusion;
CREATE TRIGGER ent_cg_fournisseur_fusion_garde BEFORE UPDATE OR DELETE ON public.ent_cg_fournisseur_fusion
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_fournisseur_fusion_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_fournisseur_fusion']);

-- Gestes : liste fermée du journal, relue dans la contrainte courante (même façon de faire que 2967).
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['fournisseur_fusion_proposee', 'fournisseur_fusion_refusee', 'fournisseur_fusion_annulee'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
