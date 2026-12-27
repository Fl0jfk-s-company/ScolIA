import Foundation

// Mes invitations à des événements (lot AN10), miroir de `MesInvitations.kt` : lire et répondre pour soi.
// Le serveur décide qui est invité, des places et de la clôture. Aucun cache hors ligne.

public struct InvitationRecue: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let evenementId: String
    public let titre: String
    public let debut: String
    public let lieu: String?
    public let message: String?
    /// `invite`, `vient`, `ne_vient_pas` ou `attente`.
    public let etat: String
    public let accompagnants: Int
    public let accompagnantsMax: Int
    public let repondreAvant: String?
    public let close: Bool
}

public struct ReponseEvenement: Encodable, Equatable, Sendable {
    public let vient: Bool
    public let accompagnants: Int
}

public extension Module {
    static let mesInvitations = Module(id: "mesInvitations", titre: "Mes invitations", ordre: 139, symbole: "envelope.badge")
}

public enum MesInvitations {
    public static let declaration = DeclarationModule(.mesInvitations) { _ in true }
    public static let cheminListe = "/invitations/miennes"

    public static func chemin(_ id: String) -> String { "/invitations/\(id)/reponse" }

    public static func etat(_ e: String) -> String {
        switch e {
        case "invite": return "À répondre"
        case "vient": return "Vous venez"
        case "ne_vient_pas": return "Vous ne venez pas"
        case "attente": return "En liste d'attente"
        default: return "Autre"
        }
    }

    /// Heure de Paris ; le texte reçu s'il n'est pas un instant.
    public static func moment(_ iso: String) -> String {
        let lecteur = ISO8601DateFormatter()
        var d = lecteur.date(from: iso)
        if d == nil {
            lecteur.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
            d = lecteur.date(from: iso)
        }
        guard let instant = d else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: instant)
    }

    /// À répondre d'abord, puis par date de l'événement ; ordre stable.
    public static func ordonner(_ l: [InvitationRecue]) -> [InvitationRecue] {
        l.sorted { a, b in
            let ra = a.close || a.etat != "invite", rb = b.close || b.etat != "invite"
            if ra != rb { return !ra }
            if a.debut != b.debut { return a.debut < b.debut }
            return a.id < b.id
        }
    }

    /// Nombre d'accompagnants envoyé : borné par le maximum, nul pour un refus.
    public static func reponse(_ i: InvitationRecue, vient: Bool, accompagnants: Int) -> ReponseEvenement {
        ReponseEvenement(vient: vient, accompagnants: vient ? min(max(accompagnants, 0), max(i.accompagnantsMax, 0)) : 0)
    }

    public static func confirmation(_ r: ReponseEvenement) -> String {
        if !r.vient { return "Répondre que vous ne venez pas ?" }
        if r.accompagnants == 0 { return "Répondre que vous venez, sans accompagnant ?" }
        return "Répondre que vous venez avec \(r.accompagnants) accompagnant(s) ?"
    }

    public static func famille(_ id: String) -> String { "mes-invitation:\(id):" }
    public static func intention(_ id: String, _ r: ReponseEvenement) -> String { "\(famille(id))\(r.vient):\(r.accompagnants)" }
}

public extension ApiClient {
    func mesInvitations() async throws -> [InvitationRecue] { try await get(MesInvitations.cheminListe) }

    func repondreInvitation(_ id: String, _ r: ReponseEvenement, cle: String? = nil) async throws -> InvitationRecue {
        try decoder(try await envoyer("POST", MesInvitations.chemin(seg(id)), corps: try Self.encodeur.encode(r), cle: cle))
    }
}
