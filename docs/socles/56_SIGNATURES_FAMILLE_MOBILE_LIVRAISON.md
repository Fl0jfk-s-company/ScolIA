# Signatures de la famille sur mobile : PAI et carnet (livraison)

Pas de nouveau module : deux gestes ajoutés aux écrans existants (Android et iOS). Aucune route serveur ajoutée.

| Étape | État |
|---|---|
| Découvert | oui : « la signature se fait sur le web » (PAI, carnet), écart relevé le 2026-12-25 |
| Implémenté | oui : cœur Kotlin et Swift, boutons Compose et SwiftUI |
| Testé | cœur Kotlin (`SignaturesFamilleTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## PAI (`POST /sante/pai-v2/{id}/signatures`)
Sous la version « à signer », le titulaire (ou l'élève majeur) voit les sorties, l'ordonnance et les consignes du catalogue (jamais
de contenu médical), confirme, et l'appli envoie `{version, empreinte, partie}` : la signature porte sur l'empreinte lue, le serveur
refuse si la version a changé. Le bouton n'apparaît que si la partie (`titulaire` ou `eleve`) manque sur la version.
## Carnet (`POST /carnet/{id}/signer`)
Bouton « Signer » sur chaque mot du carnet à signer (écran Absences de la famille), avec confirmation.

Clés d'idempotence : PAI `pai-signature:{pai}:v{version}:{partie}`, carnet `carnet-signature:{entrée}`. Rien en cache hors ligne.
