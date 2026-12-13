# Socle 37 (orientation) : écrans web

Le serveur OR1 à OR10 est dans ENT (migrations 2740 à 2752). Cette livraison ajoute la première interface : page `/web/orientation` (entrée de menu avec le droit `orientation.gerer`), client `ent-web-api/src/orientation.rs`.

| Section | Contenu | Routes serveur |
|---|---|---|
| Plan de l'année | objectifs et demi-journées prévues par niveau, couverture planifiée et tenue, niveau « à combler » | `GET/POST /orientation/plan` |
| Activités | création (type, horaires de Paris, public imposé ou sur inscription), niveau visé, publication, clôture, annulation, participants et pointage | `/orientation/activites…`, `/orientation/types` |
| Rencontres obligatoires | campagnes par niveau avec synthèse, tableau limité au périmètre, proposition de rendez-vous, clôture (faite, refusée, impossible avec motif) | `/orientation/rencontres/…` |
| Entretiens | entretiens à traiter, compte rendu minimal, partage des suites, annulation | `/orientation/entretiens/…` |

## Limites connues
- Planification d'un entretien (choix du responsable), inscription d'un élève à une activité sur volontariat, encadrants, copie du plan d'une année à l'autre : routes serveur prêtes, écrans à venir.
- OR4 (carnet), OR5 (Affelnet, résultats, inscription effective), OR7 à OR10 : serveur seul, sans écran.
- **Mobile** : aucun écran Orientation dans ENT ; non fait ici car Gradle et Xcode sont indisponibles dans cet environnement et le code mobile ne peut pas y être vérifié. À traiter dans un lot dédié.

## Vérifications
Clippy `-D warnings` et 1 104 tests des crates web (dont les tests de libellés et de l'heure de Paris, été et hiver).
