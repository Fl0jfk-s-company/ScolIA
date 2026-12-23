-- 6456 — Qui paie dans un foyer, enfant par enfant (`docs/socles/04_DROITS_DES_PARENTS.md` §4, D-342).
--
-- Par défaut, les payeurs d'un même foyer paient ensemble : un compte, une facture, visibles de tous les payeurs. Une ligne ici
-- dit le contraire pour UN lien, donc pour un enfant : `foyer_payeur_id` = compte propre de la personne qui paie seule ;
-- `partage_finances` = un adulte du foyer qui ne paie pas mais voit les factures de cet enfant. Table à part, et non des
-- colonnes de `ent_eleve_lien` : les vues bâties sur `l.*` ne changent pas. Additive et rejouable (après 5504, 6437 et 6455).

CREATE TABLE IF NOT EXISTS public.ent_eleve_lien_finance (
    lien_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_payeur_id UUID,
    partage_finances BOOLEAN NOT NULL DEFAULT false,
    decide_par UUID,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_eleve_lien_finance_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_eleve_lien (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_eleve_lien_finance_foyer_fk FOREIGN KEY (etablissement_id, foyer_payeur_id)
        REFERENCES public.ent_foyer (etablissement_id, id),
    CONSTRAINT ent_eleve_lien_finance_utile_chk CHECK (foyer_payeur_id IS NOT NULL OR partage_finances),
    CONSTRAINT ent_eleve_lien_finance_un_seul_chk CHECK (foyer_payeur_id IS NULL OR NOT partage_finances)
);
CREATE INDEX IF NOT EXISTS ent_eleve_lien_finance_etab_idx
    ON public.ent_eleve_lien_finance (etablissement_id, foyer_payeur_id);
SELECT public.ent_rls_poser(ARRAY['ent_eleve_lien_finance']);

-- Comptes que ce lien a payés, notés avant chaque changement de payeur. Ils ne servent qu'à un compte resté sans payeur : ses
-- factures déjà émises restent lues et réglées par ceux à qui elles s'adressaient (`ent_fin_payeur_compte`).
CREATE TABLE IF NOT EXISTS public.ent_eleve_lien_ancien_compte (
    lien_id UUID NOT NULL,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    note_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (lien_id, foyer_id),
    CONSTRAINT ent_eleve_lien_ancien_compte_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_eleve_lien (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_eleve_lien_ancien_compte_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_eleve_lien_ancien_compte_foyer_idx
    ON public.ent_eleve_lien_ancien_compte (etablissement_id, foyer_id);
SELECT public.ent_rls_poser(ARRAY['ent_eleve_lien_ancien_compte']);

-- Foyer débiteur d'un lien payeur : le compte propre de la personne, sinon son foyer.
CREATE OR REPLACE FUNCTION public.ent_lien_debiteur(p_etab UUID, p_lien UUID, p_foyer UUID) RETURNS uuid
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT COALESCE((SELECT f.foyer_payeur_id FROM public.ent_eleve_lien_finance f
                      WHERE f.etablissement_id = p_etab AND f.lien_id = p_lien), p_foyer);
$$;

-- Qui VOIT quel compte : les payeurs (même visés par une interdiction : ce sont leurs factures) et l'adulte du même foyer à qui
-- le partage est accordé, sans interdiction en cours. Seul `payeur` agit (mandat, relance, paiement).
-- `payeurs` reprend les conditions de `ent_eleve_lien_actif` sans lire cette vue : 121 et 260 la suppriment à chaque rejeu.
CREATE OR REPLACE VIEW public.ent_eleve_lien_finances WITH (security_invoker = true) AS
WITH payeurs AS NOT MATERIALIZED (
    SELECT l.id, l.etablissement_id, l.eleve_id, l.user_id, l.personne_id, l.foyer_id AS vie,
           public.ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AS debiteur
      FROM public.ent_eleve_lien l
      JOIN public.ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
     WHERE l.est_payeur AND l.foyer_id IS NOT NULL AND l.suspendu_le IS NULL AND p.fusionnee_dans IS NULL
       AND (l.date_debut IS NULL OR l.date_debut <= public.ent_aujourdhui_etab(l.etablissement_id))
       AND (l.date_fin IS NULL OR l.date_fin >= public.ent_aujourdhui_etab(l.etablissement_id)))
SELECT etablissement_id, eleve_id, user_id, personne_id, debiteur AS foyer_id, true AS payeur FROM payeurs
UNION ALL
SELECT s.etablissement_id, s.eleve_id, s.user_id, s.personne_id, p.debiteur, false
  FROM public.ent_eleve_lien_finance f
  JOIN public.ent_eleve_lien_famille s ON s.etablissement_id = f.etablissement_id AND s.id = f.lien_id
  JOIN payeurs p ON p.etablissement_id = s.etablissement_id AND p.eleve_id = s.eleve_id AND p.vie = s.foyer_id AND p.id <> s.id
 WHERE f.partage_finances AND NOT s.est_payeur
   -- Un compte se lit en entier : une interdiction pour un autre enfant facturé sur ce compte ferme aussi le partage. Une
   -- interdiction posée sur un simple nom compte pour le lien de cette personne avec cet enfant, s'il existe.
   AND NOT EXISTS (
        SELECT 1 FROM payeurs q
          LEFT JOIN public.ent_eleve_lien sl
                 ON sl.etablissement_id = q.etablissement_id AND sl.eleve_id = q.eleve_id AND sl.personne_id = s.personne_id
         CROSS JOIN LATERAL public.ent_lien_interdictions(q.etablissement_id, q.eleve_id, sl.id, s.personne_id,
                                                          COALESCE(sl.created_at, '-infinity')) i
         WHERE q.etablissement_id = p.etablissement_id AND q.debiteur = p.debiteur);

-- Qui RÈGLE quel compte, lien par lien : ses payeurs, ou, s'il n'en a plus aucun, ses anciens payeurs tant qu'il porte des
-- factures. Sans cela, passer de « le foyer paie » à « chacun paie seul » (ou l'inverse) ferait disparaître un impayé.
CREATE OR REPLACE VIEW public.ent_fin_payeur_compte WITH (security_invoker = true) AS
SELECT l.etablissement_id, l.id AS lien_id, l.eleve_id, l.user_id, l.personne_id, x.foyer_id, x.ancien
  FROM public.ent_eleve_lien l
  JOIN public.ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
 CROSS JOIN LATERAL (
        SELECT public.ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AS foyer_id, false AS ancien
         WHERE l.est_payeur AND l.foyer_id IS NOT NULL
        UNION ALL
        SELECT a.foyer_id, true
          FROM public.ent_eleve_lien_ancien_compte a
         WHERE a.etablissement_id = l.etablissement_id AND a.lien_id = l.id
           AND EXISTS (SELECT 1 FROM public.ent_fac_facture fa
                        WHERE fa.etablissement_id = a.etablissement_id AND fa.foyer_id = a.foyer_id AND fa.statut <> 'brouillon')
           AND NOT EXISTS (
                SELECT 1 FROM public.ent_eleve_lien q
                  LEFT JOIN public.ent_eleve_lien_finance g ON g.etablissement_id = q.etablissement_id AND g.lien_id = q.id
                 WHERE q.etablissement_id = a.etablissement_id AND q.est_payeur AND q.suspendu_le IS NULL
                   AND COALESCE(g.foyer_payeur_id, q.foyer_id) = a.foyer_id
                   AND (q.date_debut IS NULL OR q.date_debut <= public.ent_aujourdhui_etab(q.etablissement_id))
                   AND (q.date_fin IS NULL OR q.date_fin >= public.ent_aujourdhui_etab(q.etablissement_id)))) x
 WHERE l.suspendu_le IS NULL AND p.fusionnee_dans IS NULL
   AND (l.date_debut IS NULL OR l.date_debut <= public.ent_aujourdhui_etab(l.etablissement_id))
   AND (l.date_fin IS NULL OR l.date_fin >= public.ent_aujourdhui_etab(l.etablissement_id));

-- Participants famille d'un fil : la rubrique « messagerie » (6455), sauf le fil « facturation », qui suit les payeurs du compte
-- et reste ouvert à un payeur visé par une interdiction de remise.
CREATE OR REPLACE FUNCTION ent_msg_peupler_famille(p_fil UUID) RETURNS INTEGER
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    f ent_msg_fil%ROWTYPE;
    n INTEGER := 0;
    k INTEGER;
BEGIN
    SELECT * INTO f FROM ent_msg_fil WHERE id = p_fil;
    IF NOT FOUND THEN
        RETURN 0;
    END IF;
    IF f.audience = 'eleve' THEN
        INSERT INTO ent_msg_participant
            (id, etablissement_id, fil_id, eleve_id, cote, qualite, raison)
        VALUES (gen_random_uuid(), f.etablissement_id, f.id, f.eleve_id, 'eleve',
                CASE WHEN f.origine = 'eleve' THEN 'auteur' ELSE 'destinataire' END, 'eleve')
        ON CONFLICT DO NOTHING;
        GET DIAGNOSTICS k = ROW_COUNT;
        RETURN k;
    END IF;
    IF f.prive_user_id IS NOT NULL THEN
        INSERT INTO ent_msg_participant
            (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
        SELECT gen_random_uuid(), f.etablissement_id, f.id, ent_msg_personne_du_compte(f.etablissement_id, l.user_id),
               'famille', CASE WHEN f.origine = 'famille' THEN 'auteur' ELSE 'destinataire' END,
               'titulaire_foyer'
          FROM public.ent_eleve_lien_messagerie l
         WHERE l.etablissement_id = f.etablissement_id AND l.eleve_id = f.eleve_id
           AND l.user_id = f.prive_user_id
         LIMIT 1
        ON CONFLICT DO NOTHING;
        GET DIAGNOSTICS k = ROW_COUNT;
        RETURN k;
    END IF;
    IF f.foyer_id IS NOT NULL THEN
        INSERT INTO ent_msg_participant
            (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
        SELECT gen_random_uuid(), f.etablissement_id, f.id, ent_msg_personne_du_compte(f.etablissement_id, l.user_id),
               'famille', 'destinataire', 'payeur'
          FROM ent_eleve_lien_communicant l
         WHERE l.etablissement_id = f.etablissement_id AND l.eleve_id = f.eleve_id
           AND EXISTS (SELECT 1 FROM public.ent_fin_payeur_compte pc
                        WHERE pc.etablissement_id = l.etablissement_id AND pc.lien_id = l.id AND pc.foyer_id = f.foyer_id)
        ON CONFLICT DO NOTHING;
        GET DIAGNOSTICS k = ROW_COUNT;
        RETURN k;
    END IF;
    IF f.foyer_lecteur_id IS NOT NULL THEN
        INSERT INTO ent_msg_participant
            (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
        SELECT gen_random_uuid(), f.etablissement_id, f.id, ent_msg_personne_du_compte(f.etablissement_id, l.user_id),
               'famille', 'destinataire', 'titulaire_foyer'
          FROM public.ent_eleve_lien_messagerie l
         WHERE l.etablissement_id = f.etablissement_id AND l.eleve_id = f.eleve_id
           AND l.foyer_id = f.foyer_lecteur_id
        ON CONFLICT DO NOTHING;
        GET DIAGNOSTICS k = ROW_COUNT;
        RETURN k;
    END IF;
    IF f.vie_scolaire THEN
        INSERT INTO ent_msg_participant
            (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
        SELECT gen_random_uuid(), f.etablissement_id, f.id, ent_msg_personne_du_compte(f.etablissement_id, l.user_id),
               'famille', 'destinataire', 'vie_scolaire'
          FROM public.ent_eleve_lien_messagerie l
         WHERE l.etablissement_id = f.etablissement_id AND l.eleve_id = f.eleve_id
           AND l.autorite_parentale
           AND EXISTS (SELECT 1 FROM public.ent_eleve_lien_rubrique r
                        WHERE r.etablissement_id = l.etablissement_id AND r.id = l.id AND r.rubrique = 'vie_scolaire')
        ON CONFLICT DO NOTHING;
        GET DIAGNOSTICS k = ROW_COUNT;
        RETURN k;
    END IF;
    RETURN n;
END
$$;

-- Lecture d'un fil : corps de 493, seule la condition de la famille change (mêmes règles que ci-dessus, relues à chaque fois).
CREATE OR REPLACE FUNCTION ent_msg_fil_lisible(p_etab UUID, p_user UUID)
RETURNS TABLE (fil_id UUID)
LANGUAGE sql STABLE AS $$
    WITH moi AS (
        SELECT pe.id FROM public.ent_personne pe
         WHERE pe.etablissement_id = p_etab AND pe.user_id = p_user AND pe.fusionnee_dans IS NULL
        UNION
        SELECT s.id FROM public.ent_personne s
          JOIN public.ent_personne pe ON pe.id = s.fusionnee_dans AND pe.etablissement_id = s.etablissement_id
         WHERE pe.etablissement_id = p_etab AND pe.user_id = p_user
    ), mon_eleve AS (
        SELECT c.eleve_id FROM public.ent_eleve_compte c
         WHERE c.etablissement_id = p_etab AND c.user_id = p_user
    ), mes_boites AS (
        SELECT b.id FROM public.ent_msg_boite b
         WHERE b.etablissement_id = p_etab AND b.actif
           AND EXISTS (SELECT 1 FROM public.ent_msg_boite_membres(p_etab, b.id) bm WHERE bm.user_id = p_user)
    )
    SELECT f.id
      FROM public.ent_msg_fil f
     WHERE f.etablissement_id = p_etab
       AND EXISTS (
            SELECT 1 FROM public.ent_msg_participant p
             WHERE p.etablissement_id = f.etablissement_id AND p.fil_id = f.id
               AND p.au IS NULL AND p.suspendu_le IS NULL
               AND (p.personne_id IN (SELECT id FROM moi)
                    OR p.eleve_id IN (SELECT eleve_id FROM mon_eleve)
                    OR p.boite_id IN (SELECT id FROM mes_boites))
               AND (p.cote <> 'famille'
                    OR (f.foyer_id IS NULL AND EXISTS (
                         SELECT 1 FROM public.ent_eleve_lien_messagerie l
                                WHERE l.etablissement_id = f.etablissement_id AND l.user_id = p_user
                                  AND (l.eleve_id = f.eleve_id
                                       OR l.eleve_id IN (SELECT fe.eleve_id FROM public.ent_msg_fil_eleve fe
                                                          WHERE fe.etablissement_id = f.etablissement_id
                                                            AND fe.fil_id = f.id))
                                  AND (NOT f.vie_scolaire OR (l.autorite_parentale AND EXISTS (
                                       SELECT 1 FROM public.ent_eleve_lien_rubrique r
                                        WHERE r.etablissement_id = l.etablissement_id AND r.id = l.id
                                          AND r.rubrique = 'vie_scolaire')))))
                    OR (f.foyer_id IS NOT NULL AND EXISTS (
                         SELECT 1 FROM public.ent_eleve_lien_communicant l
                           JOIN public.ent_fin_payeur_compte pc ON pc.etablissement_id = l.etablissement_id
                                                               AND pc.lien_id = l.id AND pc.foyer_id = f.foyer_id
                                WHERE l.etablissement_id = f.etablissement_id AND l.user_id = p_user
                                  AND (l.eleve_id = f.eleve_id
                                       OR l.eleve_id IN (SELECT fe.eleve_id FROM public.ent_msg_fil_eleve fe
                                                          WHERE fe.etablissement_id = f.etablissement_id
                                                            AND fe.fil_id = f.id))
                                  AND (NOT f.vie_scolaire OR (l.peut_voir_vs AND l.autorite_parentale)))))
               AND (p.cote = 'etablissement'
                    -- F-6 : un fil sans aucun message n'est lisible que de son créateur (côté famille).
                    OR (f.created_by_user_id = p_user
                        AND NOT EXISTS (SELECT 1 FROM public.ent_msg m
                                         WHERE m.etablissement_id = f.etablissement_id AND m.fil_id = f.id))
                    OR EXISTS (SELECT 1 FROM public.ent_msg m
                                WHERE m.etablissement_id = f.etablissement_id AND m.fil_id = f.id
                                  AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now()
                                       OR m.auteur_user_id = p_user))))
$$;

-- Compte débiteur : corps de 522, une personne qui paie seule a un compte à son nom.
CREATE OR REPLACE FUNCTION ent_fin_compte_du_foyer(
    p_etab UUID, p_foyer UUID, p_par UUID DEFAULT NULL, p_origine TEXT DEFAULT 'reprise')
RETURNS UUID
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_compte UUID;
    v_personnes UUID[];
    v_nb INTEGER;
BEGIN
    SELECT id INTO v_compte FROM ent_fin_compte
     WHERE etablissement_id = p_etab AND foyer_id = p_foyer;
    IF v_compte IS NOT NULL THEN
        RETURN v_compte;
    END IF;
    SELECT array_agg(DISTINCT l.personne_id) INTO v_personnes
      FROM ent_eleve_lien l
     WHERE l.etablissement_id = p_etab AND public.ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) = p_foyer
       AND l.est_payeur AND l.personne_id IS NOT NULL;
    v_nb := COALESCE(cardinality(v_personnes), 0);
    v_compte := gen_random_uuid();
    INSERT INTO ent_fin_compte (
        id, etablissement_id, entite_facturation_id, type_debiteur, personne_id, foyer_id,
        libelle_facturation, etat, a_verifier, a_verifier_motif, origine, cree_par)
    SELECT v_compte, p_etab, ent_fin_entite_par_defaut(p_etab),
           CASE WHEN v_nb = 1 THEN 'personne' ELSE 'foyer' END,
           CASE WHEN v_nb = 1 THEN v_personnes[1] END,
           p_foyer,
           left(COALESCE(
                CASE WHEN v_nb = 1
                     THEN (SELECT btrim(COALESCE(p.prenom || ' ', '') || p.nom)
                             FROM ent_personne p WHERE p.etablissement_id = p_etab AND p.id = v_personnes[1])
                END,
                NULLIF(btrim(fo.libelle), ''), 'Foyer'), 200),
           'actif',
           v_nb <> 1,
           CASE WHEN v_nb = 0 THEN 'aucun_payeur_identifie'
                WHEN v_nb > 1 THEN 'plusieurs_payeurs_dans_le_foyer' END,
           p_origine, p_par
      FROM ent_foyer fo WHERE fo.etablissement_id = p_etab AND fo.id = p_foyer;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'ent_fin_compte_du_foyer : foyer % inconnu de l''établissement', p_foyer
            USING ERRCODE = 'foreign_key_violation';
    END IF;
    RETURN v_compte;
END
$$;

-- Reprise des désignations : corps de 522.
CREATE OR REPLACE FUNCTION ent_fin_reprendre_comptes(p_etab UUID, p_par UUID DEFAULT NULL)
RETURNS TABLE (comptes_crees INTEGER, pieces_rattachees INTEGER, foyers_a_verifier INTEGER,
               designations_creees INTEGER, eleves_a_verifier INTEGER)
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_avant INTEGER;
    v_apres INTEGER;
    v_pieces INTEGER := 0;
    v_verifier INTEGER;
    v_desig INTEGER := 0;
    v_eleves INTEGER := 0;
    r RECORD;
BEGIN
    SELECT count(*) INTO v_avant FROM ent_fin_compte WHERE etablissement_id = p_etab;
    FOR r IN
        SELECT DISTINCT f.foyer_id FROM ent_fac_facture f
         WHERE f.etablissement_id = p_etab AND f.compte_id IS NULL
    LOOP
        PERFORM ent_fin_compte_du_foyer(p_etab, r.foyer_id, p_par, 'reprise');
    END LOOP;
    -- Comptes aussi pour les foyers payeurs d'élèves (désignations reprises ci-dessous).
    FOR r IN
        SELECT DISTINCT public.ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AS foyer_id FROM ent_eleve_lien l
         WHERE l.etablissement_id = p_etab AND l.est_payeur AND l.foyer_id IS NOT NULL
           AND l.suspendu_le IS NULL
    LOOP
        PERFORM ent_fin_compte_du_foyer(p_etab, r.foyer_id, p_par, 'reprise');
    END LOOP;
    SELECT count(*) INTO v_apres FROM ent_fin_compte WHERE etablissement_id = p_etab;

    UPDATE ent_fac_facture f SET compte_id = c.id
      FROM ent_fin_compte c
     WHERE f.etablissement_id = p_etab AND f.compte_id IS NULL
       AND c.etablissement_id = p_etab AND c.foyer_id = f.foyer_id;
    GET DIAGNOSTICS v_pieces = ROW_COUNT;

    WITH liens AS (
        SELECT l.eleve_id, c.id AS compte_id,
               COALESCE(SUM(NULLIF(l.part_paiement, 0)), 0)::int AS part_pct,
               min(l.created_at)::date AS depuis
          FROM ent_eleve_lien l
          JOIN ent_fin_compte c ON c.etablissement_id = l.etablissement_id AND c.foyer_id = public.ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id)
         WHERE l.etablissement_id = p_etab AND l.est_payeur AND l.foyer_id IS NOT NULL
           AND l.suspendu_le IS NULL
           AND NOT EXISTS (SELECT 1 FROM ent_fin_designation d
                            WHERE d.etablissement_id = p_etab AND d.eleve_id = l.eleve_id)
         GROUP BY l.eleve_id, c.id
    ), totaux AS (
        SELECT eleve_id, SUM(part_pct) AS total, count(*) AS nb_comptes, gen_random_uuid() AS groupe_id
          FROM liens GROUP BY eleve_id
    ), ins AS (
        INSERT INTO ent_fin_designation (
            id, etablissement_id, groupe_id, eleve_id, categorie, compte_id, part_bps, rang, du, source,
            statut, acceptation, motif)
        SELECT gen_random_uuid(), p_etab, t.groupe_id, li.eleve_id, 'toutes', li.compte_id,
               -- M9 : le reste de la division va au premier payeur (ordre des comptes) ; somme = 100 %.
               CASE WHEN t.total = 0
                    THEN (10000 / t.nb_comptes)
                         + CASE WHEN row_number() OVER (PARTITION BY li.eleve_id ORDER BY li.compte_id) = 1
                                THEN 10000 - (10000 / t.nb_comptes) * t.nb_comptes ELSE 0 END
                    ELSE (li.part_pct * 10000 / t.total) END,
               1, li.depuis, 'reprise', 'effective', 'non_requise',
               'reprise des liens payeurs existants'
          FROM liens li JOIN totaux t ON t.eleve_id = li.eleve_id
         WHERE t.total = 100 OR t.total = 0
        RETURNING 1
    )
    SELECT count(*)::int INTO v_desig FROM ins;

    -- M9 : élèves ignorés (parts de liens dont le total n'est ni 0 ni 100, sans désignation) : comptés « à vérifier ».
    SELECT count(*)::int INTO v_eleves FROM (
        SELECT l.eleve_id FROM ent_eleve_lien l
         WHERE l.etablissement_id = p_etab AND l.est_payeur AND l.foyer_id IS NOT NULL AND l.suspendu_le IS NULL
           AND NOT EXISTS (SELECT 1 FROM ent_fin_designation d
                            WHERE d.etablissement_id = p_etab AND d.eleve_id = l.eleve_id)
         GROUP BY l.eleve_id
        HAVING COALESCE(SUM(NULLIF(l.part_paiement, 0)), 0) NOT IN (0, 100)) x;

    SELECT count(*) INTO v_verifier FROM ent_fin_compte
     WHERE etablissement_id = p_etab AND a_verifier AND origine = 'reprise';
    IF v_apres > v_avant OR v_pieces > 0 OR v_desig > 0 OR v_eleves > 0 THEN
        INSERT INTO ent_fin_reprise_rapport (
            id, etablissement_id, comptes_crees, pieces_rattachees, foyers_a_verifier,
            designations_creees, eleves_a_verifier, lance_par)
        VALUES (gen_random_uuid(), p_etab, v_apres - v_avant, v_pieces, v_verifier, v_desig, v_eleves, p_par);
    END IF;
    RETURN QUERY SELECT v_apres - v_avant, v_pieces, v_verifier, v_desig, v_eleves;
END
$$;

-- Mandat utilisable : corps de 5504. Le titulaire du mandat d'un compte resté sans payeur règle encore ses factures.
CREATE OR REPLACE FUNCTION public.ent_fin_mandat_utilisable(p_etab UUID, p_mandat UUID) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (
        SELECT 1 FROM public.ent_fac_sepa_mandat m
         WHERE m.etablissement_id = p_etab AND m.id = p_mandat AND m.statut = 'actif'
           AND (m.payeur_user_id IS NULL
                OR m.payeur_majeur
                OR EXISTS (SELECT 1 FROM public.ent_fin_payeur_compte l
                            WHERE l.etablissement_id = m.etablissement_id AND l.foyer_id = m.foyer_id
                              AND l.user_id = m.payeur_user_id)));
$$;

-- Montants des bourses et des aides : au payeur et à qui partage ses données financières. L'échelon et les montants disent les
-- ressources d'un foyer : si plusieurs comptes paient pour l'enfant (parents séparés), aucun parent ne les lit. Un titulaire
-- de l'autorité parentale qui ne paie pas suit le dossier sans les montants. Le réglage de l'établissement ouvre les montants
-- à tous les payeurs et titulaires. Sans payeur connu, ils vont au titulaire.
CREATE TABLE IF NOT EXISTS public.brs_reglage_famille (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    montants_aux_titulaires BOOLEAN NOT NULL DEFAULT false,
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['brs_reglage_famille']);

CREATE OR REPLACE FUNCTION public.ent_brs_montants_visibles(p_etab UUID, p_eleve UUID, p_user UUID) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH vus AS (
        SELECT f.user_id, f.foyer_id, f.payeur FROM public.ent_eleve_lien_finances f
         WHERE f.etablissement_id = p_etab AND f.eleve_id = p_eleve
    ), ouvert AS (
        SELECT COALESCE((SELECT r.montants_aux_titulaires FROM public.brs_reglage_famille r
                          WHERE r.etablissement_id = p_etab), false) AS oui
    )
    SELECT EXISTS (SELECT 1 FROM public.ent_eleve_compte ec
                     JOIN public.ent_eleve m ON m.etablissement_id = ec.etablissement_id AND m.id = ec.eleve_id
                    WHERE ec.etablissement_id = p_etab AND ec.eleve_id = p_eleve AND ec.user_id = p_user
                      AND public.ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut,
                                                      public.ent_aujourdhui()))
        OR (EXISTS (SELECT 1 FROM vus WHERE user_id = p_user)
            AND ((SELECT oui FROM ouvert) OR (SELECT count(DISTINCT foyer_id) FROM vus WHERE payeur) = 1))
        OR (EXISTS (SELECT 1 FROM public.ent_eleve_lien_famille l
                     WHERE l.etablissement_id = p_etab AND l.eleve_id = p_eleve AND l.user_id = p_user AND l.autorite_parentale)
            AND ((SELECT oui FROM ouvert) OR NOT EXISTS (SELECT 1 FROM vus WHERE payeur)));
$$;
