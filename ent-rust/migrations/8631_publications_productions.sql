-- 8631 — Socle 17, lot AN5 : productions d'élèves (R-PB27). Un élève déclaré sur une image est soit reconnaissable
-- ('visible' : droit à l'image), soit l'auteur de la production montrée ('auteur' : accord « publication des
-- productions »). L'accord reste demandé au socle 18 à chaque affichage, jamais copié ici.
ALTER TABLE public.ent_pub_image_eleve
    ADD COLUMN IF NOT EXISTS role TEXT NOT NULL DEFAULT 'visible';
ALTER TABLE public.ent_pub_image_eleve DROP CONSTRAINT IF EXISTS ent_pub_image_eleve_role_chk;
ALTER TABLE public.ent_pub_image_eleve ADD CONSTRAINT ent_pub_image_eleve_role_chk CHECK (role IN ('visible', 'auteur'));
