-- 2460 — Socle 23, lot B0 (correctifs urgents, `23_BULLETINS.md` §2, BD1 et BD5).
-- BD1 : la décision du conseil pour un élève (appréciation, mention, décision, avis d'orientation) était écrasée sans trace et
--       restait modifiable après le conseil. Désormais : (1) l'ancienne valeur va à un journal en ajout seul à chaque
--       changement ; (2) une décision déjà prise d'un conseil « tenu » ne se modifie plus (la réouverture motivée viendra avec le lot B1).
-- BD5 : supprimer un vœu effaçait en cascade l'avis du conseil et la réponse de la famille ; la cascade devient RESTRICT.
-- Additive et rejouable. Aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_conseil_classe_dossier_journal (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    conseil_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    appreciation TEXT NOT NULL,
    mention TEXT,
    decision_code TEXT,
    avis_orientation TEXT,
    decide_le TIMESTAMPTZ,
    decide_par_user_id UUID,
    remplace_par_user_id UUID,
    remplace_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_conseil_dossier_journal_idx
    ON public.ent_conseil_classe_dossier_journal (etablissement_id, dossier_id, remplace_le);
CREATE INDEX IF NOT EXISTS ent_conseil_dossier_journal_eleve_idx
    ON public.ent_conseil_classe_dossier_journal (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.ent_conseil_dossier_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_conseil_classe_dossier_journal : journal en ajout seul' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_conseil_dossier_journal_garde ON public.ent_conseil_classe_dossier_journal;
CREATE TRIGGER ent_conseil_dossier_journal_garde BEFORE UPDATE OR DELETE ON public.ent_conseil_classe_dossier_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_conseil_dossier_ajout_seul();

CREATE OR REPLACE FUNCTION public.ent_conseil_dossier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_statut TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_conseil_classe_dossier : la décision d''un conseil ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    SELECT statut INTO v_statut FROM public.ent_conseil_classe WHERE id = NEW.conseil_id;
    IF TG_OP = 'INSERT' THEN
        -- Le dossier d'un élève peut encore s'ouvrir après la tenue (voie historique « tenir puis décider ») : seule une décision
        -- DÉJÀ prise se verrouille. La réouverture motivée et la clôture complète viendront avec le lot B1.
        RETURN NEW;
    END IF;
    -- UPDATE : le conseil ne change pas (l'élève peut changer : fusion de deux fiches) ; rien ne bouge une fois le conseil tenu.
    IF NEW.conseil_id IS DISTINCT FROM OLD.conseil_id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id THEN
        RAISE EXCEPTION 'ent_conseil_classe_dossier : le conseil ne change pas' USING ERRCODE = '23514';
    END IF;
    IF (NEW.appreciation IS DISTINCT FROM OLD.appreciation OR NEW.mention IS DISTINCT FROM OLD.mention
        OR NEW.decision_code IS DISTINCT FROM OLD.decision_code OR NEW.avis_orientation IS DISTINCT FROM OLD.avis_orientation
        OR NEW.decision_texte IS DISTINCT FROM OLD.decision_texte) THEN
        IF v_statut = 'tenu' AND OLD.decided_at IS NOT NULL THEN
            RAISE EXCEPTION 'ent_conseil_classe_dossier : conseil tenu, la décision ne se modifie plus sans réouverture motivée' USING ERRCODE = '23514';
        END IF;
        INSERT INTO public.ent_conseil_classe_dossier_journal (
            etablissement_id, dossier_id, conseil_id, eleve_id, appreciation, mention, decision_code, avis_orientation,
            decide_le, decide_par_user_id, remplace_par_user_id
        ) VALUES (
            OLD.etablissement_id, OLD.id, OLD.conseil_id, OLD.eleve_id, OLD.appreciation, OLD.mention, OLD.decision_code,
            OLD.avis_orientation, OLD.decided_at, OLD.decided_by_user_id, NEW.decided_by_user_id
        );
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_conseil_dossier_garde ON public.ent_conseil_classe_dossier;
CREATE TRIGGER ent_conseil_dossier_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_conseil_classe_dossier
    FOR EACH ROW EXECUTE FUNCTION public.ent_conseil_dossier_garde();

-- BD5 : un vœu se retire, il ne se supprime pas quand un avis du conseil s'y rattache.
ALTER TABLE public.ent_orientation_avis DROP CONSTRAINT IF EXISTS ent_orientation_avis_voeu_id_fkey;
ALTER TABLE public.ent_orientation_avis
    ADD CONSTRAINT ent_orientation_avis_voeu_id_fkey FOREIGN KEY (voeu_id) REFERENCES public.ent_voeu_inscription (id) ON DELETE RESTRICT;

SELECT ent_rls_poser(ARRAY['ent_conseil_classe_dossier_journal']);
