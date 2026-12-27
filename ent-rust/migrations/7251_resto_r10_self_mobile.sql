-- 7251 — Socle 40, lot R10 : QR du jour de l'élève, self sans réseau et photo sur la carte.
--
-- Trois réglages par établissement et le secret du QR du jour (jamais rendu par une route : le serveur n'en tire
-- que des codes datés). Aucune table nouvelle : les colonnes rejoignent ent_repas_reglage (déjà sous RLS).

ALTER TABLE public.ent_repas_reglage
    ADD COLUMN IF NOT EXISTS qr_appli_actif   BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS hors_ligne_actif BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS photo_sur_carte  BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS qr_secret        UUID;
