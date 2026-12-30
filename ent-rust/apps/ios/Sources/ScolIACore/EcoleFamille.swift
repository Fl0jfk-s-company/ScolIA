import Foundation

// MARK: Appel du premier degré vu par la famille (socle 50, E50-1)
// Miroir de `EcoleFamille.kt` : `GET /ecoles/famille/appels/{eleve}` et `POST /vs/declarations/famille`. Rien en cache.

public struct AppelEcoleMobile: Codable, Equatable, Sendable {
    public let jour: String
    public let demiJournee: String
    public let statut: String
    public let heureArrivee: String?
}

public struct DeclarationFamilleBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let debutJour: String
    public let debutHeure: String?
    public let finJour: String
    public let finHeure: String?
    public let motif: String
}

public enum EcoleFamille {
    /// `matin`, `apres_midi` ou `journee`.
    public static let moments: [(code: String, libelle: String)] = [
        ("journee", "Toute la journée"), ("matin", "Le matin"), ("apres_midi", "L'après-midi"),
    ]

    public static func libelle(_ a: AppelEcoleMobile) -> String {
        let p = a.jour.split(separator: "-")
        let date = p.count == 3 ? "\(p[2])/\(p[1])" : a.jour
        return "\(date) \(a.demiJournee == "matin" ? "matin" : "après-midi")"
    }

    public static func presence(_ a: AppelEcoleMobile) -> String {
        switch a.statut {
        case "absent": return "Absent"
        case "retard": return a.heureArrivee.map { "Retard, arrivé à \($0.prefix(5))" } ?? "Retard"
        default: return "Présent"
        }
    }

    public static func corps(eleveId: String, jour: String, moment: String, motif: String) -> DeclarationFamilleBody? {
        let j = jour.trimmingCharacters(in: .whitespacesAndNewlines)
        guard j.range(of: #"^\d{4}-\d{2}-\d{2}$"#, options: .regularExpression) != nil, !motif.isEmpty else { return nil }
        var debut: String?
        var fin: String?
        if moment == "matin" { debut = "08:30:00"; fin = "12:00:00" }
        if moment == "apres_midi" { debut = "13:30:00"; fin = "17:00:00" }
        return DeclarationFamilleBody(eleveId: eleveId, debutJour: j, debutHeure: debut, finJour: j, finHeure: fin, motif: motif)
    }

    public static func intention(_ b: DeclarationFamilleBody) -> String {
        "absence-famille:\(b.eleveId):\(b.debutJour):\(b.debutHeure ?? ""):\(b.motif)"
    }
}

public extension ApiClient {
    func appelsFamilleEcole(_ eleveId: String, du: String, au: String) async throws -> [AppelEcoleMobile] {
        try await get("/ecoles/famille/appels/\(seg(eleveId))?du=\(du)&au=\(au)")
    }

    func declarerAbsenceFamille(_ corps: DeclarationFamilleBody, cle: String? = nil) async throws -> DeclarationEnregistree {
        try decoder(try await envoyer("POST", "/vs/declarations/famille", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
