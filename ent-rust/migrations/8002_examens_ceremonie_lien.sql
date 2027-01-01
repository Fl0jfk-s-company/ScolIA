-- Socle 38, EX15 : réponse par lien nominatif (R-EX30) pour un invité sans compte (ancien élève majeur, ou titulaire sans compte
-- d'un mineur). Le jeton et le code sont dérivés sous le secret du serveur : la base n'en garde rien. Le lien ne montre rien avant
-- le code, envoyé à l'adresse de la fiche personne.
CREATE TABLE IF NOT EXISTS public.ent_exa_ceremonie_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ceremonie_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    envoye_le TIMESTAMPTZ,
    annule_le TIMESTAMPTZ,
    code_compteur SMALLINT NOT NULL DEFAULT 0,
    code_expire_le TIMESTAMPTZ,
    code_essais SMALLINT NOT NULL DEFAULT 0,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ceremonie_lien_fk FOREIGN KEY (etablissement_id, ceremonie_id)
        REFERENCES public.ent_exa_ceremonie (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_ceremonie_lien_cible_idx ON public.ent_exa_ceremonie_lien (etablissement_id, ceremonie_id, eleve_id);
SELECT ent_rls_poser(ARRAY['ent_exa_ceremonie_lien']);
