-- 6946 — Socle 23, lot B11 : livret scolaire du lycée. Appréciations annuelles par cours, engagements et
-- responsabilités, visa de l'avis pour l'examen, demandes d'explication. La déclaration officielle attend D-2.
-- Additive et rejouable ; relations qualifiées `public.`.
CREATE TABLE IF NOT EXISTS public.lsl_appreciation_annuelle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    cours_id UUID NOT NULL,
    matiere_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 600),
    etat TEXT NOT NULL CHECK (etat IN ('brouillon', 'validee')),
    auteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT lsl_appreciation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT lsl_appreciation_cours_uq UNIQUE (etablissement_id, eleve_id, cours_id),
    CONSTRAINT lsl_appreciation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

-- Historique en ajout seul : ce qui a été écrit, par qui et quand.
CREATE TABLE IF NOT EXISTS public.lsl_appreciation_historique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    appreciation_id UUID NOT NULL,
    version INTEGER NOT NULL,
    texte TEXT NOT NULL,
    etat TEXT NOT NULL,
    par UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT lsl_appreciation_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT lsl_appreciation_historique_fk FOREIGN KEY (etablissement_id, appreciation_id)
        REFERENCES public.lsl_appreciation_annuelle (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.lsl_engagement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 2 AND 200),
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_par UUID REFERENCES public.ent_user (id),
    retire_le TIMESTAMPTZ,
    CONSTRAINT lsl_engagement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT lsl_engagement_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

-- Le visa porte sur un avis précis : si le conseil corrige l'avis ensuite, le visa est à refaire.
CREATE TABLE IF NOT EXISTS public.lsl_visa (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    examen_id UUID NOT NULL,
    avis_examen TEXT NOT NULL CHECK (avis_examen IN ('tres_favorable', 'favorable', 'doit_faire_ses_preuves')),
    vise_par UUID NOT NULL REFERENCES public.ent_user (id),
    vise_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    version INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT lsl_visa_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT lsl_visa_eleve_uq UNIQUE (etablissement_id, eleve_id, annee_id),
    CONSTRAINT lsl_visa_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.lsl_demande_explication (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    demandeur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    message TEXT NOT NULL CHECK (char_length(btrim(message)) BETWEEN 3 AND 800),
    demandee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 3 AND 800),
    repondue_par UUID REFERENCES public.ent_user (id),
    repondue_le TIMESTAMPTZ,
    CONSTRAINT lsl_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT lsl_demande_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['lsl_appreciation_annuelle', 'lsl_appreciation_historique', 'lsl_engagement', 'lsl_visa', 'lsl_demande_explication']);
