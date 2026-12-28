import Foundation

// L'assistant par domaine (`/ia/metiers`), miroir d'`AssistantMetiers.kt` : la liste vient du serveur (droits, ouverture par
// l'établissement). Une fonction demande au plus un choix (élève, boîte) et un texte. Rien n'est gardé sur l'appareil.

public struct MetierIa: Decodable, Equatable, Identifiable, Sendable {
    public let code: String
    public let domaine: String
    public let libelle: String
    public let description: String
    public let cible: String
    public let saisie: String?
    public let avecModele: Bool
    public var id: String { code }
    public init(code: String, domaine: String, libelle: String = "", description: String = "", cible: String = "aucune", saisie: String? = nil, avecModele: Bool = false) {
        self.code = code; self.domaine = domaine; self.libelle = libelle; self.description = description
        self.cible = cible; self.saisie = saisie; self.avecModele = avecModele
    }
}

public struct ChoixMetierIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

public struct DemandeMetierIaBody: Encodable, Hashable, Sendable {
    public let cible: String?
    public let texte: String
    public init(cible: String? = nil, texte: String = "") { self.cible = cible; self.texte = texte }
}

public enum AssistantMetiers {
    /// Les fonctions regroupées par domaine, dans l'ordre reçu.
    public static func parDomaine(_ l: [MetierIa]) -> [(domaine: String, fonctions: [MetierIa])] {
        var groupes: [(domaine: String, fonctions: [MetierIa])] = []
        for m in l {
            if let i = groupes.firstIndex(where: { $0.domaine == m.domaine }) {
                groupes[i].fonctions.append(m)
            } else {
                groupes.append((m.domaine, [m]))
            }
        }
        return groupes
    }

    /// La recherche d'élève demande au moins deux caractères ; une boîte se liste d'emblée.
    public static func chercheChoix(_ m: MetierIa, recherche: String) -> Bool {
        switch m.cible {
        case "boite": return true
        case "eleve": return recherche.trimmingCharacters(in: .whitespaces).count >= 2
        default: return false
        }
    }

    /// La demande prête à partir, ou `nil` si le choix ou le texte manque (ou dépasse la limite).
    public static func demande(_ m: MetierIa, cible: String?, texte: String) -> DemandeMetierIaBody? {
        if m.cible != "aucune" && cible == nil { return nil }
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        if m.saisie != nil && t.isEmpty { return nil }
        if t.count > AssistantIa.texteMax { return nil }
        return DemandeMetierIaBody(cible: m.cible == "aucune" ? nil : cible, texte: m.saisie == nil ? "" : t)
    }
}

public extension ApiClient {
    func metiersIa() async throws -> [MetierIa] { try await get("/ia/metiers") }

    func choixMetierIa(_ code: String, recherche: String) async throws -> [ChoixMetierIa] {
        try await get("/ia/metiers/\(seg(code))/choix?q=\(seg(recherche))")
    }

    func lancerMetierIa(_ code: String, _ demande: DemandeMetierIaBody, cle: String? = nil) async throws -> ReponseTacheIa {
        try decoder(try await envoyer("POST", "/ia/metiers/\(seg(code))", corps: try Self.encodeur.encode(demande), cle: cle))
    }
}
