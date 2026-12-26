import Foundation

// Signatures de la famille (ou de l'élève majeur), miroir de `SignaturesFamille.kt` : PAI (`POST /sante/pai-v2/{id}/signatures`) et
// carnet de correspondance (`POST /carnet/{id}/signer`). Le serveur juge tout ; l'appli montre ce que la signature engage et envoie
// l'empreinte de la version lue. Jamais gardé hors ligne.

public struct SignaturePaiCorps: Encodable, Equatable, Sendable {
    public let version: Int
    public let empreinte: String
    public let partie: String
}

public struct PaiSigne: Decodable, Equatable, Sendable {
    public let id: String
    public let etat: String
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? ""
    }
    enum Cles: String, CodingKey { case id, etat }
}

public struct CarnetSigne: Decodable, Equatable, Sendable {
    public let id: String
    public let signeAt: String?
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        signeAt = try c.decodeIfPresent(String.self, forKey: .signeAt)
    }
    enum Cles: String, CodingKey { case id, signeAt }
}

public extension ApiClient {
    func signerPai(_ p: PaiDeLEleve, version v: VersionDuPai, partie: String, cle: String? = nil) async throws -> PaiSigne {
        let corps = try Self.encodeur.encode(SignaturePaiCorps(version: v.version, empreinte: v.empreinte, partie: partie))
        return try decoder(try await envoyer("POST", "/sante/pai-v2/\(seg(p.id))/signatures", corps: corps, cle: cle))
    }

    func signerCarnet(_ entreeId: String, cle: String? = nil) async throws -> CarnetSigne {
        try decoder(try await envoyer("POST", "/carnet/\(seg(entreeId))/signer", corps: Data("{}".utf8), cle: cle))
    }
}

public enum SignaturesFamille {
    public static let signePai = "Signature enregistrée."
    public static let mentionPai = "En signant, vous confirmez avoir lu cette version du PAI. Le détail médical reste au cercle de soins."

    /// Partie que cette personne peut signer sur cette version, ou `nil`. Le serveur revérifie.
    public static func partieASigner(_ p: PaiDeLEleve, _ v: VersionDuPai) -> String? {
        if v.statut != "a_signer" || v.empreinte.isEmpty { return nil }
        if p.lecture == "titulaire" && v.manquantes.contains("titulaire") { return "titulaire" }
        if p.lecture == "eleve" && v.manquantes.contains("eleve") { return "eleve" }
        return nil
    }

    public static func libelleSorties(_ code: String) -> String {
        switch code {
        case "sans_nuitee": return "Sorties sans nuitée"
        case "avec_nuitee": return "Sorties avec nuitée"
        case "avec_conditions": return "Sorties sous conditions"
        case "": return "Sorties : non précisé"
        default: return code
        }
    }

    /// Lignes lues avant de signer : sorties, ordonnance, consignes du catalogue.
    public static func resume(_ v: VersionDuPai) -> [String] {
        var l = [libelleSorties(v.sorties)]
        if v.ordonnanceRequise { l.append("Ordonnance requise") }
        l += v.consignes.map(\.libelle).filter { !$0.isEmpty }
        return l
    }

    public static func famillePai(_ p: PaiDeLEleve) -> String { "pai-signature:\(p.id):" }
    public static func intentionPai(_ p: PaiDeLEleve, _ v: VersionDuPai, _ partie: String) -> String { famillePai(p) + "v\(v.version):\(partie)" }
    public static func intentionCarnet(_ id: String) -> String { "carnet-signature:\(id)" }
}
