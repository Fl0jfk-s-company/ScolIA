-- 2340 — Socle 17 (annonces), lot AN0 : correctifs urgents (PD-06, PD-11, PD-13).
--
-- * `apercu_expire_le` : un aperçu ne vaut plus indéfiniment (24 h) ; les aperçus existants reçoivent
--   une échéance à partir de leur création ;
-- * longueurs bornées en CARACTÈRES côté base (titre 1–200, corps 1–10 000) ;
-- * `ON DELETE CASCADE` → `RESTRICT` sur les destinataires de campagne et les envois de notification :
--   supprimer un compte ne doit pas effacer la preuve de ce qui lui a été envoyé.
-- Additive, sans table nouvelle (RLS inchangée). Règle 38 : en fin de tableau MIGRATIONS.

ALTER TABLE public.ent_annonce ADD COLUMN IF NOT EXISTS apercu_expire_le TIMESTAMPTZ;

UPDATE public.ent_annonce
   SET apercu_expire_le = created_at + interval '24 hours'
 WHERE statut = 'apercu' AND apercu_expire_le IS NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_annonce_titre_long_chk') THEN
        ALTER TABLE public.ent_annonce
            ADD CONSTRAINT ent_annonce_titre_long_chk
            CHECK (char_length(titre) BETWEEN 1 AND 200) NOT VALID;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_annonce_corps_long_chk') THEN
        ALTER TABLE public.ent_annonce
            ADD CONSTRAINT ent_annonce_corps_long_chk
            CHECK (char_length(corps) BETWEEN 1 AND 10000) NOT VALID;
    END IF;
END $$;

ALTER TABLE public.ent_annonce VALIDATE CONSTRAINT ent_annonce_titre_long_chk;
ALTER TABLE public.ent_annonce VALIDATE CONSTRAINT ent_annonce_corps_long_chk;

ALTER TABLE public.ent_campagne_destinataire
    DROP CONSTRAINT IF EXISTS ent_campagne_destinataire_user_id_fkey;
ALTER TABLE public.ent_campagne_destinataire
    ADD CONSTRAINT ent_campagne_destinataire_user_id_fkey
    FOREIGN KEY (user_id) REFERENCES public.ent_user (id) ON DELETE RESTRICT;

ALTER TABLE public.ent_notification_envoi
    DROP CONSTRAINT IF EXISTS ent_notification_envoi_destinataire_user_id_fkey;
ALTER TABLE public.ent_notification_envoi
    ADD CONSTRAINT ent_notification_envoi_destinataire_user_id_fkey
    FOREIGN KEY (destinataire_user_id) REFERENCES public.ent_user (id) ON DELETE RESTRICT;
