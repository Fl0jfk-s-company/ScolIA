import Foundation

// « Objets confisqués » (socle 13, D2). Miroir de `Confiscations.kt`. Chacun voit les siens ; la vie scolaire voit tout
// et peut rendre sans avoir le droit de confisquer.

public extension Module {
    static let confiscations = Module(id: "confiscations", titre: "Objets confisqués", ordre: 237, symbole: "archivebox")
}

/// Corps de `POST /discipline/confiscations`.
public struct SaisieConfiscation: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let objet: String
    public let description: String?
    public let remisePrevue: String
    public init(eleveId: String, objet: String, description: String? = nil, remisePrevue: String) {
        self.eleveId = eleveId; self.objet = objet; self.description = description; self.remisePrevue = remisePrevue
    }
    enum CodingKeys: String, CodingKey { case eleveId = "eleve_id", objet, description, remisePrevue = "remise_prevue" }
}

public struct ObjetConfisque: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveNom: String
    public let objet: String
    public let description: String?
    public let remisePrevue: String
    public let confisqueLe: String
}

private struct RenduA: Encodable {
    let rendu_a: String
}

public extension ApiClient {
    func objetsConfisques() async throws -> [ObjetConfisque] { try await get("/discipline/confiscations") }

    func confisquerObjet(_ corps: SaisieConfiscation, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/confiscations", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func rendreObjet(_ id: String, aQui: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/confiscations/\(seg(id))/rendre", corps: try Self.encodeur.encode(RenduA(rendu_a: aQui)), cle: cle)
    }
}

public enum Confiscations {
    public static let declaration = DeclarationModule(.confiscations) { c in
        c.profil == .personnel && (c.a("punitions.donner") || MesPunitions.voitASuivre(c.droits))
    }

    public static let objets: [(String, String)] = [
        ("telephone", "Téléphone"),
        ("ecouteurs", "Écouteurs"),
        ("objet_dangereux", "Objet dangereux"),
        ("autre", "Autre objet"),
    ]
    public static let remises: [(String, String)] = [("eleve_fin_journee", "À l'élève en fin de journée"), ("famille", "À la famille")]

    public static let messageCoupure = "Pas de réseau : réessayez, la saisie ne sera pas enregistrée deux fois."
    private static let descriptionMax = 200

    public static func libelleObjet(_ code: String) -> String { objets.first { $0.0 == code }?.1 ?? code }
    public static func libelleRemise(_ code: String) -> String { remises.first { $0.0 == code }?.1 ?? code }

    /// Le serveur refuse ces objets sans description (`Refus::DescriptionObligatoire`).
    public static func descriptionObligatoire(_ objet: String) -> Bool { objet == "autre" || objet == "objet_dangereux" }

    public static func erreur(eleveId: String?, objet: String, description: String) -> String? {
        if eleveId == nil { return "Choisissez l'élève." }
        let d = description.trimmingCharacters(in: .whitespacesAndNewlines)
        if d.isEmpty && descriptionObligatoire(objet) { return "Décrivez l'objet." }
        if d.unicodeScalars.count > descriptionMax {
            return "Description : \(descriptionMax) caractères au plus."
        }
        return nil
    }

    public static func intention(_ c: SaisieConfiscation) -> String {
        "confiscation:\(c.eleveId):\(c.objet):\(c.remisePrevue):\(c.description ?? "null")"
    }
}
