import Foundation

// Plan de classe (N5), miroir de `PlanClasse.kt`. Le professeur lit le plan en classe et échange des places ; la taille
// de la grille se règle sur le web. Le serveur juge le droit et la version.

public struct CoursPlan: Decodable, Equatable, Identifiable, Hashable, Sendable {
    public let coursId: String
    public let libelle: String
    public let cible: String
    public var id: String { coursId }
}

public struct PlacePlan: Codable, Equatable, Hashable, Sendable {
    public let rang: Int
    public let colonne: Int
    public let eleveId: String
}

public struct ElevePlan: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
}

public struct PlanClasse: Decodable, Equatable, Sendable {
    public let coursId: String
    public let libelle: String
    public let cible: String
    public let rangees: Int
    public let colonnes: Int
    public let version: Int
    public var places: [PlacePlan]
    public let eleves: [ElevePlan]
    public let modifiable: Bool
}

public struct PlanClasseBody: Encodable, Sendable {
    public let rangees: Int
    public let colonnes: Int
    public let version: Int
    public let places: [PlacePlan]
}

public extension Module {
    static let planClasse = Module(id: "planClasse", titre: "Plan de classe", ordre: 75, symbole: "square.grid.3x3")
}

/// Logique d'écran pure (testée hors iOS).
public enum PlanClasseRegles {
    public static let declaration = DeclarationModule(.planClasse) { c in c.profil == .personnel && c.enseigne && c.a("cahier.ecrire") }

    public static func occupant(_ p: PlanClasse, _ rang: Int, _ colonne: Int) -> String? {
        p.places.first { $0.rang == rang && $0.colonne == colonne }?.eleveId
    }

    public static func nom(_ p: PlanClasse, _ eleveId: String) -> String {
        p.eleves.first { $0.id == eleveId }.map { "\($0.prenom) \($0.nom)".trimmingCharacters(in: .whitespaces) } ?? ""
    }

    public static func sansPlace(_ p: PlanClasse) -> [ElevePlan] {
        let pris = Set(p.places.map(\.eleveId))
        return p.eleves.filter { !pris.contains($0.id) }
    }

    /// Installe l'élève à cette place : l'occupant prend la place quittée, ou redevient à placer.
    public static func deplacer(_ p: PlanClasse, _ eleveId: String, _ rang: Int, _ colonne: Int) -> PlanClasse {
        let origine = p.places.first { $0.eleveId == eleveId }
        let pris = occupant(p, rang, colonne)
        var places = p.places.filter { $0.eleveId != eleveId && !($0.rang == rang && $0.colonne == colonne) }
        if let autre = pris, autre != eleveId, let o = origine {
            places.append(PlacePlan(rang: o.rang, colonne: o.colonne, eleveId: autre))
        }
        places.append(PlacePlan(rang: rang, colonne: colonne, eleveId: eleveId))
        var resultat = p
        resultat.places = places.sorted { ($0.rang, $0.colonne) < ($1.rang, $1.colonne) }
        return resultat
    }

    public static func corps(_ p: PlanClasse) -> PlanClasseBody {
        PlanClasseBody(rangees: p.rangees, colonnes: p.colonnes, version: p.version, places: p.places)
    }

    public static func intention(_ p: PlanClasse) -> String {
        let places = p.places.map { "\($0.rang).\($0.colonne).\($0.eleveId)" }.joined(separator: ",")
        return "plan-classe:\(p.coursId):\(p.version):\(places)"
    }
}

public extension ApiClient {
    func coursDuPlan() async throws -> [CoursPlan] { try await get("/cahier/c2/cours") }

    func planClasse(_ coursId: String) async throws -> PlanClasse {
        try await get("/cahier/plan-classe/cours/\(seg(coursId))")
    }

    func enregistrerPlanClasse(_ coursId: String, _ corps: PlanClasseBody, cle: String? = nil) async throws -> PlanClasse {
        try decoder(try await envoyer("PUT", "/cahier/plan-classe/cours/\(seg(coursId))",
                                      corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
