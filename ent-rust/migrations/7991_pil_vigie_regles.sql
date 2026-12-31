-- Socle 47, PI8 (47_PILOTAGE §11) : au seuil fixe s'ajoutent l'écart à la moyenne des trois dernières années à la même date et la
-- rupture de trois périodes de suite. `seuil` porte alors l'écart toléré ou le niveau à dépasser.
ALTER TABLE public.pil_vigie ADD COLUMN IF NOT EXISTS regle TEXT NOT NULL DEFAULT 'seuil';
ALTER TABLE public.pil_vigie DROP CONSTRAINT IF EXISTS pil_vigie_regle_nature_chk;
ALTER TABLE public.pil_vigie ADD CONSTRAINT pil_vigie_regle_nature_chk CHECK (regle IN ('seuil', 'ecart_3_ans', 'trois_periodes'));
