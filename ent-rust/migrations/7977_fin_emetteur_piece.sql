-- Socle 24, lot F5 : l'identité de l'émetteur telle qu'elle était à l'émission de la pièce (nom, coordonnées, mentions,
-- SIREN). Le document rendu plus tard la reprend. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_fin_emetteur_piece (
    facture_id UUID PRIMARY KEY REFERENCES public.ent_fac_facture (id) ON DELETE CASCADE,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL,
    coordonnees TEXT NOT NULL DEFAULT '',
    mentions_pied TEXT NOT NULL DEFAULT '',
    siren TEXT
);

SELECT public.ent_rls_poser(ARRAY['ent_fin_emetteur_piece']);
