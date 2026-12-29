import Foundation

// « Fiche d'urgence » (socle 34, SAN-307). Miroir de `FicheUrgenceEleve.kt`. Chaque ouverture exige un motif, est journalisée et
// signalée à l'infirmerie. Donnée de santé : jamais gardée sur le téléphone ni en mémoire après fermeture.

public extension Module {
    static let ficheUrgence = Module(id: "fiche_urgence", titre: "Fiche d'urgence", ordre: 239, symbole: "cross.circle")
}

public struct PersonneAPrevenir: Decodable, Equatable, Sendable {
    public let nom: String
    public let relation: String
    public let telephone: String?
    public let telephone2: String?
    public let peutRecuperer: Bool
}

public struct ConsigneSante: Decodable, Equatable, Sendable {
    public let libelle: String
}

public struct FicheUrgenceVue: Decodable, Equatable, Sendable {
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let dateNaissance: String?
    public let responsables: [PersonneAPrevenir]
    public let contacts: [PersonneAPrevenir]
    public let contraintes: [ConsigneSante]
    public let trousseUrgence: Bool
    public let trousseLieu: String
    public let consigneGenerale: String
    public let protocoleUrgence: String?
    public let medecinNom: String?
    public let urgenceTel: String?
}

private struct MotifUrgence: Encodable {
    let motif: String
}

public extension ApiClient {
    func ouvrirFicheUrgence(_ eleveId: String, motif: String) async throws -> FicheUrgenceVue {
        try decoder(try await envoyer("POST", "/sante/eleves/\(seg(eleveId))/urgence", corps: try Self.encodeur.encode(MotifUrgence(motif: motif))))
    }
}

public enum FicheUrgenceEleve {
    public static let declaration = DeclarationModule(.ficheUrgence) { c in c.profil == .personnel && c.a("sante.urgence.ouvrir") }

    public static let motifs: [(String, String)] = [
        ("malaise", "Malaise"),
        ("blessure", "Blessure"),
        ("crise", "Crise"),
        ("evacuation", "Évacuation"),
        ("recherche_famille", "Joindre la famille"),
        ("autre_urgence", "Autre urgence"),
    ]

    public static let avertissement = "Cet accès est enregistré avec son motif et l'infirmerie en est informée. Ouvrez la fiche seulement en cas d'urgence."
    public static let messageCoupure = "Pas de réseau : appelez le 15, puis l'accueil de l'établissement."

    /// Lien d'un responsable (code du serveur) en clair ; un contact est saisi en texte libre et reste tel quel.
    public static func libelleRelation(_ relation: String) -> String {
        switch relation {
        case "mere": return "Mère"
        case "pere": return "Père"
        case "tuteur": return "Tuteur"
        case "autre": return "Autre responsable"
        default: return relation
        }
    }

    /// Le refus est écrit en toutes lettres : on ne remet pas un élève à quelqu'un sur un oubli de lecture.
    public static func detailPersonne(_ p: PersonneAPrevenir) -> String {
        "\(p.nom) · \(libelleRelation(p.relation)) · \(p.peutRecuperer ? "peut venir le chercher" : "ne peut pas venir le chercher")"
    }

    /// Numéro composable : chiffres et « + » seulement ; `nil` s'il n'en reste pas assez.
    public static func composable(_ telephone: String) -> String? {
        let n = telephone.filter { $0.isNumber || $0 == "+" }
        return n.count >= 3 ? n : nil
    }
}
