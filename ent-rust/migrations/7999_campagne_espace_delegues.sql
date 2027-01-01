-- Socle 46, DEM7 (canal égal aux listes, IVD-214) et DEM8 (espace délégués et classe, IVD-229), réglables par établissement.
CREATE TABLE IF NOT EXISTS public.ent_instance_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    messages_par_liste SMALLINT NOT NULL DEFAULT 1 CHECK (messages_par_liste BETWEEN 1 AND 5),
    espace_modere BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS public.ent_election_message (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    election_id UUID NOT NULL,
    liste_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1500),
    depose_par UUID NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_message_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);
-- Une seule diffusion par scrutin : tous les messages paraissent au même moment.
CREATE TABLE IF NOT EXISTS public.ent_election_diffusion (
    election_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    diffuse_par UUID NOT NULL,
    diffuse_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_diffusion_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS public.ent_delegue_message (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    classe_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_le TIMESTAMPTZ,
    refuse_le TIMESTAMPTZ,
    decide_par UUID,
    CONSTRAINT ent_delegue_message_decision_chk CHECK (valide_le IS NULL OR refuse_le IS NULL),
    CONSTRAINT ent_delegue_message_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_delegue_message_classe_idx ON public.ent_delegue_message (etablissement_id, classe_id, cree_le DESC);
SELECT ent_rls_poser(ARRAY['ent_instance_reglage', 'ent_election_message', 'ent_election_diffusion', 'ent_delegue_message']);
