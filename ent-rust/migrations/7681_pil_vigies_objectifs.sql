-- 7681 — Socle 47 (pilotage), lots PI8 et PI11 : vigies de tendance (règle fixe, publique, sur un indicateur au niveau de l'établissement) et
-- objectifs du projet d'établissement (versions conservées). Aucune ligne ne porte le nom d'un élève ni d'un personnel.
-- Une vigie sur une cellule masquée ne se déclenche pas. Additive et rejouable ; aucun effacement.

CREATE TABLE IF NOT EXISTS public.pil_vigie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    sens TEXT NOT NULL CHECK (sens IN ('au_dessus', 'en_dessous')),
    seuil DOUBLE PRECISION NOT NULL CHECK (seuil >= 0),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_vigie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_vigie_regle_uq UNIQUE (etablissement_id, indicateur_code, sens)
);

CREATE TABLE IF NOT EXISTS public.pil_vigie_declenchement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    vigie_id UUID NOT NULL,
    periode_id UUID NOT NULL,
    valeur DOUBLE PRECISION NOT NULL,
    seuil DOUBLE PRECISION NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'accusee', 'close')),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) <= 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID,
    CONSTRAINT pil_vigie_declenchement_uq UNIQUE (etablissement_id, vigie_id, periode_id),
    CONSTRAINT pil_vigie_declenchement_vigie_fk FOREIGN KEY (etablissement_id, vigie_id) REFERENCES public.pil_vigie (etablissement_id, id),
    CONSTRAINT pil_vigie_declenchement_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_objectif (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    intitule TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 200),
    axe TEXT NOT NULL DEFAULT '' CHECK (char_length(axe) <= 200),
    responsable TEXT NOT NULL DEFAULT '' CHECK (char_length(responsable) <= 120),
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    valeur_depart DOUBLE PRECISION,
    cible DOUBLE PRECISION NOT NULL CHECK (cible >= 0),
    echeance DATE NOT NULL,
    statut TEXT NOT NULL DEFAULT 'propose' CHECK (statut IN ('propose', 'adopte', 'atteint', 'abandonne', 'revise')),
    version INTEGER NOT NULL DEFAULT 1,
    precedent_id UUID,
    adopte_le DATE,
    instance_reference TEXT CHECK (instance_reference IS NULL OR char_length(instance_reference) <= 200),
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_objectif_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_objectif_precedent_fk FOREIGN KEY (etablissement_id, precedent_id) REFERENCES public.pil_objectif (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['pil_vigie', 'pil_vigie_declenchement', 'pil_objectif']);
