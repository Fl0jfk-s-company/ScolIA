import Foundation

// MARK: Personnel : « Appeler la famille » depuis la fiche élève (socle 4, lot A11). Miroir de `AppelFamille.kt`.
// Le serveur calcule l'ordre, les interdictions et les droits ; rien n'est chargé sans demande ni gardé sur le téléphone.

public struct ContactOrdonne: Decodable, Equatable, Sendable {
    public let rang: Int
    public let groupe: String
    public let personneId: String
    public let nom: String
    public let relation: String
    public let telephone: String?
    /// `telephone_2` : `convertFromSnakeCase` rend `telephone2`.
    public let telephone2: String?
    public let langue: String?
    public let mentions: [String]
    public let plages: [String]
}

public struct ContactEcarte: Decodable, Equatable, Sendable {
    public let nom: String
    public let raison: String
}

public struct Joignables: Decodable, Equatable, Sendable {
    public let motif: String
    public let date: String
    public let eleveMajeur: Bool
    public let foyerDuJourConnu: Bool
    public let contacts: [ContactOrdonne]
    public let aNePasAppeler: [ContactEcarte]
    public let responsablesFermes: Bool
    public let contactsUrgenceFermes: Bool
}

public enum AppelFamille {
    public static let urgence = "urgence"
    public static let absence = "absence"

    public static func libelleGroupe(_ g: String) -> String {
        switch g {
        case "foyer_du_jour": return "Foyer du jour"
        case "titulaire": return "Titulaire de l'autorité parentale"
        case "contact_urgence": return "Contact d'urgence"
        default: return "Autre responsable"
        }
    }

    public static func detail(_ c: ContactOrdonne) -> String {
        [c.relation.isEmpty ? nil : c.relation, libelleGroupe(c.groupe), c.langue.map { "langue : \($0)" }]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static func numeros(_ c: ContactOrdonne) -> [String] {
        var vus: [String] = []
        for n in [c.telephone, c.telephone2].compactMap({ $0?.trimmingCharacters(in: .whitespaces) }) where !n.isEmpty && !vus.contains(n) {
            vus.append(n)
        }
        return vus
    }

    /// Avertissements à afficher avant la liste, dans l'ordre du web.
    public static func avertissements(_ j: Joignables) -> [String] {
        [
            j.eleveMajeur ? "Élève majeur : vérifiez ce qu'il autorise avant d'informer ses parents, hors urgence." : nil,
            j.foyerDuJourConnu ? nil : "Résidence de l'élève non renseignée : l'ordre ne tient pas compte du foyer du jour.",
            j.responsablesFermes ? "Les responsables ne sont pas ouverts à votre profil." : nil,
            j.contactsUrgenceFermes ? "Les contacts d'urgence ne sont pas ouverts à votre profil." : nil,
        ].compactMap { $0 }
    }

    public static let messagePersonne = "Personne à appeler d'après le dossier : prévenez le secrétariat ou la direction."
}

public extension ApiClient {
    func joignables(_ eleveId: String, motif: String) async throws -> Joignables {
        try await get("/dossier/eleves/\(seg(eleveId))/joignables?motif=\(q(motif))")
    }
}
