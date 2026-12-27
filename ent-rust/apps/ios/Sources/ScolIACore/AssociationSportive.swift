import Foundation

// MARK: - Association sportive (socle 43, lot PS4) : miroir de `AssociationSportive.kt`
// Source : `ent-types/src/association_sportive.rs`. Décodage `.convertFromSnakeCase`. L'appli lit les convocations et y
// répond ; tout le reste se gère sur le web (D-003).

public struct MaConvocationSportive: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let equipeLibelle: String
    public let lieu: String
    public let jour: String
    /// `HH:MM:SS`.
    public let heureRdv: String
    /// `prevue`, `annulee`, `terminee`.
    public let etat: String
    /// `confirme`, `indisponible` ou absent.
    public let reponse: String?
    public let resultat: String?
    public let performance: String?
    public let repondable: Bool
}

public struct MonEleveSportif: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let eleveLibelle: String
    public let convocations: [MaConvocationSportive]
    public var id: String { eleveId }
}

public struct MonAssociationSportive: Decodable, Equatable, Sendable {
    public let eleves: [MonEleveSportif]
}

public extension ApiClient {
    func monAssociationSportive() async throws -> MonAssociationSportive { try await get("/association-sportive/mes") }

    func repondreConvocationSportive(_ id: String, reponse: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/association-sportive/mes/convocations/\(seg(id))/reponse", corps: try Self.encodeur.encode(["reponse": reponse]), cle: cle)
    }
}

public extension Module {
    static let associationSportive = Module(id: "associationSportive", titre: "Association sportive", ordre: 145, symbole: "sportscourt")
}

public enum AssociationSportive {
    public static let declaration = DeclarationModule(.associationSportive) { c in
        c.profil == .famille || c.profil == .eleve
    }

    public static func libelleReponse(_ c: MaConvocationSportive) -> String {
        if c.etat == "annulee" { return "Annulée" }
        switch c.reponse {
        case "confirme": return "Présence confirmée"
        case "indisponible": return "Indisponible"
        default: return "Sans réponse"
        }
    }

    /// « Gymnase · rendez-vous à 13:00 ».
    public static func rendezVous(_ c: MaConvocationSportive) -> String {
        "\(c.lieu) · rendez-vous à \(c.heureRdv.prefix(5))"
    }
}
