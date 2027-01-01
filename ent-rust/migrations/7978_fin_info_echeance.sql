-- Socle 25, lot P6 : information trois jours avant une échéance à régler soi-même. Active par défaut. Additive et rejouable.
ALTER TABLE public.ent_fin_parametres
    ADD COLUMN IF NOT EXISTS info_avant_echeance BOOLEAN NOT NULL DEFAULT true;
