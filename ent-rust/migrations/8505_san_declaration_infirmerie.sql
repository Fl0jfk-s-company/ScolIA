-- Socle 34, S2 (SAN-105) : ce que l'établissement dit de son infirmerie (lieu, horaires, téléphone, astreinte).
CREATE TABLE IF NOT EXISTS public.ent_san_declaration (
    etablissement_id UUID PRIMARY KEY,
    lieu TEXT CHECK (length(lieu) <= 200),
    horaires TEXT CHECK (length(horaires) <= 300),
    telephone TEXT CHECK (length(telephone) <= 40),
    astreinte TEXT CHECK (length(astreinte) <= 300),
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['ent_san_declaration']);
