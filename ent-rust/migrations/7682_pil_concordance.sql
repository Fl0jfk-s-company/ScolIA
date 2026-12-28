-- 7682 — Socle 47 (pilotage), lot PI10 : concordance de l'année de doublon. Des chiffres AGRÉGÉS de l'ancien logiciel (collés en CSV) sont
-- confrontés à ceux de ScolIA, cellule par cellule ; chaque écart reçoit une cause codée. Aucun nom, aucun élève.
-- Additive et rejouable ; aucun effacement.

CREATE TABLE IF NOT EXISTS public.pil_concordance_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    source TEXT NOT NULL CHECK (source IN ('charlemagne', 'siecle_bee', 'autre')),
    periode_id UUID NOT NULL,
    importe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    importe_par_user_id UUID NOT NULL,
    CONSTRAINT pil_concordance_lot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_concordance_lot_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_concordance_ecart (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    ordre INTEGER NOT NULL,
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    cellule TEXT NOT NULL CHECK (char_length(cellule) BETWEEN 1 AND 120),
    valeur_source DOUBLE PRECISION NOT NULL,
    valeur_scolia DOUBLE PRECISION,
    cause TEXT CHECK (cause IS NULL OR cause IN ('definition', 'saisie_manquante', 'erreur_scolia', 'erreur_source', 'autre')),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) <= 500),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_concordance_ecart_lot_fk FOREIGN KEY (etablissement_id, lot_id) REFERENCES public.pil_concordance_lot (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS pil_concordance_ecart_lot_idx ON public.pil_concordance_ecart (etablissement_id, lot_id, ordre);

SELECT ent_rls_poser(ARRAY['pil_concordance_lot', 'pil_concordance_ecart']);
