# Socle 33 (visio), lot VI1d : transport HTTP réel vers le serveur média

**Statut : implémenté et testé (tests locaux), non validé en conditions réelles (aucun LiveKit joint).**

- `ent-api/src/visio_transport.rs` : `TransportUreq`, implémentation de `TransportHttp` (POST JSON, jeton porteur) avec `ureq` 3.
  Délais courts (connexion 3 s, total 8 s), aucune redirection suivie, erreur sans adresse ni jeton.
- Statuts traduits vers `ErreurMedia` : 2xx → succès, 404 → `SalleInconnue`, 401/403 → `Refuse`, autre ou réseau → `Indisponible`.
- `visio.rs` utilise ce transport à la place du transport vide du lot VI1c : `retirer` (exclusion) et `fermer` (fin de salle)
  passent désormais réellement par l'API Twirp de LiveKit (`RemoveParticipant`, `DeleteRoom`).
- Tests : serveur HTTP local sur 127.0.0.1 (succès avec jeton et corps, 404/403/500, serveur injoignable).

## Reste
Fermeture de la salle à l'annulation ou au déplacement du rendez-vous (R-VI3), exclusion par l'hôte, page d'entrée Leptos.
