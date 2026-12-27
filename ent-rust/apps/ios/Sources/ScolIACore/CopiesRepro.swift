import Foundation

// Demander des copies (socle 44, reprographie), miroir de `CopiesRepro.kt`. Le serveur juge tout (droits, seuils,
// finitions, pages, effacement). L'impression elle-même se fait sur l'ordinateur.

public struct FichierCopies: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let pages: Int
}

public struct SiteCopies: Codable, Equatable, Sendable {
    public let siteId: String
    public let libelle: String
}

public struct CibleChoixCopies: Codable, Equatable, Sendable {
    public let classeId: String?
    public let groupeId: String?
    public let libelle: String
    public let effectif: Int
    public var cle: String { classeId ?? groupeId ?? libelle }
}

public struct OptionsCopies: Codable, Equatable, Sendable {
    public let sites: [SiteCopies]
    public let cibles: [CibleChoixCopies]
    public let mesSites: [String]
}

public struct CibleCopiesEnvoi: Codable, Equatable, Sendable {
    public let classeId: String?
    public let groupeId: String?
    public let exemplaires: Int
    public init(classeId: String?, groupeId: String?, exemplaires: Int) {
        self.classeId = classeId; self.groupeId = groupeId; self.exemplaires = exemplaires
    }
}

public struct DepotCopiesEnvoi: Codable, Equatable, Sendable {
    public let siteId: String
    public let objet: String
    public let fichiers: [String]
    public let format: String
    public let couleur: Bool
    public let rectoVerso: Bool
    public let agrafage: Bool
    public let cibles: [CibleCopiesEnvoi]
    public let exemplaires: Int?
    public let pourLe: String
}

public struct DepotCopiesResultat: Codable, Equatable, Sendable {
    public let id: String
    public let numero: String
    public let validationRequise: Bool
}

public struct DocumentCopies: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let pages: Int
}

public struct DetailCopies: Codable, Equatable, Sendable {
    public let demandeId: String
    public let numero: String
    public let objet: String?
    public let etat: String
    public let format: String
    public let couleur: Bool
    public let copiesTotal: Int
    public let pourLe: String
    public let retraitLieu: String?
    public let consigne: String?
    public let documents: [DocumentCopies]
    public let gestes: [String]
}

private struct FichierEnvoi: Encodable { let nom: String; let contenuBase64: String }

public enum CopiesRepro {
    public static let tailleMax = 10 * 1024 * 1024
    public static let maxObjet = 140

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "a_valider": return "À valider"
        case "a_imprimer": return "À imprimer"
        case "en_impression": return "En impression"
        case "prete": return "Prête"
        case "retiree": return "Retirée"
        case "refusee": return "Refusée"
        case "annulee": return "Annulée"
        default: return "En cours"
        }
    }

    public static func detail(_ l: LigneCopies) -> String {
        var t = "\(l.copiesTotal) copie(s) \(l.format.uppercased())"
        t += l.couleur ? " en couleur" : " en noir et blanc"
        if !l.pourLe.isEmpty { t += " · pour le \(l.pourLe)" }
        if let r = l.retraitLieu { t += " · retrait : \(r)" }
        return t
    }

    /// Compose la demande, ou dit ce qui manque.
    public static func composer(siteId: String?, objet: String, fichiers: [FichierCopies], pourLe: String,
                                cibles: [CibleCopiesEnvoi], exemplaires: String, couleur: Bool, rectoVerso: Bool,
                                agrafage: Bool) -> Result<DepotCopiesEnvoi, ErreurSaisie> {
        if fichiers.isEmpty { return .failure(ErreurSaisie("Ajoutez au moins un fichier à imprimer.")) }
        guard let siteId else { return .failure(ErreurSaisie("Aucun site n'est déclaré.")) }
        let titre = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        if titre.isEmpty { return .failure(ErreurSaisie("Donnez un titre à la demande.")) }
        var n: Int?
        if cibles.isEmpty {
            guard let v = Int(exemplaires.trimmingCharacters(in: .whitespaces)), v >= 1 else {
                return .failure(ErreurSaisie("Indiquez le nombre d'exemplaires."))
            }
            n = v
        }
        return .success(DepotCopiesEnvoi(siteId: siteId, objet: String(titre.prefix(maxObjet)), fichiers: fichiers.map { $0.id },
                                         format: "a4", couleur: couleur, rectoVerso: rectoVerso, agrafage: agrafage,
                                         cibles: cibles, exemplaires: n, pourLe: pourLe))
    }

    public struct ErreurSaisie: Error, Equatable {
        public let message: String
        public init(_ m: String) { message = m }
    }
}

public extension ApiClient {
    func optionsCopies() async throws -> OptionsCopies { try await get("/demandes/copies/options") }
    func mesCopies() async throws -> [LigneCopies] { try await get("/demandes/copies/mes") }
    func fileCopies() async throws -> [LigneCopies] { try await get("/demandes/copies/file") }
    func detailCopies(_ id: String) async throws -> DetailCopies { try await get("/demandes/copies/\(seg(id))") }

    func deposerFichierCopies(nom: String, octets: Data) async throws -> FichierCopies {
        let corps = try Self.encodeur.encode(FichierEnvoi(nom: nom, contenuBase64: octets.base64EncodedString()))
        return try decoder(try await envoyer("POST", "/demandes/copies/fichiers", corps: corps))
    }

    func demanderCopies(_ d: DepotCopiesEnvoi, cle: String? = nil) async throws -> DepotCopiesResultat {
        try decoder(try await envoyer("POST", "/demandes/copies", corps: try Self.encodeur.encode(d), cle: cle))
    }

    func copiesRetiree(_ id: String) async throws {
        _ = try await envoyer("POST", "/demandes/copies/\(seg(id))/retiree", corps: nil)
    }

    func copiesAnnuler(_ id: String) async throws {
        _ = try await envoyer("POST", "/demandes/copies/\(seg(id))/annuler", corps: nil)
    }

    func copiesPrete(_ id: String) async throws {
        _ = try await envoyer("POST", "/demandes/copies/\(seg(id))/prete", corps: Data("{}".utf8))
    }
}
