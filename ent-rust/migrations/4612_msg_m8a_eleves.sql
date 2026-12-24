-- 4612 — Socle 16, lot M8a (`docs/socles/16_MESSAGERIE.md` §10.1, MSG-126, R-M12) : gestes de l'élève sur ses fils.
-- Plage « réserve » 4612–4689 du §27.2 : 482–499 sont épuisées (498–499 restent à M17). Additive, rejouable, aucune table.
--
-- `muet` : le participant ne reçoit plus d'avis pour ce fil (le fil reste lisible, rien n'est supprimé).
ALTER TABLE public.ent_msg_participant ADD COLUMN IF NOT EXISTS muet BOOLEAN NOT NULL DEFAULT false;
