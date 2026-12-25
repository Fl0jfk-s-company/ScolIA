-- 6600 — Courriers et convocations : texte propre à l'établissement pour un document (`ent-courriers`).
--
-- Une ligne = un document réglé : texte réécrit (facultatif) et paragraphe ajouté (facultatif). Sans ligne, le texte
-- fourni s'applique. Aucune donnée personnelle. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_courrier_reglage (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z_]{2,60}$'),
    corps TEXT CHECK (corps IS NULL OR length(btrim(corps)) BETWEEN 1 AND 8000),
    ajout TEXT CHECK (ajout IS NULL OR length(btrim(ajout)) BETWEEN 1 AND 1500),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, code)
);
SELECT public.ent_rls_poser(ARRAY['ent_courrier_reglage']);
