-- Socle 17 AN12 : horaires d'ouverture de l'établissement affichés sur un écran du hall (texte libre par écran,
-- un site annexe pouvant avoir les siens).
ALTER TABLE public.ent_pub_ecran
    ADD COLUMN IF NOT EXISTS horaires TEXT NOT NULL DEFAULT '' CHECK (char_length(horaires) <= 500);
