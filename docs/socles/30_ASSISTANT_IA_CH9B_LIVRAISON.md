# Socle 30 — CH9b : l'assistant du personnel sur mobile (livraison)

Fiche : `conceptions/LOTS_IA_FICHES_CODE.md`, § CH9a / CH9b. Module `ASSISTANT_IA` (Android Kotlin/Compose et iOS SwiftUI), sur le
registre de modules, ordre d'affichage 255, **sans route serveur neuve** : il consomme les routes `/ia/*` d'`ent-api/src/ia.rs`
(déjà en Bearer, comme toutes les routes de l'API). Personnel seulement, droit `ia.utiliser` (le serveur reste seul juge ; l'appli
n'affiche que ce que `/roles/mes-droits` ouvre, puis ne montre une fonction que si `GET /ia/etat` la dit ouverte).

| Écran | Ce que fait la personne | Routes |
|---|---|---|
| Accueil | état (actif, sans modèle, fonctions ouvertes), quota du jour | `GET /ia/etat`, `GET /ia/consommation` |
| Reformuler un texte | colle un texte (4 000 caractères), lit la reformulation ; avertissement « aucune donnée d'élève » | `POST /ia/taches/texte.reformuler` |
| Question aux documents | pose une question, lit la réponse et **ses sources** ; sans source : « je n'ai rien trouvé » | `POST /ia/documents/question` |
| Préparer une réponse | choisit un fil de messagerie, donne une consigne, **ouvre la carte** ; rien n'est envoyé | `GET /messages/fils` (existant), `POST /ia/messages/preparer` |
| Carte de brouillon | relit l'aperçu rédigé par le serveur, décoche des éléments, **confirme** ou **abandonne** ; relit le nouvel aperçu si la situation a changé | `GET /ia/brouillons/{id}`, `POST …/confirmer`, `POST …/abandonner`, `POST …/elements/{rang}/retenir` |
| Mes conversations | liste (échéance d'effacement), lecture, effacement | `GET /ia/conversations`, `GET|DELETE /ia/conversations/{id}` |

## Règles tenues
- **Mention permanente** « vous échangez avec un assistant automatique » (art. 50, R-CH19), affichée même en erreur ; « produit par une IA » ou « réponse automatique, sans modèle » sous chaque réponse.
- **Rendu en texte seulement** (`Text`, `Text(verbatim:)`), jamais de HTML (R-CH48) ; **rien n'est gardé sur l'appareil** (R-CH10) : aucun cache, aucune lecture hors ligne.
- **L'assistant ne confirme jamais** : la confirmation est un geste de la personne sur la carte ; le serveur re-vérifie les droits et l'état (`refuse_reverification` se lit, rien n'est exécuté). La confirmation n'envoie **aucun corps** (le serveur en refuse un).
- Écritures avec clé d'idempotence liée à l'intention (rejouable après une coupure sans doublon). Un refus du serveur (quota, coupe-circuit, fonction fermée, 403) se lit tel quel.
- Aucune règle métier dans l'appli : états, niveaux et libellés d'écran seulement.

## Contrat
`contrat/mobile/routes.d/assistant_ia.txt` (12 routes), fixtures `contrat/mobile/assistant_ia/` (9 cas), test `ContratModule` sur les deux plateformes.

## Vérifié / non vérifié
- **Vérifié :** `./gradlew -Pscolia.coreSeulement=true :core:test` entièrement vert (dont `AssistantIaTest`, 10 tests, le registre des modules et la caractérisation des capacités) ; format de `routes.d` contrôlé (pas de doublon).
- **Non compilé ici :** l'écran Compose (pas de SDK Android dans ce poste : `dl.google.com` refusé) et tout le Swift (pas de chaîne Swift) ; ils passent par la CI Android (`assembleRelease`, `lintDebug`) et la CI Mac/Swift.

## Hors lot (suite possible)
- **Dictée sur l'appareil** (CH9b, dépend du socle 11) et biométrie renforcée pour N3 : le niveau N3 est aujourd'hui décidé par le serveur (assurance de session) et affiché ; l'appli ne pose aucune règle propre.
- Écrire dans une conversation et recevoir la réponse du modèle : le serveur n'enregistre pas encore la réponse (voir `30_ASSISTANT_IA_CH5C_LIVRAISON.md`) ; retour utile / pas utile (l'identifiant du journal n'est pas renvoyé).
- Réglages, journal, incidents, gestion des documents : restent sur le web (D-003).
- Familles et élèves : fermés par défaut tant que l'AIPD, la notice et la lecture juridique manquent (CH12, CH13).

## Pile
Cette PR est empilée sur la PR 699 (CH5c web), elle-même sur la PR 566 (CH1c à CH7b, CH8) : les routes `/ia/*` n'existent pas encore dans `ENT`.
