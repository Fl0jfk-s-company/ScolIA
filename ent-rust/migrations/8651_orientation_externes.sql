-- 8651 — Socle 37, lots OR2 et OR9 : intervenants extérieurs d'une activité (ORI-130 à 132, R-OR6, R-OR25) et liens
-- nominatifs sans compte (R-OR22, R-OR31) pour confirmer une venue ou répondre au questionnaire de devenir (ORI-332, 333).
--
-- 1. `ent_ori_intervenant` : annuaire minimal (nom, structure, domaine, contact professionnel), sans compte.
-- 2. `ent_ori_activite_intervenant` : invitation d'un intervenant à une activité, sa réponse.
-- 3. `ent_ori_lien` : lien nominatif à durée courte ; le jeton est dérivé sous le secret serveur, la base n'en garde rien ;
--    cinq jetons faux le révoquent. Additive et rejouable ; RLS ; aucune colonne JSON.
CREATE TABLE IF NOT EXISTS public.ent_ori_intervenant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 150),
    structure TEXT CHECK (structure IS NULL OR char_length(btrim(structure)) BETWEEN 1 AND 200),
    domaine TEXT CHECK (domaine IS NULL OR char_length(btrim(domaine)) BETWEEN 1 AND 200),
    courriel TEXT CHECK (courriel IS NULL OR char_length(courriel) BETWEEN 3 AND 254),
    telephone TEXT CHECK (telephone IS NULL OR char_length(telephone) BETWEEN 3 AND 30),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    archive_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_intervenant_uq UNIQUE (etablissement_id, id)
);
CREATE TABLE IF NOT EXISTS public.ent_ori_activite_intervenant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    intervenant_id UUID NOT NULL,
    reponse TEXT NOT NULL DEFAULT 'attente' CHECK (reponse IN ('attente', 'confirme', 'decline')),
    repondu_le TIMESTAMPTZ,
    retire_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_activite_intervenant_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_activite_intervenant_paire_uq UNIQUE (etablissement_id, activite_id, intervenant_id),
    CONSTRAINT ent_ori_activite_intervenant_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_ori_activite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_activite_intervenant_intervenant_fk FOREIGN KEY (etablissement_id, intervenant_id)
        REFERENCES public.ent_ori_intervenant (etablissement_id, id) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS public.ent_ori_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('devenir', 'intervenant')),
    -- Élève (devenir) ou invitation d'intervenant (intervenant).
    cible_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    essais SMALLINT NOT NULL DEFAULT 0,
    envoye_le TIMESTAMPTZ,
    repondu_le TIMESTAMPTZ,
    annule_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_lien_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_lien_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_lien_cible_idx ON public.ent_ori_lien (etablissement_id, nature, cible_id);
SELECT public.ent_rls_poser(ARRAY['ent_ori_intervenant', 'ent_ori_activite_intervenant', 'ent_ori_lien']);
