# Socle 24 — écrans web des comptes payeurs (livraison)

Statut : implémenté et testé (unitaires, clippy SSR et wasm32). Non validé par un utilisateur, pas prêt pilote.

## Fait
- **Guichet financier** `/web/guichet` (`facturation.guichet`) : preuve d'identité du payeur (présentiel, espace connecté, rappel au numéro enregistré), recherche par nom et prénom complets, un seul compte à la fois (solde en phrase, échéances, documents selon le rôle ; l'accueil n'a pas les documents). L'écran prévient que chaque recherche et chaque consultation est journalisée et comptée dans le quota quotidien ; aucune relance automatique. 403 affiché comme information.
- **Payeurs d'un élève** `/web/payeurs` : répartition en vigueur par catégorie et par date (parts en pourcentage, rang, origine, alerte si catégorie non facturée) ; proposition d'une répartition (jusqu'à 4 payeurs, pièce de répartition facultative : avec pièce effective, sans pièce en attente d'acceptation) ; conséquences sur les pièces déjà émises, regroupées par changement de payeur : appliquer (confirmation, brouillons à émettre ailleurs) ou refuser (motif obligatoire).
- Client `ent-web-api/src/finances_comptes.rs` (types partagés d'`ent-types`, ré-exportés en `finances_comptes_types`), modèle pur `modules/finances_comptes/modele.rs` (parts en points de base, validation de forme, regroupement), CSS `finances-comptes.css`, menu (« Guichet financier », « Payeurs d'un élève »).

- **Comptes débiteurs** `/web/comptes-debiteurs` (lot 2) : trois rubriques. Comptes (filtres type et « à vérifier », création d'un organisme payeur : SIRET et Chorus Pro contrôlés par le serveur) ; prises en charge d'organismes (liste avec organisme et élève nommés, création, réactivation d'une prise échue avec nouvelle fin et motif journalisé, recherche des prises à renouveler ou échues : jour de référence celui du serveur) ; tâches financières (ouvertes, résolues, abandonnées ; abandon motivé). Référence de prise en charge masquée par le serveur pour qui n'a pas `facturation.lire`.

- **Espace famille** `/web/repartition-payeurs` (lot 3) : les changements de payeur qui attendent la réponse de la personne connectée ; accepter ou refuser (confirmations ; un refus ne change rien et prévient le secrétariat). Nouvelle route serveur `GET /finances/famille/designations-a-accepter` (`DesignationAAccepterDto`) : le payeur ne voit que l'élève (prénom), la catégorie, la date d'effet, **ses** parts et le **nombre** des autres payeurs ; jamais leur identité, leur part, la pièce ni le motif ; un tiers reçoit une liste vide. Test labo ajouté (`cf_74…`) et cas de séparation entre établissements.

## Règles tenues
Aucune règle métier côté écran : somme des parts, pièce exigée, comptes liés à l'élève, quota et droits restent au serveur. Montants en centimes, parts en points de base, jamais de flottant. Aucune adresse ni IBAN affichés.

## Reste à faire (lots suivants)
- Espace famille : mes comptes (`/finances/mes-comptes`), acceptation ou refus d'une désignation, demande de répartition d'un parent seul.
- Pièce jointe d'un jugement (document), transfert à l'élève majeur, journal financier, réglage du quota du guichet.

## Journal financier et quota du guichet (`/web/journal-financier`)

- Journal append-only des gestes financiers (50 / 100 / 200 / 500 lignes), dates en heure de Paris, gestes et casquettes en libellés lisibles.
- Quota quotidien du guichet par agent (1 à 1000, 30 par défaut) : formulaire visible seulement avec `facturation.parametrer` ; le serveur reste seul juge (403 affiché en information).
- Entrée de menu « Journal financier » dans le bloc facturation du personnel.
