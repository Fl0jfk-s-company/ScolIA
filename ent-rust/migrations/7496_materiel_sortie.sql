-- 7496 — Socle 44, sortie de l'inventaire (conception 44 §8.5 ; R-RM3, R-RM4, R-RM8 ; CRM-20 à CRM-22).
-- Un bien ne devient « réformé » que par une sortie enregistrée : décision (référence et date), effacement attesté du
-- matériel numérique, propriétaire ; sinon dérogation motivée de la direction. Exigences réglables, activées par défaut.
-- Le déclencheur ferme tout autre chemin d'écriture. Aucune donnée d'élève. Additive et rejouable. RLS posée.

ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS proprietaire TEXT
    CHECK (proprietaire IS NULL OR proprietaire IN ('etablissement', 'collectivite', 'organisme_gestion'));
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS reforme_proposee_le TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS public.ent_materiel_sortie_effacement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    methode TEXT NOT NULL CHECK (methode IN ('reinitialisation', 'effacement_certifie', 'destruction_support', 'sans_donnees')),
    efface_le DATE NOT NULL,
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_sortie_effacement_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_sortie_effacement_idx
    ON public.ent_materiel_sortie_effacement (etablissement_id, bien_id, cree_le);

CREATE TABLE IF NOT EXISTS public.ent_materiel_sortie_bien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    devenir TEXT NOT NULL CHECK (devenir IN ('rebut', 'd3e', 'don', 'cession', 'transfert', 'desaffectation')),
    sorti_le DATE NOT NULL,
    proprietaire TEXT CHECK (proprietaire IS NULL OR proprietaire IN ('etablissement', 'collectivite', 'organisme_gestion')),
    decision_type TEXT CHECK (decision_type IS NULL OR decision_type IN
        ('deliberation_ca', 'decision_organisme', 'decision_collectivite')),
    decision_reference TEXT CHECK (decision_reference IS NULL OR char_length(btrim(decision_reference)) BETWEEN 1 AND 120),
    decision_date DATE,
    effacement_id UUID REFERENCES public.ent_materiel_sortie_effacement (id) ON DELETE RESTRICT,
    manques TEXT[] NOT NULL DEFAULT '{}',
    derogation_motif TEXT CHECK (derogation_motif IS NULL OR char_length(btrim(derogation_motif)) BETWEEN 10 AND 500),
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_sortie_bien_uq UNIQUE (etablissement_id, bien_id),
    CONSTRAINT ent_materiel_sortie_bien_decision_chk CHECK
        ((decision_type IS NULL) = (decision_reference IS NULL) AND (decision_type IS NULL) = (decision_date IS NULL)),
    CONSTRAINT ent_materiel_sortie_bien_derogation_chk CHECK ((cardinality(manques) = 0) = (derogation_motif IS NULL)),
    CONSTRAINT ent_materiel_sortie_bien_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_materiel_sortie_bien_immuable ON public.ent_materiel_sortie_bien;
CREATE TRIGGER ent_materiel_sortie_bien_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_sortie_bien
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();
DROP TRIGGER IF EXISTS ent_materiel_sortie_effacement_immuable ON public.ent_materiel_sortie_effacement;
CREATE TRIGGER ent_materiel_sortie_effacement_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_sortie_effacement
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

-- Sans ligne pour un établissement, les trois exigences sont actives.
CREATE TABLE IF NOT EXISTS public.ent_materiel_sortie_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exiger_decision BOOLEAN NOT NULL DEFAULT true,
    exiger_effacement BOOLEAN NOT NULL DEFAULT true,
    exiger_proprietaire BOOLEAN NOT NULL DEFAULT true,
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION public.ent_materiel_sortie_garde() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND OLD.etat = 'reforme' AND NEW.etat <> 'reforme' THEN
        RAISE EXCEPTION 'un bien sorti de l''inventaire ne revient pas';
    END IF;
    IF NEW.etat = 'reforme' AND (TG_OP = 'INSERT' OR OLD.etat <> 'reforme') AND NOT EXISTS (
        SELECT 1 FROM public.ent_materiel_sortie_bien s
         WHERE s.etablissement_id = NEW.etablissement_id AND s.bien_id = NEW.id) THEN
        RAISE EXCEPTION 'sortie de l''inventaire non enregistrée';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_materiel_bien_sortie_garde ON public.ent_materiel_bien;
CREATE TRIGGER ent_materiel_bien_sortie_garde BEFORE INSERT OR UPDATE ON public.ent_materiel_bien
    FOR EACH ROW EXECUTE FUNCTION public.ent_materiel_sortie_garde();

ALTER TABLE public.ent_materiel_journal DROP CONSTRAINT IF EXISTS ent_materiel_journal_action_check;
ALTER TABLE public.ent_materiel_journal ADD CONSTRAINT ent_materiel_journal_action_check
    CHECK (action IN ('cree', 'prete', 'rendu', 'etat_change', 'importe', 'pointe',
        'proprietaire', 'sortie_proposee', 'proposition_retiree', 'efface', 'sorti'));

SELECT ent_rls_poser(ARRAY['ent_materiel_sortie_effacement', 'ent_materiel_sortie_bien', 'ent_materiel_sortie_reglage']);
