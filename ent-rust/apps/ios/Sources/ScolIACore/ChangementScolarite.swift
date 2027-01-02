import Foundation

// Demander un changement de classe ou d'enseignement (socle 5, STR-100, STR-108), miroir de `ChangementScolarite.kt`.
// La famille ou l'élève majeur dépose, suit et retire ; l'avis et la décision restent au personnel, sur le web.

public struct OffreChangement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

public struct ContexteChangement: Decodable, Equatable, Sendable {
    public let suivis: [OffreChangement]
    public let offres: [OffreChangement]
}

public struct DemandeChangement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// `enseignement` ou `classe`.
    public let nature: String
    public let offreAjout: String?
    public let offreRetrait: String?
    public let motif: String
    /// `deposee`, `acceptee`, `refusee`, `retiree`.
    public let etat: String
    public let decisionMotif: String?
    public let effet: String?
}

public struct DepotChangementBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let nature: String
    public let offreAjoutId: String?
    public let offreRetraitId: String?
    public let motif: String
}

public extension Module {
    static let changementScolarite = Module(id: "changement", titre: "Changer de classe ou d'option", ordre: 79, symbole: "arrow.left.arrow.right")
}

public enum ChangementScolarite {
    public static let declaration = DeclarationModule(.changementScolarite) { c in c.profil == .eleve || c.profil == .famille }

    /// Comme sur le web : au plus deux demandes en attente à la fois.
    public static let maxEnAttente = 2

    public static func peutDeposer(_ l: [DemandeChangement]) -> Bool { l.filter { $0.etat == "deposee" }.count < maxEnAttente }

    public static func libelleObjet(_ d: DemandeChangement) -> String {
        if d.nature == "classe" { return "Changement de classe" }
        switch (d.offreRetrait, d.offreAjout) {
        case let (r?, a?): return "Arrêter \(r) et suivre \(a)"
        case let (r?, nil): return "Arrêter \(r)"
        case let (nil, a?): return "Suivre \(a)"
        default: return "Changement d'enseignement"
        }
    }

    public static func libelleEtat(_ d: DemandeChangement) -> String {
        switch d.etat {
        case "acceptee": return "Acceptée" + (d.effet.map { ", à partir du \(Cdi.jour($0))" } ?? "")
        case "refusee": return "Refusée" + (d.decisionMotif.map { " : \($0)" } ?? "")
        case "retiree": return "Retirée"
        default: return "En attente"
        }
    }

    /// Le motif est exigé ; un changement d'enseignement exige aussi d'arrêter ou de suivre quelque chose.
    public static func depot(_ eleveId: String, nature: String, ajout: String?, retrait: String?, motif: String) -> DepotChangementBody? {
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        if m.isEmpty { return nil }
        let classe = nature == "classe"
        if !classe && ajout == nil && retrait == nil { return nil }
        return DepotChangementBody(eleveId: eleveId, nature: nature, offreAjoutId: classe ? nil : ajout, offreRetraitId: classe ? nil : retrait, motif: m)
    }

    public static func intentionDepot(_ b: DepotChangementBody) -> String {
        "changement:\(b.eleveId):\(b.nature):\(b.offreAjoutId ?? ""):\(b.offreRetraitId ?? ""):\(b.motif)"
    }

    public static func intentionRetrait(_ id: String) -> String { "changement-retrait:\(id)" }
}

public extension ApiClient {
    func demandesChangement(_ eleveId: String) async throws -> [DemandeChangement] {
        try await get("/structure/demandes?eleve_id=\(q(eleveId))")
    }

    func contexteChangement(_ eleveId: String) async throws -> ContexteChangement {
        try await get("/structure/demandes/contexte?eleve_id=\(q(eleveId))")
    }

    func deposerChangement(_ b: DepotChangementBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/structure/demandes", corps: try Self.encodeur.encode(b), cle: cle)
    }

    func retirerChangement(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/structure/demandes/\(seg(id))/retrait", corps: nil, cle: cle)
    }
}
