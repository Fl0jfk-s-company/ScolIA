-- Socle 8, N9 : un envoi programmé dont le public a changé revient à confirmer. On garde l'ancien nombre de
-- destinataires pour le dire à son auteur (« 312 au lieu de 290 ») ; vide dans tous les autres cas.
ALTER TABLE ent_ntf_diffusion ADD COLUMN IF NOT EXISTS public_avant INTEGER CHECK (public_avant IS NULL OR public_avant >= 0);
