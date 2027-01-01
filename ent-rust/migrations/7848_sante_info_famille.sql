-- Socle 34, S2 (SAN-110, S-181) : quelles issues d'un passage à l'infirmerie préviennent la famille. Sans ligne : les
-- défauts (rentré et secours préviennent, retour en classe non).
CREATE TABLE IF NOT EXISTS public.ent_san_info_famille (
    etablissement_id UUID PRIMARY KEY,
    rentre BOOLEAN NOT NULL DEFAULT TRUE,
    secours BOOLEAN NOT NULL DEFAULT TRUE,
    retour_classe BOOLEAN NOT NULL DEFAULT FALSE,
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['ent_san_info_famille']);
