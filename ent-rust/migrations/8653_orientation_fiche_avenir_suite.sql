-- 8653 — Socle 37, OR7 compléments (ORI-381, 386, 387) : délégation de la fiche Avenir d'un professeur principal absent,
-- journal de lecture de la fiche, demande de correction par l'élève. Additive et rejouable ; RLS ; aucune colonne JSON.
CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_delegation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    delegue_user_id UUID NOT NULL,
    par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_fiche_delegation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_fiche_delegation_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES public.ent_eleve (id, etablissement_id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_fiche_delegation_active_uq
    ON public.ent_ori_fiche_delegation (etablissement_id, eleve_id, annee_id, delegue_user_id) WHERE retire_le IS NULL;
CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_lecture (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    lecteur_user_id UUID NOT NULL,
    jour DATE NOT NULL,
    dernier_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    nombre INTEGER NOT NULL DEFAULT 1 CHECK (nombre >= 1),
    PRIMARY KEY (etablissement_id, fiche_id, lecteur_user_id, jour),
    CONSTRAINT ent_ori_fiche_lecture_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.ent_ori_fiche_avenir (etablissement_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    demande_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 1 AND 1000),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_fiche_demande_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_fiche_demande_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.ent_ori_fiche_avenir (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_ori_fiche_demande_fiche_idx ON public.ent_ori_fiche_demande (etablissement_id, fiche_id);
SELECT public.ent_rls_poser(ARRAY['ent_ori_fiche_delegation', 'ent_ori_fiche_lecture', 'ent_ori_fiche_demande']);
