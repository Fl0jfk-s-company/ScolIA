-- Socle 25, lot P9 : une recharge de porte-monnaie en espèces entre en caisse comme un règlement en espèces.
-- Additive et rejouable.

ALTER TABLE public.ent_fin_caisse_mouvement ADD COLUMN IF NOT EXISTS recharge_id UUID;
ALTER TABLE public.ent_fin_caisse_mouvement DROP CONSTRAINT IF EXISTS ent_fin_caisse_mouvement_recharge_fk;
ALTER TABLE public.ent_fin_caisse_mouvement ADD CONSTRAINT ent_fin_caisse_mouvement_recharge_fk
    FOREIGN KEY (etablissement_id, recharge_id) REFERENCES public.ent_fin_porte_monnaie_mouvement (etablissement_id, id);
-- Une recharge n'entre en caisse qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_caisse_mouvement_recharge_uq
    ON public.ent_fin_caisse_mouvement (etablissement_id, recharge_id) WHERE nature = 'encaissement' AND recharge_id IS NOT NULL;

ALTER TABLE public.ent_fin_caisse_mouvement DROP CONSTRAINT IF EXISTS ent_fin_caisse_mouvement_forme_chk;
ALTER TABLE public.ent_fin_caisse_mouvement ADD CONSTRAINT ent_fin_caisse_mouvement_forme_chk CHECK (
        (nature = 'encaissement' AND montant_centimes > 0 AND (reglement_id IS NOT NULL) <> (recharge_id IS NOT NULL) AND contre_passe_id IS NULL)
        OR (nature = 'apport' AND montant_centimes > 0 AND reglement_id IS NULL AND recharge_id IS NULL AND contre_passe_id IS NULL
            AND motif IS NOT NULL)
        OR (nature = 'retrait' AND montant_centimes < 0 AND reglement_id IS NULL AND recharge_id IS NULL AND contre_passe_id IS NULL
            AND motif IS NOT NULL)
        OR (nature = 'remise_banque' AND montant_centimes < 0 AND reglement_id IS NULL AND recharge_id IS NULL AND contre_passe_id IS NULL
            AND reference IS NOT NULL)
        OR (nature = 'contre_passation' AND contre_passe_id IS NOT NULL AND reglement_id IS NULL AND recharge_id IS NULL AND motif IS NOT NULL));

CREATE OR REPLACE FUNCTION public.ent_fin_caisse_ajout_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_statut TEXT;
    v_orig RECORD;
    v_reg RECORD;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : ajout seul', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    SELECT statut INTO v_statut FROM public.ent_fin_caisse_session
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.session_id;
    IF v_statut IS DISTINCT FROM 'ouverte' THEN
        RAISE EXCEPTION '% : la session n''est pas ouverte', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_fin_caisse_mouvement' THEN
        -- NEW.nature n'existe pas sur les comptages : lue seulement ici, par `to_jsonb`.
        IF to_jsonb(NEW) ->> 'nature' = 'encaissement' AND to_jsonb(NEW) ->> 'recharge_id' IS NOT NULL THEN
            -- Recharge de porte-monnaie en espèces : montant exact, jamais contre-passée, dans la limite de 1 000 €.
            SELECT m.moyen, m.montant_centimes, m.nature INTO v_reg FROM public.ent_fin_porte_monnaie_mouvement m
             WHERE m.etablissement_id = NEW.etablissement_id AND m.id = (to_jsonb(NEW) ->> 'recharge_id')::uuid;
            IF NOT FOUND OR v_reg.nature <> 'recharge' OR v_reg.moyen IS DISTINCT FROM 'especes' OR v_reg.montant_centimes > 100000
               OR (to_jsonb(NEW) ->> 'montant_centimes')::bigint <> v_reg.montant_centimes
               OR EXISTS (SELECT 1 FROM public.ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = NEW.etablissement_id
                           AND c.contre_passe_id = (to_jsonb(NEW) ->> 'recharge_id')::uuid) THEN
                RAISE EXCEPTION 'ent_fin_caisse_mouvement : encaissement incohérent avec sa recharge' USING ERRCODE = '23514';
            END IF;
        ELSIF to_jsonb(NEW) ->> 'nature' = 'encaissement' THEN
            -- Seules des espèces, du montant exact du règlement, dans la limite de 1 000 € (R-P18), entrent en caisse.
            SELECT moyen, montant_centimes INTO v_reg FROM public.ent_fin_reglement
             WHERE etablissement_id = NEW.etablissement_id AND id = (to_jsonb(NEW) ->> 'reglement_id')::uuid;
            IF NOT FOUND OR v_reg.moyen <> 'especes' OR v_reg.montant_centimes > 100000
               OR (to_jsonb(NEW) ->> 'montant_centimes')::bigint <> v_reg.montant_centimes THEN
                RAISE EXCEPTION 'ent_fin_caisse_mouvement : encaissement incohérent avec son règlement' USING ERRCODE = '23514';
            END IF;
        END IF;
        IF to_jsonb(NEW) ->> 'nature' = 'contre_passation' THEN
            SELECT session_id, montant_centimes, nature INTO v_orig FROM public.ent_fin_caisse_mouvement
             WHERE etablissement_id = NEW.etablissement_id AND id = (to_jsonb(NEW) ->> 'contre_passe_id')::uuid;
            IF NOT FOUND OR v_orig.session_id <> NEW.session_id OR v_orig.nature = 'contre_passation'
               OR (to_jsonb(NEW) ->> 'montant_centimes')::bigint <> -v_orig.montant_centimes THEN
                RAISE EXCEPTION 'ent_fin_caisse_mouvement : contre-passation incohérente' USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
