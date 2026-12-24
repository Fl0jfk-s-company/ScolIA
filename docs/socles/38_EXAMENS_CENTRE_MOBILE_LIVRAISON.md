# Socle 38 — Centre d'examen sur mobile : livraison (lot EX16, côté appli)

Module `EXAMENS_CENTRE` « Centre d'examen » (Android Kotlin/Compose et iOS SwiftUI), registre de modules, ordre d'affichage 264,
**sans route serveur neuve** : il consomme les routes de `ent-api/src/examens_ex16.rs` (EXA-402 à 405) et `GET /personnel/search`.
Visible du **personnel qui a le droit `examens.session_gerer`** (affichage seulement : le serveur reste seul juge, D-017).

| Geste | Route |
|---|---|
| Lister les sessions de centre d'examen (nature `centre_national`), problèmes à régler | `GET /examens/tableau-de-bord` |
| Suivre la chaîne des sujets d'une session, épreuve par épreuve | `GET /examens/centre/sessions/{id}/suivi` |
| Chercher un témoin parmi le personnel | `GET /personnel/search?q=` |
| Réception des sujets (coffre, deux témoins) | `POST /examens/centre/epreuves/{id}/reception` |
| Ouverture des enveloppes (scellés intacts ou non, observation, deux témoins) | `POST /examens/centre/epreuves/{id}/ouverture` |
| Remise des copies (nombre, destinataire) | `POST /examens/centre/epreuves/{id}/bordereau` |

## Règles tenues

- L'écran ne propose que **la prochaine étape** de la chaîne (réception, puis ouverture, puis remise), telle que le serveur la calcule
  (`etape`) ; le serveur reste juge de l'ordre.
- Chaque étape est un **procès-verbal** : jour et heure saisis à l'heure de Paris (convertis en UTC), **deux témoins distincts**
  choisis dans le personnel, rien de pré-rempli à la place de la personne (scellés « à préciser » au départ). Observation obligatoire
  si les scellés ne sont pas intacts. Le texte de l'écran rappelle que le procès-verbal ne se modifie pas.
- Une session purgée est en consultation seule.
- Écritures avec clé d'idempotence liée à l'intention (rejouable sans doublon). Rien n'est gardé hors ligne (préfixe `/examens/centre/`).
- La réception des listes de l'autorité, la purge, les registres RGPD et la préparation des sessions restent sur le web (D-003).

## Contrat et tests

- `contrat/mobile/routes.d/examens_centre.txt` ; fixtures `contrat/mobile/examens_centre/` (6) rejouées par `ContratModule`.
- `ExamensCentreTest.kt` / `ExamensCentreTests.swift` : décodage, ordre de la chaîne, conversion Paris vers UTC, deux témoins distincts,
  validation des trois procès-verbaux, requêtes émises, visibilité par droit et profil.

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écran Compose et tout le Swift (CI Android et Mac).
**Non couvert (suite possible) :** cérémonies de remise des diplômes côté personnel (liste, convocation, tenue).
