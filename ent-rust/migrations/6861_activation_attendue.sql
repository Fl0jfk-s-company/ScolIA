-- Comptes ouverts par l'établissement avec un secret que personne ne connaît : « activation attendue » jusqu'à ce que
-- la personne choisisse son mot de passe (lien reçu par e-mail). Sert à relancer en une fois les comptes jamais
-- activés. Les comptes existants ne sont marqués que s'ils viennent d'une invitation d'élève et n'ont jamais servi.
-- Migration additive et rejouable.

ALTER TABLE ent_user ADD COLUMN IF NOT EXISTS activation_attendue BOOLEAN NOT NULL DEFAULT false;

UPDATE ent_user u SET activation_attendue = true
 WHERE NOT u.activation_attendue
   AND EXISTS (SELECT 1 FROM ent_eleve_invitation i WHERE i.activated_user_id = u.id)
   AND NOT EXISTS (SELECT 1 FROM ent_session s WHERE s.user_id = u.id)
   AND NOT EXISTS (SELECT 1 FROM ent_passkey_credential p WHERE p.user_id = u.id)
   -- Mot de passe déjà choisi par un lien, sessions purgées depuis : ce compte a servi.
   AND NOT EXISTS (SELECT 1 FROM ent_password_reset r WHERE r.user_id = u.id AND r.used_at IS NOT NULL);
