-- Socle 50 (premier degré), E50-6 — la liste communale peut porter, si la convention le prévoit, les jours de cantine
-- (socle 40) et les activités périscolaires en cours (socle 43). Décoché par défaut. Additive et rejouable.
ALTER TABLE public.ent_ecole_commune_convention
    ADD COLUMN IF NOT EXISTS avec_cantine BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS avec_periscolaire BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_ecole_commune_liste
    ADD COLUMN IF NOT EXISTS avec_cantine BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS avec_periscolaire BOOLEAN NOT NULL DEFAULT false;
