import Foundation

// Remplacements de surveillants, miroir de `RemplacementsSurveillants.kt`. Le mobile ne sert qu'à répondre (disponible ou
// non, créneau par créneau) : créer, choisir et annuler restent sur le web (D-003). Rien n'est gardé hors ligne.

public struct ReponseCreneau: Decodable, Equatable, Sendable {
    public let userId: String
    public let nom: String
    public let disponible: Bool
}

public struct CreneauRemplacement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let debut: String
    public let fin: String
    public let retenu: String?
    public let reponses: [ReponseCreneau]
}

public struct DemandeRemplacement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let jour: String
    public let remplace: String
    public let mission: String
    public let lieu: String?
    public let limite: String
    /// `ouverte`, `close` ou `annulee`.
    public let etat: String
    public let invite: Bool
    public let creneaux: [CreneauRemplacement]
}

/// Logique d'écran pure. Aucune règle métier : le serveur décide, y compris la clôture des réponses.
public enum RemplacementsSurveillants {
    public static let chemin = "/personnels/remplacements-surveillants"

    /// Les demandes où l'on a été prévenu : celles encore ouvertes d'abord, puis par jour.
    public static func miennes(_ l: [DemandeRemplacement]) -> [DemandeRemplacement] {
        l.filter(\.invite).sorted {
            let a = $0.etat == "ouverte", b = $1.etat == "ouverte"
            return a != b ? a : $0.jour < $1.jour
        }
    }

    public static func titre(_ d: DemandeRemplacement) -> String { "\(MesMissions.jour(d.jour)) : \(d.mission)" }

    public static func detail(_ d: DemandeRemplacement) -> String {
        var parties = ["Remplace \(d.remplace)"]
        if let lieu = d.lieu, !lieu.isEmpty { parties.append(lieu) }
        return parties.joined(separator: ", ")
    }

    public static func etat(_ d: DemandeRemplacement) -> String {
        switch d.etat {
        case "ouverte": return "Ouverte"
        case "close": return "Pourvue"
        default: return "Annulée"
        }
    }

    public static func horaire(_ c: CreneauRemplacement) -> String { "\(c.debut.prefix(5)) - \(c.fin.prefix(5))" }

    /// Ma réponse au créneau, `nil` si je n'ai pas encore répondu. La gestion voit aussi celles des autres : on les écarte.
    public static func maReponse(_ c: CreneauRemplacement, moi: String) -> Bool? {
        c.reponses.first { $0.userId == moi }?.disponible
    }

    public static func libelleReponse(_ r: Bool?) -> String {
        switch r {
        case true?: return "Vous êtes disponible"
        case false?: return "Vous n'êtes pas disponible"
        case nil: return "Pas encore répondu"
        }
    }
}

public extension Module {
    static let remplacements = Module(id: "remplacements", titre: "Remplacements", ordre: 164, symbole: "person.2.wave.2")
}

public extension RemplacementsSurveillants {
    /// Tout membre du personnel peut être prévenu ; le serveur ne rend que les demandes qui le concernent.
    static let declaration = DeclarationModule(.remplacements) { c in c.profil == .personnel }
}

private struct ReponseEnvoyee: Encodable {
    let creneau: String
    let disponible: Bool

    /// Le serveur attend un couple `[créneau, disponible]`.
    func encode(to encoder: Encoder) throws {
        var c = encoder.unkeyedContainer()
        try c.encode(creneau)
        try c.encode(disponible)
    }
}

private struct ReponsesEnvoyees: Encodable {
    let reponses: [ReponseEnvoyee]
}

public extension ApiClient {
    func remplacementsSurveillants() async throws -> [DemandeRemplacement] {
        try await get(RemplacementsSurveillants.chemin)
    }

    func repondreRemplacement(demande: String, creneau: String, disponible: Bool) async throws -> [DemandeRemplacement] {
        let corps = try Self.encodeur.encode(ReponsesEnvoyees(reponses: [ReponseEnvoyee(creneau: creneau, disponible: disponible)]))
        return try decoder(try await envoyer("POST", "\(RemplacementsSurveillants.chemin)/\(demande)/reponses", corps: corps))
    }
}
