-- 741 — Socle 42 voyages, lot V4b « volet santé d'une sortie, suite » (`42_SORTIES_VOYAGES.md` §15.3, §19.7 ; VOY-193,
-- VOY-196 ; `34_SANTE.md` SAN-221, SAN-224). Numéro sous 6434 : `MIGRATION_TAG` inchangé. Additive et rejouable.
--
-- 1. `ent_san_sortie_pai_decision` : décision de l'infirmerie ou de la direction quand un PAI conditionne la sortie
--    (VOY-196). Ajout seul : la dernière décision fait foi, l'historique reste. **Aucune cause** n'est stockée ici.
-- 2. `ent_san_sortie_secours` : premier secours saisi par l'encadrant pendant la sortie (VOY-193, SAN-224) : mesures par
--    codes, heure, famille prévenue ou non. Aucun texte libre. Ajout seul.
-- Fonctions à `search_path` fixé, relations `public.` ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_san_sortie_pai_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('participe', 'participe_sous_conditions', 'ne_participe_pas')),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_san_sortie_pai_decision_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES public.ent_sortie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_san_sortie_pai_decision_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_sortie_pai_decision_idx
    ON public.ent_san_sortie_pai_decision (etablissement_id, sortie_id, eleve_id, decide_le DESC);
DROP TRIGGER IF EXISTS ent_san_sortie_pai_decision_ajout_seul_trg ON public.ent_san_sortie_pai_decision;
CREATE TRIGGER ent_san_sortie_pai_decision_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_sortie_pai_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_san_sortie_secours (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    mesures TEXT[] NOT NULL CHECK (cardinality(mesures) BETWEEN 1 AND 10),
    survenu_le TIMESTAMPTZ NOT NULL,
    famille_prevenue BOOLEAN NOT NULL,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_san_sortie_secours_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES public.ent_sortie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_san_sortie_secours_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_sortie_secours_idx ON public.ent_san_sortie_secours (etablissement_id, sortie_id, survenu_le);
DROP TRIGGER IF EXISTS ent_san_sortie_secours_ajout_seul_trg ON public.ent_san_sortie_secours;
CREATE TRIGGER ent_san_sortie_secours_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_sortie_secours
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_san_sortie_pai_decision', 'ent_san_sortie_secours']);
