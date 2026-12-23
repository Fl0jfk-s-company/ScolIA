import Foundation

// Mes missions et mes pouvoirs de signature (personnels, socle 6, lots P4 et P6), miroir de `MesMissions.kt`. Lecture seule,
// sur soi-même uniquement : le serveur ne rend que ce qui concerne l'agent connecté. Nommer une mission, déléguer, organiser un
// intérim et révoquer restent sur le web (D-003). Rien n'est gardé hors ligne.

public struct PerimetreMission: Decodable, Equatable, Sendable {
    public let nature: String
    public let disciplineCode: String?

    public init(nature: String, disciplineCode: String? = nil) {
        self.nature = nature
        self.disciplineCode = disciplineCode
    }
}

public struct MissionMoi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let typeCode: String
    public let typeLibelle: String
    public let du: String
    public let au: String?
    public let origine: String
    public let perimetres: [PerimetreMission]
    public let annulee: Bool
    /// Active au jour de l'établissement.
    public let active: Bool
    public let droitsAppliques: Bool

    public init(id: String, typeCode: String = "", typeLibelle: String, du: String, au: String? = nil, origine: String = "", perimetres: [PerimetreMission] = [], annulee: Bool = false, active: Bool = false, droitsAppliques: Bool = false) {
        self.id = id
        self.typeCode = typeCode
        self.typeLibelle = typeLibelle
        self.du = du
        self.au = au
        self.origine = origine
        self.perimetres = perimetres
        self.annulee = annulee
        self.active = active
        self.droitsAppliques = droitsAppliques
    }
}

public struct PouvoirSignature: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// Natures de documents ; `*` = toutes (intérim de direction).
    public let documents: [String]
    public let du: String
    public let au: String?
    /// `habilitation`, `delegation`, `interim`.
    public let origine: String
    public let formule: String?
    public let revoquee: Bool
    public let active: Bool

    public init(id: String, documents: [String] = [], du: String, au: String? = nil, origine: String = "", formule: String? = nil, revoquee: Bool = false, active: Bool = false) {
        self.id = id
        self.documents = documents
        self.du = du
        self.au = au
        self.origine = origine
        self.formule = formule
        self.revoquee = revoquee
        self.active = active
    }
}

public extension Module {
    static let mesMissions = Module(id: "mesMissions", titre: "Missions et signatures", ordre: 332, symbole: "person.badge.key")
}

public extension ApiClient {
    func mesMissions() async throws -> [MissionMoi] { try await get("/personnels/moi/missions") }

    func mesPouvoirsSignature() async throws -> [PouvoirSignature] { try await get("/personnels/moi/signature") }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum MesMissions {
    public static let prefixeChemins = "/personnels/moi/"

    /// Le personnel qui enseigne (professeur principal, référent…) ou qui a un droit à l'échelle de l'établissement (direction,
    /// secrétariat : pouvoirs de signature). Un compte sans aucun droit n'a que le socle.
    public static let declaration = DeclarationModule(.mesMissions) { c in
        c.profil == .personnel && (c.enseigne || c.droits.contains { $0.portee == "etablissement" })
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    /// « depuis le 01/09/2026 » ou « du 01/09/2026 au 04/07/2027 ».
    public static func periode(_ du: String, _ au: String?) -> String {
        guard let au else { return "depuis le \(jour(du))" }
        return "du \(jour(du)) au \(jour(au))"
    }

    private static func majuscule(_ s: String) -> String {
        let t = s.replacingOccurrences(of: "_", with: " ")
        return t.prefix(1).uppercased() + t.dropFirst()
    }

    public static func libellePerimetre(_ p: PerimetreMission) -> String {
        let base: String
        switch p.nature {
        case "groupe": base = "Groupe"
        case "classe": base = "Classe"
        case "eleves": base = "Élèves"
        case "agents": base = "Agents"
        case "discipline": base = "Discipline"
        case "etablissement": base = "Établissement"
        default: base = majuscule(p.nature)
        }
        if let d = p.disciplineCode, !d.isEmpty { return "\(base) (\(d))" }
        return base
    }

    public static func ligneMission(_ m: MissionMoi) -> String {
        var vus = Set<String>()
        let perim = m.perimetres.map(libellePerimetre).filter { vus.insert($0).inserted }.joined(separator: ", ")
        return [periode(m.du, m.au), perim].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func etatMission(_ m: MissionMoi) -> String {
        if m.annulee { return "Annulée" }
        return m.active ? "En cours" : "Terminée ou à venir"
    }

    /// Missions à montrer : les actives d'abord, puis les autres, chacune de la plus récente à la plus ancienne.
    public static func triMissions(_ l: [MissionMoi]) -> [MissionMoi] {
        l.filter { !$0.annulee }.sorted { $0.active != $1.active ? $0.active : $0.du > $1.du }
    }

    public static func origineSignature(_ o: String) -> String {
        switch o {
        case "habilitation": return "Habilitation"
        case "delegation": return "Délégation"
        case "interim": return "Intérim"
        default: return majuscule(o)
        }
    }

    public static func documents(_ p: PouvoirSignature) -> String {
        if p.documents.isEmpty { return "Aucun document" }
        if p.documents.contains("*") { return "Tous les documents" }
        return p.documents.map { $0.replacingOccurrences(of: "_", with: " ") }.joined(separator: ", ")
    }

    public static func etatPouvoir(_ p: PouvoirSignature) -> String {
        if p.revoquee { return "Révoqué" }
        return p.active ? "Valide aujourd'hui" : "Non valide aujourd'hui"
    }

    /// Pouvoirs à montrer : les valides d'abord, puis les autres, les plus récents en premier.
    public static func triPouvoirs(_ l: [PouvoirSignature]) -> [PouvoirSignature] {
        l.sorted {
            let a = $0.active && !$0.revoquee, b = $1.active && !$1.revoquee
            return a != b ? a : $0.du > $1.du
        }
    }
}
