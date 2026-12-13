-- Remplacements de surveillants + journal SMS générique. Purement additif.
CREATE TABLE IF NOT EXISTS "remplacement_reglages" (
  "etablissement_id" uuid PRIMARY KEY REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "gestionnaire_user_id" text,
  "sms_expediteur" text NOT NULL DEFAULT '',
  "sms_actif" boolean NOT NULL DEFAULT false,
  "sms_mode_essai" boolean NOT NULL DEFAULT true,
  "updated_at" timestamptz NOT NULL DEFAULT now(),
  "updated_by" text NOT NULL DEFAULT ''
);
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "remplacement_destinataire" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "user_id" text NOT NULL,
  "display_name" text NOT NULL,
  "email" text NOT NULL DEFAULT '',
  "phone_mobile" text,
  "actif" boolean NOT NULL DEFAULT true,
  "created_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "remplacement_destinataire_user_uidx" ON "remplacement_destinataire" ("etablissement_id", "user_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "remplacement_demande" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "date" date NOT NULL,
  "remplace_label" text NOT NULL DEFAULT '',
  "remplace_user_id" text,
  "note" text NOT NULL DEFAULT '',
  "statut" text NOT NULL DEFAULT 'ouverte',
  "deadline" timestamptz,
  "created_by" text NOT NULL DEFAULT '',
  "created_at" timestamptz NOT NULL DEFAULT now(),
  "updated_at" timestamptz NOT NULL DEFAULT now(),
  "decided_at" timestamptz
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "remplacement_demande_etab_idx" ON "remplacement_demande" ("etablissement_id", "date");
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "remplacement_demande_statut_idx" ON "remplacement_demande" ("etablissement_id", "statut");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "remplacement_creneau" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "demande_id" uuid NOT NULL REFERENCES "remplacement_demande"("id") ON DELETE CASCADE,
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "debut" text NOT NULL,
  "fin" text NOT NULL,
  "mission" text NOT NULL DEFAULT '',
  "lieu" text NOT NULL DEFAULT '',
  "ordre" integer NOT NULL DEFAULT 0
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "remplacement_creneau_demande_idx" ON "remplacement_creneau" ("demande_id", "ordre");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "remplacement_invitation" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "demande_id" uuid NOT NULL REFERENCES "remplacement_demande"("id") ON DELETE CASCADE,
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "destinataire_id" uuid NOT NULL REFERENCES "remplacement_destinataire"("id") ON DELETE CASCADE,
  "token_hash" text NOT NULL,
  "expires_at" timestamptz NOT NULL,
  "sent_at" timestamptz,
  "canaux" text[] NOT NULL DEFAULT '{}',
  "opened_at" timestamptz,
  "responded_at" timestamptz,
  "refus_total" boolean NOT NULL DEFAULT false,
  "issue" text,
  "notified_at" timestamptz
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "remplacement_invitation_uidx" ON "remplacement_invitation" ("demande_id", "destinataire_id");
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "remplacement_invitation_token_uidx" ON "remplacement_invitation" ("token_hash");
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "remplacement_invitation_etab_idx" ON "remplacement_invitation" ("etablissement_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "remplacement_reponse" (
  "invitation_id" uuid NOT NULL REFERENCES "remplacement_invitation"("id") ON DELETE CASCADE,
  "creneau_id" uuid NOT NULL REFERENCES "remplacement_creneau"("id") ON DELETE CASCADE,
  "disponible" boolean NOT NULL,
  "updated_at" timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY ("invitation_id", "creneau_id")
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "remplacement_reponse_creneau_idx" ON "remplacement_reponse" ("creneau_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "remplacement_attribution" (
  "creneau_id" uuid NOT NULL REFERENCES "remplacement_creneau"("id") ON DELETE CASCADE,
  "destinataire_id" uuid NOT NULL REFERENCES "remplacement_destinataire"("id") ON DELETE CASCADE,
  "decided_by" text NOT NULL DEFAULT '',
  "decided_at" timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY ("creneau_id", "destinataire_id")
);
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "sms_envoi" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "finalite" text NOT NULL,
  "reference_id" text,
  "destinataire_masque" text NOT NULL DEFAULT '',
  "segments" integer NOT NULL DEFAULT 1,
  "mode" text NOT NULL DEFAULT 'essai',
  "statut" text NOT NULL,
  "provider_id" text,
  "erreur" text,
  "created_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "sms_envoi_etab_idx" ON "sms_envoi" ("etablissement_id", "created_at");
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "sms_envoi_statut_idx" ON "sms_envoi" ("etablissement_id", "statut", "created_at");
