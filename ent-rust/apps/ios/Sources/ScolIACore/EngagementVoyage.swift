import Foundation

// « Autorisation de voyage » (famille), miroir de `EngagementVoyage.kt` : accepter ou refuser, pour son enfant, l'engagement d'une
// sortie ou d'un voyage. Routes `GET /voyages-engagements`, `POST /voyages/{id}/engagement/{participant}/signer` (corps `{decision}`).
// Le serveur juge tout (lien parent-enfant, sortie ouverte, `signable`). Jamais gardé hors ligne.

public struct EngagementVoyage: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { "\(sortieId)/\(participantId)" }
    public let sortieId: String
    public let participantId: String
    public let titre: String
    public let debut: String
    public let fin: String
    public let pointRendezVous: String?
    public let enfantPrenom: String
    /// `accepte`, `refuse` ou absent tant que rien n'est signé.
    public let decision: String?
    public let signable: Bool
    public init(sortieId: String, participantId: String, titre: String, debut: String, fin: String, pointRendezVous: String? = nil,
                enfantPrenom: String, decision: String? = nil, signable: Bool = false) {
        self.sortieId = sortieId; self.participantId = participantId; self.titre = titre; self.debut = debut; self.fin = fin
        self.pointRendezVous = pointRendezVous; self.enfantPrenom = enfantPrenom; self.decision = decision; self.signable = signable
    }
}

public struct DecisionEngagement: Encodable, Equatable, Sendable { public let decision: String }

public struct EtatEngagementVoyage: Decodable, Equatable, Sendable { public let etat: String }

public extension Module {
    static let engagementVoyage = Module(id: "engagementVoyage", titre: "Autorisation de voyage", ordre: 172, symbole: "signature")
}

public extension ApiClient {
    func engagementsVoyage() async throws -> [EngagementVoyage] { try await get("/voyages-engagements") }

    func signerEngagementVoyage(_ e: EngagementVoyage, decision: String, cle: String? = nil) async throws -> EtatEngagementVoyage {
        let corps = try Self.encodeur.encode(DecisionEngagement(decision: decision))
        return try decoder(try await envoyer("POST", "/voyages/\(seg(e.sortieId))/engagement/\(seg(e.participantId))/signer", corps: corps, cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum EngagementVoyageEcran {
    /// Les familles ; le serveur ne renvoie que les enfants dont la personne est titulaire.
    public static let declaration = DeclarationModule(.engagementVoyage) { $0.profil == .famille }

    public static let accepte = "Autorisation donnée."
    public static let refuse = "Participation refusée."
    public static let aucun = "Aucune autorisation de voyage à donner."
    public static let mentionWeb = "Les paiements et les pièces du voyage se règlent sur le web."

    public static func libelleDecision(_ d: String?) -> String {
        switch d {
        case "accepte": return "Autorisation donnée"
        case "refuse": return "Participation refusée"
        default: return "En attente de votre réponse"
        }
    }

    /// « 12/10/2026 », jour de Paris de l'instant UTC envoyé par le serveur ; un format inattendu est rendu tel quel.
    public static func dateFr(_ iso: String) -> String {
        guard let d = ColleCpge.instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy"
        return f.string(from: d)
    }

    public static func periode(_ e: EngagementVoyage) -> String {
        let d = dateFr(e.debut), f = dateFr(e.fin)
        return d == f ? "le \(d)" : "du \(d) au \(f)"
    }

    public static func titre(_ e: EngagementVoyage) -> String { "\(e.titre) · \(e.enfantPrenom)" }

    /// À signer d'abord, puis par date de début ; ordre stable.
    public static func trier(_ l: [EngagementVoyage]) -> [EngagementVoyage] {
        l.sorted { a, b in
            if a.signable != b.signable { return a.signable }
            if a.debut != b.debut { return a.debut < b.debut }
            if a.enfantPrenom != b.enfantPrenom { return a.enfantPrenom < b.enfantPrenom }
            return a.participantId < b.participantId
        }
    }

    public static func phrase(_ decision: String) -> String { decision == "accepte" ? accepte : refuse }

    public static func famille(_ e: EngagementVoyage) -> String { "engagement-voyage:\(e.sortieId):\(e.participantId):" }

    public static func intention(_ e: EngagementVoyage, _ decision: String) -> String { famille(e) + decision }
}
