import Foundation

// MARK: Stages (socle 39, ST1) : périodes de stage de l'établissement, en lecture
// Miroir de `PeriodesStage.kt` (`GET /stages/periodes`). Création des périodes, carnet d'organismes, assurance : web. Lecture directe.

public struct PublicPeriodeStage: Codable, Equatable, Sendable {
    public let classeId: String?
    public let groupeId: String?
    public let eleveId: String?

    public init(classeId: String? = nil, groupeId: String? = nil, eleveId: String? = nil) {
        self.classeId = classeId; self.groupeId = groupeId; self.eleveId = eleveId
    }
}

public struct PeriodeStage: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let dispositifCode: String
    public let libelle: String
    public let du: String
    public let au: String
    /// `collective` ou `individuelle`.
    public let type: String
    public let motif: String?
    /// `brouillon`, `publiee` ou `fermee`.
    public let etat: String
    public let publics: [PublicPeriodeStage]

    public init(id: String, dispositifCode: String = "", libelle: String, du: String, au: String, type: String = "collective", motif: String? = nil, etat: String, publics: [PublicPeriodeStage] = []) {
        self.id = id; self.dispositifCode = dispositifCode; self.libelle = libelle; self.du = du; self.au = au
        self.type = type; self.motif = motif; self.etat = etat; self.publics = publics
    }
}

public extension Module {
    static let stages = Module(id: "stages", titre: "Stages", ordre: 167, symbole: "briefcase")
}

public enum PeriodesStage {
    public static let declaration = DeclarationModule(.stages, priorite: 14) { c in
        // Le serveur exige la portée établissement : un professeur (« mes_classes ») recevrait un 403.
        c.profil == .personnel && c.aEtablissement("stages.lire")
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "brouillon": return "En préparation"
        case "publiee": return "Publiée"
        case "fermee": return "Fermée"
        default: return e
        }
    }

    public static func titre(_ p: PeriodeStage) -> String { p.libelle }

    public static func detail(_ p: PeriodeStage) -> String {
        var s = "Du \(Demandes.date(p.du)) au \(Demandes.date(p.au)) · " + (p.type == "individuelle" ? "individuelle" : "collective") + " · " + libelleEtat(p.etat)
        if !p.publics.isEmpty { s += " · " + resumePublics(p.publics) }
        return s
    }

    public static func resumePublics(_ l: [PublicPeriodeStage]) -> String {
        let c = l.filter { $0.classeId != nil }.count
        let g = l.filter { $0.groupeId != nil }.count
        let e = l.filter { $0.eleveId != nil }.count
        var p: [String] = []
        if c > 0 { p.append("\(c) classe(s)") }
        if g > 0 { p.append("\(g) groupe(s)") }
        if e > 0 { p.append("\(e) élève(s)") }
        return p.joined(separator: ", ")
    }

    private static func rang(_ e: String) -> Int { e == "publiee" ? 0 : (e == "brouillon" ? 1 : 2) }

    /// Les périodes publiées d'abord (par date de début), les brouillons puis les fermées ensuite.
    public static func ordonner(_ l: [PeriodeStage]) -> [PeriodeStage] {
        l.sorted { a, b in rang(a.etat) != rang(b.etat) ? rang(a.etat) < rang(b.etat) : a.du < b.du }
    }

    public static let aucune = "Aucune période de stage."
}

public extension ApiClient {
    func periodesStage() async throws -> [PeriodeStage] { try await get("/stages/periodes") }
}
