import Foundation

// L'équipe de mon enfant (personnels, socle 6, lots P5 et P12 ; PRS-70), miroir d'`EquipeEnfant.kt`. Le serveur ne rend à une
// famille que l'équipe de SON enfant, à un élève que la sienne ; jamais de coordonnées. Rien n'est gardé hors ligne.

public struct RaisonEquipe: Codable, Equatable, Sendable {
    public let code: String
    public let libelle: String?
    public init(code: String, libelle: String? = nil) { self.code = code; self.libelle = libelle }
}

public struct MembreEquipe: Codable, Equatable, Identifiable, Sendable {
    public let agentId: String
    public let nom: String?
    public let raisons: [RaisonEquipe]
    public var id: String { agentId }
    public init(agentId: String, nom: String? = nil, raisons: [RaisonEquipe] = []) { self.agentId = agentId; self.nom = nom; self.raisons = raisons }
}

public struct EquipeCalculee: Codable, Equatable, Sendable {
    public let jour: String
    public let membres: [MembreEquipe]
}

public extension Module {
    static let equipeEnfant = Module(id: "equipeEnfant", titre: "Les enseignants", ordre: 211, symbole: "person.3")
}

public enum EquipeEnfant {
    public static let declaration = DeclarationModule(.equipeEnfant) { c in c.profil == .famille || c.profil == .eleve }

    public static let vide = "L'équipe n'est pas encore connue. Elle apparaîtra dès que les cours seront attribués."

    private static func net(_ s: String?) -> String? {
        guard let s, !s.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        return s
    }

    public static func nom(_ m: MembreEquipe) -> String { net(m.nom) ?? "Membre de l'équipe" }

    /// « Potions, professeur principal » ; un remplaçant est dit.
    public static func roles(_ m: MembreEquipe) -> String {
        var vus: [String] = []
        for r in m.raisons {
            let libelle = net(r.libelle)
            let t: String
            switch r.code {
            case "suppleant": t = libelle.map { "\($0) (remplacement)" } ?? "Remplacement"
            case "responsable_groupe": t = libelle.map { "Groupe \($0)" } ?? "Responsable de groupe"
            case "mission": t = libelle ?? "Mission"
            default: t = libelle ?? "Enseignant"
            }
            if !vus.contains(t) { vus.append(t) }
        }
        return vus.joined(separator: ", ")
    }

    /// Les missions (professeur principal, référent…) d'abord : ce sont les personnes à qui s'adresser.
    public static func trier(_ l: [MembreEquipe]) -> [MembreEquipe] {
        func mission(_ m: MembreEquipe) -> Bool { m.raisons.contains { $0.code == "mission" } }
        return l.sorted { a, b in
            if mission(a) != mission(b) { return mission(a) }
            return nom(a).lowercased() < nom(b).lowercased()
        }
    }
}

public extension ApiClient {
    func equipeDeLEleve(_ eleveId: String) async throws -> EquipeCalculee {
        try await get("/personnels/equipes/calculee?nature=eleve&cible_id=\(q(eleveId))")
    }
}
