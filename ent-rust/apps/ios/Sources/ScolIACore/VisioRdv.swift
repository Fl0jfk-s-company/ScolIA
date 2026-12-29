import Foundation

/// Visioconférence d'un rendez-vous (socle 33, lot VI1c), miroir de `VisioRdv.kt` : la famille « rejoint » son rendez-vous
/// parents-professeurs réservé. Le serveur décide de tout (rendez-vous réservé par moi, fenêtre d'ouverture, salle d'attente,
/// droit `visio.entrer`) et ne rend l'adresse du serveur média et le jeton qu'une fois l'entrée permise ; le jeton ne se garde
/// nulle part (ni disque, ni journal) et n'est jamais affiché. Le média passe par le SDK LiveKit natif (Apache-2.0), branché
/// dans l'appli (`App/`), pas dans ces bibliothèques (le cœur reste testable sous Linux).
public enum VisioRdv {
    /// Ouverture indicative du bouton : 10 minutes avant le début, jusqu'à 15 minutes après la fin (règles du serveur, R-VI10). Le serveur reste juge.
    public static let avant: TimeInterval = 10 * 60
    public static let apres: TimeInterval = 15 * 60

    /// En salle d'attente, on redemande à entrer toutes les 7 secondes tant que l'écran est ouvert.
    public static let relanceAttenteNanosecondes: UInt64 = 7_000_000_000

    /// Aucun écran enseignant n'ouvre encore la salle : « Rejoindre » échouerait à chaque appui. Passer à `true` quand cet écran
    /// existe et que le créneau dit s'il est en visio.
    public static let ecranEnseignantLivre = false

    public static let messageAttente = "Vous êtes dans la salle d'attente : l'enseignant va vous admettre."
    public static let messageIndisponible = "La visioconférence n'est pas disponible pour le moment."
    public static let messageAdresseRefusee = "Le serveur de visioconférence indique une adresse non sécurisée : connexion refusée."
    public static let messageNonPrise = "La visioconférence n'est pas disponible dans cette version de l'appli."

    private static func date(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        if let d = f.date(from: iso) { return d }
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f.date(from: iso)
    }

    /// Le bouton « Rejoindre » est proposé pour mon rendez-vous, de `avant` avant le début à `apres` après la fin.
    public static func rejoignable(_ c: CreneauVu, maintenant: Date, salleOuvrable: Bool = ecranEnseignantLivre) -> Bool {
        if !salleOuvrable { return false }
        guard Rencontres.annulerPossible(c), let debut = date(c.debut), let fin = date(c.fin) else { return false }
        return maintenant >= debut.addingTimeInterval(-avant) && maintenant < fin.addingTimeInterval(apres)
    }

    /// Adresse du serveur média : chiffrée (`wss://`) obligatoirement ; sinon refusée avant toute connexion.
    public static func adresseAcceptable(_ url: String?) -> Bool {
        guard let url else { return false }
        return url.hasPrefix("wss://") && url.count > 8
    }

    /// Ce que l'écran doit faire de la réponse du serveur.
    public enum Issue: Equatable, Sendable {
        case enAttente
        case entree(url: String, jeton: String)
        case refus(String)
    }

    public static func issue(_ e: EntreeVisio) -> Issue {
        if e.etat == "attente" { return .enAttente }
        if e.etat == "admis" {
            guard adresseAcceptable(e.url) else { return .refus(messageAdresseRefusee) }
            if let url = e.url, let jeton = e.jeton, !jeton.trimmingCharacters(in: .whitespaces).isEmpty { return .entree(url: url, jeton: jeton) }
        }
        return .refus(messageIndisponible)
    }

    /// Message pour une erreur de serveur (503 : serveur média non configuré).
    public static func messageErreur(_ e: Error) -> String {
        if case ErreurApi.refus(let statut, _) = e, statut == 503 { return messageIndisponible }
        return e.localizedDescription
    }
}

/// Réponse de `POST /visio/rdv/{creneau_id}/rejoindre` : `attente`, ou `admis` avec l'adresse, la salle et le jeton.
public struct EntreeVisio: Codable, Equatable, Sendable, CustomStringConvertible {
    public let etat: String
    public let url: String?
    public let salle: String?
    public let jeton: String?
    public let role: String?
    public let sessionId: String?
    public init(etat: String, url: String? = nil, salle: String? = nil, jeton: String? = nil, role: String? = nil, sessionId: String? = nil) {
        self.etat = etat; self.url = url; self.salle = salle; self.jeton = jeton; self.role = role; self.sessionId = sessionId
    }
    /// Jamais le jeton dans un journal.
    public var description: String { "EntreeVisio(\(etat))" }
}

public extension ApiClient {
    /// Demande à entrer dans la salle du rendez-vous. Pas de clé d'idempotence réutilisée : on peut redemander (salle d'attente).
    func rejoindreVisio(_ creneauId: String) async throws -> EntreeVisio {
        try decoder(try await envoyer("POST", "/visio/rdv/\(seg(creneauId))/rejoindre", corps: Data("{}".utf8)))
    }
}
