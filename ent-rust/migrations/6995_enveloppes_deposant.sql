-- 6995 — Socle 25 (paiements), lot P1b, contre-revue : de la part de qui l'enveloppe est déposée.
--
-- L'accueil ne choisit pas un compte payeur (il n'en a pas la liste) : il écrit le nom de la famille ou de l'élève. Sans ce nom, la
-- comptabilité reçoit des enveloppes qu'elle ne sait rattacher à personne. Le nom est figé à l'enregistrement, comme le montant.

ALTER TABLE public.ent_fin_enveloppe
    ADD COLUMN IF NOT EXISTS depose_par TEXT
    CHECK (depose_par IS NULL OR length(btrim(depose_par)) BETWEEN 2 AND 120);

CREATE OR REPLACE FUNCTION public.ent_fin_enveloppe_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_enveloppe : une enveloppe ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.statut <> 'a_remettre' THEN
            RAISE EXCEPTION 'ent_fin_enveloppe : une enveloppe naît à remettre' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.compte_id IS DISTINCT FROM OLD.compte_id OR NEW.moyen IS DISTINCT FROM OLD.moyen
       OR NEW.depose_par IS DISTINCT FROM OLD.depose_par
       OR NEW.montant_declare_centimes IS DISTINCT FROM OLD.montant_declare_centimes
       OR NEW.numero_recu IS DISTINCT FROM OLD.numero_recu OR NEW.recue_par IS DISTINCT FROM OLD.recue_par
       OR NEW.recue_le IS DISTINCT FROM OLD.recue_le
       OR OLD.statut <> 'a_remettre' OR NEW.statut NOT IN ('receptionnee', 'annulee') THEN
        RAISE EXCEPTION 'ent_fin_enveloppe : seule la réception ou l''annulation d''une enveloppe à remettre s''écrit'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
