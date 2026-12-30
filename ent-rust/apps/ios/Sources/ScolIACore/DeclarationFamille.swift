import Foundation

// Socle 11 MB8 : la famille (ou l'élève majeur) prévient d'une absence. Miroir de `DeclarationFamille.kt`.

public struct DeclarationFamilleBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let debutJour: String
    public let finJour: String
    public let motif: String
    public let commentaire: String?

    enum CodingKeys: String, CodingKey {
        case eleveId = "eleve_id", debutJour = "debut_jour", finJour = "fin_jour", motif, commentaire
    }
}

public enum DeclarationFamille {
    public static let commentaireMax = 1000

    /// `appel` est le motif système « absent à l'appel » : jamais proposé.
    public static func motifsProposes(_ l: [MotifAccueil]) -> [MotifAccueil] { l.filter { $0.code != "appel" } }

    /// `nil` tant qu'il manque un motif ou que la période est à l'envers. Une fin vide vaut le jour du début.
    public static func corps(eleveId: String, debut: String, fin: String, motif: String, commentaire: String) -> DeclarationFamilleBody? {
        let d = debut.trimmingCharacters(in: .whitespaces)
        let f = fin.trimmingCharacters(in: .whitespaces).isEmpty ? d : fin.trimmingCharacters(in: .whitespaces)
        if d.isEmpty || motif.isEmpty || f < d { return nil }
        let c = String(commentaire.trimmingCharacters(in: .whitespacesAndNewlines).prefix(commentaireMax))
        return DeclarationFamilleBody(eleveId: eleveId, debutJour: d, finJour: f, motif: motif, commentaire: c.isEmpty ? nil : c)
    }

    public static func intention(_ b: DeclarationFamilleBody) -> String { "declarer:\(b.eleveId):\(b.debutJour):\(b.finJour):\(b.motif)" }
}
