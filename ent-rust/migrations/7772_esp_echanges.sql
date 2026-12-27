-- Socle 32, lot ET6 (`32_BUREAUTIQUE.md` §9) : commentaires sous un document, signalements, masquage, élève mis en lecture
-- seule et liste de mots d'alerte. Rien n'est supprimé pendant la vie de l'espace (preuve). Additif, rejouable.

CREATE TABLE IF NOT EXISTS public.ent_espace_commentaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    element_id UUID NOT NULL,
    parent_id UUID,
    auteur_personne_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    etat TEXT NOT NULL DEFAULT 'visible' CHECK (etat IN ('visible', 'masque', 'retire_auteur')),
    masque_motif_code TEXT,
    masque_par UUID,
    alerte BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_espace_commentaire_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_espace_commentaire_auteur_fk FOREIGN KEY (etablissement_id, auteur_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_espace_commentaire_parent_fk FOREIGN KEY (etablissement_id, parent_id)
        REFERENCES ent_espace_commentaire (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_espace_commentaire_element_idx
    ON public.ent_espace_commentaire (etablissement_id, element_id, cree_le);

CREATE TABLE IF NOT EXISTS public.ent_espace_signalement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    espace_id UUID NOT NULL,
    element_id UUID NOT NULL,
    cible_type TEXT NOT NULL CHECK (cible_type IN ('element', 'commentaire')),
    cible_id UUID NOT NULL,
    auteur_personne_id UUID NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code IN ('blessant', 'donnees_personnelles', 'illicite', 'autre')),
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 500),
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'classe', 'masque', 'transmis')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    CONSTRAINT ent_espace_signalement_auteur_fk FOREIGN KEY (etablissement_id, auteur_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
-- Un même signalement n'est ouvert qu'une fois par personne et par contenu.
CREATE UNIQUE INDEX IF NOT EXISTS ent_espace_signalement_ouvert_uq
    ON public.ent_espace_signalement (etablissement_id, cible_id, auteur_personne_id) WHERE etat = 'ouvert';
CREATE INDEX IF NOT EXISTS ent_espace_signalement_file_idx
    ON public.ent_espace_signalement (etablissement_id, etat, cree_le);
CREATE INDEX IF NOT EXISTS ent_espace_signalement_element_idx
    ON public.ent_espace_signalement (etablissement_id, element_id);

CREATE TABLE IF NOT EXISTS public.ent_espace_masquage (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    element_id UUID NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code IN ('blessant', 'donnees_personnelles', 'illicite', 'autre')),
    etat_avant TEXT NOT NULL,
    masque_par UUID NOT NULL,
    masque_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, element_id)
);

CREATE TABLE IF NOT EXISTS public.ent_espace_gel (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    espace_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    gele_par UUID NOT NULL,
    gele_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, espace_id, personne_id),
    CONSTRAINT ent_espace_gel_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_espace_moderation_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mots_alerte TEXT NOT NULL DEFAULT '' CHECK (char_length(mots_alerte) <= 4000),
    regle_par UUID NOT NULL,
    regle_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT public.ent_rls_poser(ARRAY[
    'ent_espace_commentaire', 'ent_espace_signalement', 'ent_espace_masquage', 'ent_espace_gel', 'ent_espace_moderation_reglage']);
