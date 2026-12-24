-- 496 — Socle 16, lot M7a (`docs/socles/16_MESSAGERIE.md` §18, §19.6, R-M35, R-M36, Q-M16, CM-63) : le carnet de
-- correspondance comme **fil de la messagerie**. Un mot est un message (type `mot`) d'un fil de nature `carnet`
-- (un par élève et par foyer, jamais lu de l'autre foyer) ; il peut exiger une **prise de connaissance signée**.
--
-- Additive : 482–495 sont versées et ne changent pas (règle 25). Règle 38 : en FIN de tableau. Rejouable.
-- D-036 : colonnes typées, ni JSON ni tableau. E1–E14 : `etablissement_id` non nul, clés composites, UUID fournis par
-- l'application, horodatages, RLS posée à la création (politique inline, même forme que 480, 482 et 489).
--
-- Reprise de l'ancien carnet (`ent_carnet_entree`, MIG-5) : **hors de ce lot** (M7b) ; l'ancien carnet continue de
-- vivre à côté, sans changement.

-- 1. Le mot ------------------------------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS ent_msg_mot (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    fil_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    -- Types du §18 ; `mot_famille` est réservé à M7b (mot écrit par la famille).
    type TEXT NOT NULL CHECK (type IN
        ('information', 'observation', 'oubli', 'retard', 'demande_rdv', 'autorisation', 'mot_famille')),
    -- Observation seulement : comportement ou travail (§18).
    categorie TEXT CHECK (categorie IN ('comportement', 'travail')),
    signature_requise BOOLEAN NOT NULL DEFAULT false,
    -- Q-M16 : un seul titulaire suffit, sauf mot marqué « les deux » par le personnel.
    signature_des_deux BOOLEAN NOT NULL DEFAULT false,
    -- §18 : adressé « aux responsables seulement » : l'élève ne le voit pas.
    responsables_seulement BOOLEAN NOT NULL DEFAULT false,
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (message_id),
    CONSTRAINT ent_msg_mot_etab_msg_uq UNIQUE (etablissement_id, message_id),
    -- Un mot disparaît avec son message (annulation d'un message différé, R-M48) ; une signature, elle, bloque.
    CONSTRAINT ent_msg_mot_message_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_msg (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_msg_mot_fil_fk FOREIGN KEY (etablissement_id, fil_id)
        REFERENCES ent_msg_fil (etablissement_id, id),
    CONSTRAINT ent_msg_mot_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id),
    -- Une observation a une catégorie, et seulement elle.
    CONSTRAINT ent_msg_mot_categorie_chk CHECK ((type = 'observation') = (categorie IS NOT NULL)),
    -- « Les deux » n'a de sens qu'avec une signature demandée.
    CONSTRAINT ent_msg_mot_des_deux_chk CHECK (NOT signature_des_deux OR signature_requise)
);
CREATE INDEX IF NOT EXISTS ent_msg_mot_eleve_idx ON ent_msg_mot (etablissement_id, eleve_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_msg_mot_fil_idx ON ent_msg_mot (etablissement_id, fil_id);
CREATE INDEX IF NOT EXISTS ent_msg_mot_a_signer_idx ON ent_msg_mot (etablissement_id, eleve_id)
    WHERE signature_requise;

-- 2. Les prises de connaissance : preuve opposable légère (§13) -------------------------------------------------
-- Horodatage, personne, **version du texte** (numéro et empreinte du corps signé). Ajout seul : jamais corrigée,
-- jamais supprimée. Un compte signe un mot une seule fois.
CREATE TABLE IF NOT EXISTS ent_msg_mot_signature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    signataire_user_id UUID NOT NULL,
    -- Fiche personne du signataire quand elle existe (compte parent) ; l'élève majeur n'en a pas toujours.
    signataire_personne_id UUID,
    -- `titulaire` (responsable avec autorité parentale) ou `eleve_majeur`.
    qualite TEXT NOT NULL CHECK (qualite IN ('titulaire', 'eleve_majeur')),
    version_signee INTEGER NOT NULL CHECK (version_signee >= 1),
    empreinte_signee TEXT NOT NULL CHECK (length(empreinte_signee) = 64),
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_msg_mot_signature_uq UNIQUE (etablissement_id, message_id, signataire_user_id),
    CONSTRAINT ent_msg_mot_signature_mot_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_msg_mot (etablissement_id, message_id)
);
CREATE INDEX IF NOT EXISTS ent_msg_mot_signature_msg_idx ON ent_msg_mot_signature (etablissement_id, message_id);

DROP TRIGGER IF EXISTS ent_msg_mot_signature_ajout_seul ON ent_msg_mot_signature;
CREATE TRIGGER ent_msg_mot_signature_ajout_seul BEFORE UPDATE OR DELETE ON ent_msg_mot_signature
    FOR EACH ROW EXECUTE FUNCTION ent_msg_ajout_seul();

-- Un mot signé n'est plus corrigé : le texte signé est celui qui a été lu (la preuve porte sa version et son empreinte).
CREATE OR REPLACE FUNCTION ent_msg_mot_signe_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NEW.corps IS DISTINCT FROM OLD.corps
       AND EXISTS (SELECT 1 FROM public.ent_msg_mot_signature s
                    WHERE s.etablissement_id = OLD.etablissement_id AND s.message_id = OLD.id) THEN
        RAISE EXCEPTION 'un mot signé ne se corrige plus' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_msg_mot_signe_fige_trg ON ent_msg;
CREATE TRIGGER ent_msg_mot_signe_fige_trg BEFORE UPDATE OF corps ON ent_msg
    FOR EACH ROW EXECUTE FUNCTION ent_msg_mot_signe_fige();

-- 3. RLS permissive (même politique que 480, 482 et 489) ------------------------------------------------------
DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_msg_mot', 'ent_msg_mot_signature'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format(
            'CREATE POLICY ent_rls_etablissement ON %I FOR ALL
                USING (etablissement_id = (SELECT ent_rls_etablissement())
                    OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
                WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
                    OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))', t);
    END LOOP;
END
$$;
