-- Socle 32, lot ET10 (`32_BUREAUTIQUE.md` §14) : portfolio de l'élève. L'élève verse ses productions (version figée),
-- choisit qui les voit, accepte ou non les propositions d'un professeur. Jamais public, jamais un autre élève.
-- Additif, rejouable.

CREATE TABLE IF NOT EXISTS public.ent_portfolio_element (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    element_id UUID NOT NULL,
    version_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    matiere TEXT CHECK (matiere IS NULL OR char_length(matiere) <= 80),
    reflexion TEXT CHECK (reflexion IS NULL OR char_length(reflexion) <= 1000),
    visibilite TEXT NOT NULL DEFAULT 'moi' CHECK (visibilite IN ('moi', 'mes_professeurs', 'famille')),
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_portfolio_element_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_portfolio_element_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_portfolio_element_actif_uq
    ON public.ent_portfolio_element (etablissement_id, eleve_id, element_id) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_portfolio_proposition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    element_id UUID NOT NULL,
    par_personne_id UUID NOT NULL,
    message TEXT CHECK (message IS NULL OR char_length(message) <= 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decision TEXT CHECK (decision IS NULL OR decision IN ('acceptee', 'declinee')),
    decidee_le TIMESTAMPTZ,
    CONSTRAINT ent_portfolio_proposition_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_portfolio_proposition_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_portfolio_proposition_par_fk FOREIGN KEY (etablissement_id, par_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_portfolio_proposition_attente_uq
    ON public.ent_portfolio_proposition (etablissement_id, eleve_id, element_id) WHERE decision IS NULL;

SELECT public.ent_rls_poser(ARRAY['ent_portfolio_element', 'ent_portfolio_proposition']);
