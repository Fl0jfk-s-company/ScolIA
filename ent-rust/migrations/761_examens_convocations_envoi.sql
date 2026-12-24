-- 761 — Socle 38 : les convocations ne partent qu'à la demande de l'organisateur. Tant que la date est vide,
-- appliquer ou retoucher le plan de salle ne prévient personne. Les épreuves dont un plan était déjà appliqué
-- ont déjà prévenu les familles : elles restent « envoyées ». Additive et rejouable.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                    WHERE table_schema = 'public' AND table_name = 'ent_exa_epreuve'
                      AND column_name = 'convocations_envoyees_le') THEN
        ALTER TABLE public.ent_exa_epreuve ADD COLUMN convocations_envoyees_le TIMESTAMPTZ;
        UPDATE public.ent_exa_epreuve e SET convocations_envoyees_le = now()
         WHERE EXISTS (SELECT 1 FROM public.ent_exa_salle s
                         JOIN public.ent_exa_place p ON p.etablissement_id = s.etablissement_id AND p.salle_epreuve_id = s.id
                        WHERE s.etablissement_id = e.etablissement_id AND s.epreuve_id = e.id);
    END IF;
END $$;
