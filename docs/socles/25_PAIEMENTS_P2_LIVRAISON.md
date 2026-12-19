# Socle 25, lot P2 — mandats SEPA électroniques et papier (livraison)

**Migration :** `5504_paiements_p2_mandats.sql` (plage 5500–5599 ; 5503 reste réservée à P1d). **Dépend de :** F0, F2. Indépendant de la PR 270 (caisses).

## Ce qui est livré
- **Création par le payeur seulement** (R-P4, CF-41) : `POST /paiements/mandats`. Un non-payeur du foyer, la comptabilité, un professeur sont refusés. **RUM attribuée par le serveur** (`{ICS court}-{AA}-{n}`, ≤ 35 car., compteur continu). IBAN contrôlé (format **et modulo 97**), **chiffré** et **empreinte HMAC** ; jamais rendu en clair (masque).
- **Signature par passkey** : défi WebAuthn tiré par le serveur, lié au texte (masque de l'IBAN + empreinte HMAC), à l'intention, au signataire et à un nonce ; à usage unique (brûlé avant vérification), 5 minutes ; vérification utilisateur exigée ; compteur appliqué. Le **titulaire** signe avec son propre compte quand il diffère du payeur (compte joint, grand-parent lié au foyer). **Preuve** ajoutée (déclencheur : ajout seul) et **recalculable** (`GET /paiements/mandats/{id}/preuve` : `texte_verifie`).
- **Mandat papier** : saisi par la comptabilité, **scan obligatoire** (pièce du coffre), second contrôle par **une autre personne** (paramètre `mandat_papier_double_controle`, vrai par défaut, S-171).
- **États** : `en_attente_signature → actif → suspendu → revoke | caduc | remplace`. Un mandat ne naît pas actif et ne le devient que par preuve ou scan (déclencheur) ; un mandat révoqué, caduc ou remplacé ne revient pas ; la RUM ne change jamais.
- **Avenant** (PAY-117) : nouvelle **version** (même RUM), signée comme un mandat ; l'ancien IBAN reste chiffré dans `ent_fin_mandat_version` (ajout seul) ; `amendement_a_transmettre` posé pour le fichier du lot P3b (`AmdmntInd`).
- **Changement de payeur** : `ent_fin_mandat_utilisable` (SQL) refuse tout prélèvement sur le mandat d'un payeur qui n'est plus payeur du foyer (garde `ent_fac_sepa_prelevement_garde` reprise, jamais de transfert).
- **Caducité** (PAY-121, CF-52) : 36 mois sans collecte, **avis 30 jours avant**, date **injectée** (`rendre_mandats_caducs(etab, jour)`) ; `POST /paiements/mandats/caducite` pour la comptabilité.
- **Invitation à re-signer** (PAY-113, PAY-221) : notification au payeur ; mandats historiques signalés « preuve non conservée », jamais révoqués d'office.
- **Colonne `entite_facturation_id`** (PAY-226). Élève majeur : signe son propre mandat (`payeur_majeur`).
- **Événements** `paiements.mandat_*` : identifiants seulement (ni montant, ni IBAN, ni titulaire). Journal financier à chaque geste.
- **Web** : `/web/mes-mandats` (famille : créer, signer par passkey, révoquer) et `/web/mandats` (comptabilité : contrôler un papier, suspendre, réactiver, inviter, révoquer motivé). **Aucun IBAN complet affiché.**

## Droits
`facturation.gerer` / `facturation.lire` pour le personnel, comme P1a. La bascule vers `paiements.mandats.gerer` se fait **une seule fois** au lot P1d (règle 21).

## Reste à faire (hors P2)
- Mobile P-M1 (signature du mandat par passkey) : écran à concevoir, non livré ici.
- Création d'un mandat par code SMS (socle 7) : seule la passkey est livrée.
- Usage de `entite_facturation_id` et de `amendement_a_transmettre` : lots P3a et P3b.

## Tests
`tests_paiements_p2` (3 tests sur base) : payeur seul, RUM serveur, IBAN modulo 97, scellement, signature, rejeu, preuve vérifiable et cloisonnée, ajout seul, payeur sorti, avenant, suspension, caducité à date injectée, papier (scan, double contrôle), événements sans montant. Web : `modules::mandats::modele`.
