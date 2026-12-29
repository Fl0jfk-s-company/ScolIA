import Foundation

// Offres de stage, candidatures et avenants (socle 39, lot ST1), élève et responsables, miroir de `OffresStage.kt`.
// Le dépôt d'une offre et la validation restent sur le web (D-003).

public struct OffreStage: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let intitule: String
    public let organisme: String
    public let commune: String?
    public let description: String?
    public let conditions: String?
    public let du: String?
    public let au: String?
    public let etat: String
    public let placesRestantes: Int
}

public struct CandidatureStage: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let intitule: String
    public let organisme: String
    public let eleve: String
    public let etat: String
}

public struct AvenantStage: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let stageId: String
    public let motif: String
    public let reponse: String?
    public let etat: String
}

public struct EleveSuivi: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let eleve: String

    public var id: String { eleveId }
}

public enum OffresStage {
    public static func ouvertes(_ l: [OffreStage]) -> [OffreStage] { l.filter { $0.etat == "publiee" && $0.placesRestantes > 0 } }

    public static func detail(_ o: OffreStage) -> String {
        var p = [o.organisme]
        if let c = o.commune { p.append(c) }
        if let d = o.du, let a = o.au { p.append("du \(MesMissions.jour(d)) au \(MesMissions.jour(a))") }
        p.append("\(o.placesRestantes) place(s)")
        return p.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func etatCandidature(_ etat: String) -> String {
        switch etat {
        case "envoyee": return "Envoyée"
        case "vue": return "Vue"
        case "entretien": return "Entretien"
        case "acceptee": return "Acceptée"
        case "refusee": return "Refusée"
        default: return "Retirée"
        }
    }

    public static func retirable(_ etat: String) -> Bool { ["envoyee", "vue", "entretien"].contains(etat) }

    public static func etatAvenant(_ etat: String) -> String {
        switch etat {
        case "demande": return "Demandé"
        case "a_signer": return "À signer sur papier"
        case "applique": return "Appliqué"
        case "refuse": return "Refusé"
        default: return "Annulé"
        }
    }
}

public extension ApiClient {
    func offresStage() async throws -> [OffreStage] { try await get("/stages/offres") }

    func candidaturesStage() async throws -> [CandidatureStage] { try await get("/stages/candidatures") }

    func elevesSuivisStage() async throws -> [EleveSuivi] { try await get("/stages/recherche/mes-eleves") }

    /// Les avenants d'un stage : sans le stage, la route est réservée à l'équipe.
    func avenantsStage(_ stageId: String) async throws -> [AvenantStage] { try await get("/stages/avenants?stage=\(seg(stageId))") }

    func candidaterOffreStage(_ offreId: String, eleveId: String, message: String, cle: String? = nil) async throws {
        var corps = ["eleve_id": eleveId]
        let m = message.trimmingCharacters(in: .whitespacesAndNewlines)
        if !m.isEmpty { corps["message"] = m }
        let _: String = try await post("/stages/offres/\(seg(offreId))/candidatures", corps, cle: cle)
    }

    func retirerCandidatureStage(_ id: String) async throws {
        let corps = try JSONEncoder().encode(["etat": "retiree"])
        _ = try await envoyer("POST", "/stages/candidatures/\(seg(id))", corps: corps)
    }

    func demanderAvenantStage(_ stageId: String, motif: String, cle: String? = nil) async throws {
        let _: String = try await post("/stages/dossiers/\(seg(stageId))/avenants", ["motif": motif], cle: cle)
    }
}
