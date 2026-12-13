import Foundation

// Compétences de l'enfant, côté famille (socle 22 : positionnements C2), miroir de `CompetencesFamille.kt`.
// Source : `ent-db/src/competences_c2.rs` (`PositionnementVue`), `GET /competences/eleves/{id}/positionnements`.
// **Lecture seule**. Le serveur ne rend à la famille que ce qui est publié, annulé exclu, avec le libellé famille, et
// seulement si le lien porte le droit de voir les notes. Rien en cache hors ligne.

public struct PositionnementCompetence: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let elementLibelle: String
    public let composante: String?
    /// Date ISO `2026-11-20`.
    public let date: String
    public let statut: String
    public let niveauCode: String?
    public let niveauLibelle: String?
    public let annuleLe: String?
    public init(id: String, eleveId: String, elementLibelle: String, composante: String? = nil, date: String, statut: String, niveauCode: String? = nil, niveauLibelle: String? = nil, annuleLe: String? = nil) {
        self.id = id; self.eleveId = eleveId; self.elementLibelle = elementLibelle; self.composante = composante; self.date = date
        self.statut = statut; self.niveauCode = niveauCode; self.niveauLibelle = niveauLibelle; self.annuleLe = annuleLe
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum CompetencesFamille {
    public static let prefixeChemins = "/competences/"

    public static let mention = "Seuls les positionnements publiés par l'établissement s'affichent."

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "non_evalue": return "Non évalué"
        case "absent": return "Absent"
        case "dispense": return "Dispensé"
        case "non_evaluable": return "Non évaluable"
        default: return s
        }
    }

    /// Niveau atteint, sinon situation (absent, dispensé…).
    public static func resultat(_ p: PositionnementCompetence) -> String {
        if let l = p.niveauLibelle, !l.trimmingCharacters(in: .whitespaces).isEmpty { return l }
        if let c = p.niveauCode, !c.trimmingCharacters(in: .whitespaces).isEmpty { return c }
        return libelleStatut(p.statut)
    }

    /// Du plus récent au plus ancien, annulés exclus (le serveur les exclut déjà).
    public static func ordonner(_ l: [PositionnementCompetence]) -> [PositionnementCompetence] {
        l.enumerated().filter { $0.element.annuleLe == nil }.sorted { a, b in
            if a.element.date != b.element.date { return a.element.date > b.element.date }
            return a.offset < b.offset
        }.map(\.element)
    }

    public static func detail(_ p: PositionnementCompetence) -> String {
        let d = p.date.prefix(10).split(separator: "-")
        let date = d.count == 3 ? "\(d[2])/\(d[1])/\(d[0])" : p.date
        var parts: [String] = []
        if let c = p.composante?.trimmingCharacters(in: .whitespaces), !c.isEmpty { parts.append(c) }
        parts.append(date)
        return parts.joined(separator: " · ")
    }
}

public extension ApiClient {
    /// `GET /competences/eleves/{id}/positionnements`.
    func positionnementsEleve(_ eleveId: String) async throws -> [PositionnementCompetence] {
        try await get("/competences/eleves/\(seg(eleveId))/positionnements")
    }
}

extension Module {
    /// Compétences de l'enfant (socle 22) : positionnements publiés ; lecture, pour la famille.
    public static let competences = Module(id: "competences", titre: "Compétences", ordre: 203, symbole: "checkmark.seal")
}

extension DeclarationModule {
    public static let competences = DeclarationModule(.competences) { $0.profil == .famille }
}
