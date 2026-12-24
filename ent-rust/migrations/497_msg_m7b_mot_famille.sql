-- 497 — Socle 16, lot M7b (`docs/socles/16_MESSAGERIE.md` §18, MSG-121) : le mot écrit par la famille au carnet.
-- Additive : 482–496 sont versées et ne changent pas (règle 25). Règle 38 : en FIN de tableau. Rejouable. Aucune table.
--
-- `objet` : ce que la famille veut dire (retard prévu, absence, demande, information) ; posé pour `mot_famille` et
-- seulement pour lui. Le texte reste dans le message.
ALTER TABLE public.ent_msg_mot ADD COLUMN IF NOT EXISTS objet TEXT;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_msg_mot_objet_chk') THEN
        ALTER TABLE public.ent_msg_mot ADD CONSTRAINT ent_msg_mot_objet_chk CHECK (
            (type = 'mot_famille') = (objet IS NOT NULL)
            AND (objet IS NULL OR objet IN ('retard', 'absence', 'demande', 'information')));
    END IF;
    -- Une signature de prise de connaissance n'est demandée que par l'établissement.
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_msg_mot_famille_sans_signature_chk') THEN
        ALTER TABLE public.ent_msg_mot ADD CONSTRAINT ent_msg_mot_famille_sans_signature_chk CHECK (
            type <> 'mot_famille' OR (NOT signature_requise AND NOT responsables_seulement));
    END IF;
END $$;
