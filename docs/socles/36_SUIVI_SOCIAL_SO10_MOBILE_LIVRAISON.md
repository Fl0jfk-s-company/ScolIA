# Socle 36 (suivi social), lot SO10 — mobile « Parler à quelqu'un » : livraison

**Date :** 2026-12-13. **Module :** `PARLER` (Android et iOS), ordre d'affichage 230, profil élève seulement.

## Livré
* **Je voudrais parler à quelqu'un** (SOC-150, SOC-152, SOC-160) : l'élève choisit la psychologue, l'assistant social, l'infirmerie, la vie scolaire ou un adulte de confiance, **sans motif**, avec un mot facultatif, pour lui ou pour un camarade. Les numéros 15, 3114 et 3018 et la promesse de confidentialité passent avant le formulaire. Une coupure rejoue la même clé d'idempotence (aucun doublon).
* **Mes demandes** (SOC-158) : statut (« envoyée », « lue le … », « terminée »), réponses reçues, rendez-vous proposés avec « Je confirme » ou « Ça ne me convient pas ». Les rendez-vous ne sont jamais visibles des parents.
* Le module n'apparaît que si le serveur accorde le droit `suivi.demande.emettre` (profil élève). Aucune lecture ni écriture ne passe par le cache hors ligne.
* Cœur Android (`ParlerQuelquun.kt`) et iOS (`ParlerQuelquun.swift`) testés ; écrans Compose et SwiftUI ; une ligne dans chaque registre.

## Vérifié, non vérifié
Vérifié : tests du cœur Android (`ParlerQuelquunTest`, `RegistreModulesTest`) en local avec `-Pscolia.coreSeulement=true`. **Non compilés en local** : les écrans Compose (Android SDK absent) et tout Swift (Xcode absent) ; la CI des deux plateformes en jugera.

## Hors du lot
Préoccupation hors ligne chiffrée, agenda et validation du professionnel (restent sur le web ; la file et le traitement des demandes se font sur `/web/suivi/demandes`), écran sécurisé, notifications (aucune par conception : R-SOC6).
